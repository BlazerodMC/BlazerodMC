//! Compressions of vanilla's `RegionFileVersion`.

use std::io::{self, Read, Write};

use flate2::read::{MultiGzDecoder, ZlibDecoder};
use flate2::write::{GzEncoder, ZlibEncoder};
use twox_hash::XxHash32;

use super::{corrupt, too_big};
use crate::Error;

const GZIP: u8 = 1;
const DEFLATE: u8 = 2;
const NONE: u8 = 3;
const LZ4: u8 = 4;
const CUSTOM: u8 = 127;

/// Compression of writes (`region-file-compression`). GZip can be read but cannot be chosen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Compression {
    #[default]
    Deflate,
    None,
    Lz4,
}

impl Compression {
    /// `server.properties` value. On an unknown value, vanilla keeps `deflate`.
    pub fn from_option(name: &str) -> Option<Self> {
        match name {
            "deflate" => Some(Self::Deflate),
            "none" => Some(Self::None),
            "lz4" => Some(Self::Lz4),
            _ => None,
        }
    }

    pub(super) fn id(self) -> u8 {
        match self {
            Self::Deflate => DEFLATE,
            Self::None => NONE,
            Self::Lz4 => LZ4,
        }
    }
}

/// True for the identifiers we know how to read, and therefore write.
pub(super) fn is_known(id: u8) -> bool {
    (GZIP..=LZ4).contains(&id)
}

/// Appends to `out` the compressed stream of `data`. GZip is only used to replace an external chunk
/// already in GZip.
pub(super) fn compress(id: u8, data: &[u8], out: &mut Vec<u8>) -> io::Result<()> {
    let level = flate2::Compression::default();
    match id {
        GZIP => {
            let mut encoder = GzEncoder::new(out, level);
            encoder.write_all(data)?;
            encoder.finish()?;
        }
        DEFLATE => {
            let mut encoder = ZlibEncoder::new(out, level);
            encoder.write_all(data)?;
            encoder.finish()?;
        }
        NONE => out.extend_from_slice(data),
        LZ4 => lz4_compress(data, out),
        _ => return Err(io::Error::other("compression not written")),
    }
    Ok(())
}

/// Decompresses a stream according to the identifier read in the file. The source is in memory: a
/// failure comes from the data. Beyond `limit` bytes, the chunk is rejected without being judged.
pub(super) fn decompress(id: u8, stream: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    match id {
        GZIP => read_limited(MultiGzDecoder::new(stream), limit),
        DEFLATE => read_limited(ZlibDecoder::new(stream), limit),
        NONE => read_limited(stream, limit),
        LZ4 => lz4_decompress(stream, limit),
        // Vanilla considers the chunk absent and overwrites it; an unsupported format is never
        // rewritten here.
        CUSTOM => Err(Error::Unsupported("unknown custom compression".into())),
        _ => Err(corrupt(format!("unknown compression: {id}"))),
    }
}

fn read_limited(reader: impl Read, limit: usize) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| match e.kind() {
            // The stream may be sound: memory is lacking.
            io::ErrorKind::OutOfMemory => Error::Io(e),
            _ => corrupt(format!("unreadable compressed stream: {e}")),
        })?;
    if data.len() > limit {
        return Err(too_big());
    }
    Ok(data)
}

// Format of `LZ4BlockOutputStream` (lz4-java), different from the standard "frame" format:
// `LZ4Block` blocks, token, compressed size, original size, checksum (little-endian), ended by an
// empty block.

const MAGIC: &[u8; 8] = b"LZ4Block";
const HEADER: usize = 21;
const METHOD_RAW: u8 = 0x10;
const METHOD_LZ4: u8 = 0x20;
/// 64 KiB blocks: lz4-java's default size, level 6 (64 KiB = 1 << (10 + 6)).
const BLOCK: usize = 1 << 16;
const LEVEL: u8 = 6;

/// XXH32 with seed `0x9747b28c`, of which `StreamingXXHash32.asChecksum` keeps only 28 bits.
fn checksum(data: &[u8]) -> u32 {
    XxHash32::oneshot(0x9747_b28c, data) & 0x0fff_ffff
}

fn lz4_block(out: &mut Vec<u8>, method: u8, payload: &[u8], length: usize, check: u32) {
    out.extend_from_slice(MAGIC);
    out.push(method | LEVEL);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&(length as u32).to_le_bytes());
    out.extend_from_slice(&check.to_le_bytes());
    out.extend_from_slice(payload);
}

fn lz4_compress(data: &[u8], out: &mut Vec<u8>) {
    for block in data.chunks(BLOCK) {
        let packed = lz4_flex::block::compress(block);
        let (method, payload) = if packed.len() < block.len() {
            (METHOD_LZ4, packed.as_slice())
        } else {
            (METHOD_RAW, block)
        };
        lz4_block(out, method, payload, block.len(), checksum(block));
    }
    lz4_block(out, METHOD_RAW, &[], 0, 0);
}

/// Same rejections as `LZ4BlockInputStream.readBlock`.
fn lz4_decompress(mut stream: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    let bad = || corrupt("corrupt LZ4 stream");
    let mut data = Vec::new();
    loop {
        let (header, rest) = stream.split_first_chunk::<HEADER>().ok_or_else(bad)?;
        let word = |at: usize| {
            u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        let (method, level) = (header[8] & 0xf0, header[8] & 0x0f);
        let (packed, length, check) = (word(9) as usize, word(13) as usize, word(17));
        let valid = header.starts_with(MAGIC)
            && length <= 1 << (10 + level)
            && (length == 0) == (packed == 0)
            && match method {
                METHOD_RAW => packed == length,
                METHOD_LZ4 => packed < length && length <= packed.saturating_mul(255),
                _ => false,
            };
        if !valid {
            return Err(bad());
        }
        if length == 0 {
            return if check == 0 { Ok(data) } else { Err(bad()) };
        }
        let (payload, rest) = rest.split_at_checked(packed).ok_or_else(bad)?;
        stream = rest;
        let start = data.len();
        if length > limit - start {
            return Err(too_big());
        }
        if method == METHOD_RAW {
            data.extend_from_slice(payload);
        } else {
            data.resize(start + length, 0);
            let written = lz4_flex::block::decompress_into(payload, &mut data[start..]);
            if written.ok() != Some(length) {
                return Err(bad());
            }
        }
        if checksum(&data[start..]) != check {
            return Err(bad());
        }
    }
}
