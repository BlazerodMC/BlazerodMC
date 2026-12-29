//! Frames: `[length][body]`, and with compression `[length][uncompressed size or 0][zlib or
//! raw packet]`.
//!
//! `threshold` is `None` as long as compression is not enabled.

use std::borrow::Cow;
use std::cell::RefCell;

use zlib_rs::{Deflate, DeflateFlush, Inflate, InflateError, InflateFlush, Status};

use crate::codec::{check_length, write_length};
use crate::{Error, Reader};

/// Largest frame body: VarInt length of at most 3 bytes (`Varint21FrameDecoder`,
/// `Varint21LengthFieldPrepender`).
pub const MAX_FRAME_LENGTH: usize = (1 << 21) - 1;
/// `CompressionDecoder.MAXIMUM_UNCOMPRESSED_LENGTH`.
pub const MAX_UNCOMPRESSED_LENGTH: usize = 8 * 1024 * 1024;
/// Capacity a receive buffer keeps with no packet pending.
pub const KEPT_CAPACITY: usize = 16 * 1024;
/// Level of `new Deflater()`.
const LEVEL: i32 = 6;
/// 32 KiB window, zlib's default.
const WINDOW_BITS: u8 = 15;

thread_local! {
    /// One per thread rather than per connection: a body is decompressed in a single call.
    /// Allocated on the first compressed packet.
    static INFLATER: RefCell<Option<Inflate>> = const { RefCell::new(None) };
}

/// Splits and decompresses a stream received in arbitrary chunks. After each [`push`](Self::push),
/// call [`next_packet`](Self::next_packet) until `None` so that the buffer stays bounded. An error
/// is final: the connection must be closed.
#[derive(Debug, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
    consumed: usize,
}

impl FrameDecoder {
    pub fn push(&mut self, data: &[u8]) {
        self.buffer.drain(..self.consumed);
        self.consumed = 0;
        self.buffer.extend_from_slice(data);
    }

    /// Gives back the memory of a large packet once it is consumed.
    pub fn release(&mut self) {
        if self.buffer.capacity() > KEPT_CAPACITY && self.buffered() <= KEPT_CAPACITY {
            self.buffer.drain(..self.consumed);
            self.consumed = 0;
            self.buffer.shrink_to(KEPT_CAPACITY);
        }
    }

    /// Memory held by the receive buffer.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.buffer.capacity()
    }

    /// Received bytes that do not yet form a returned packet.
    #[must_use]
    pub fn buffered(&self) -> usize {
        self.buffer.len() - self.consumed
    }

    /// Packet of the next complete frame, with the checks the vanilla server applies
    /// (`CompressionDecoder`, `validateDecompressed = true`).
    pub fn next_packet(
        &mut self,
        threshold: Option<usize>,
    ) -> Result<Option<Cow<'_, [u8]>>, Error> {
        let pending = &self.buffer[self.consumed..];
        let mut len = 0;
        for i in 0..3 {
            let Some(&byte) = pending.get(i) else {
                return Ok(None);
            };
            len |= usize::from(byte & 0x7f) << (7 * i);
            if byte & 0x80 == 0 {
                if len == 0 {
                    return Err(Error::EmptyFrame);
                }
                let Some(body) = pending.get(i + 1..i + 1 + len) else {
                    return Ok(None);
                };
                self.consumed += i + 1 + len;
                return match threshold {
                    Some(threshold) => decompress(body, threshold).map(Some),
                    None => Ok(Some(Cow::Borrowed(body))),
                };
            }
        }
        Err(Error::FrameLengthTooWide)
    }
}

fn decompress(body: &[u8], threshold: usize) -> Result<Cow<'_, [u8]>, Error> {
    let mut reader = Reader::new(body);
    let declared = reader.var_int()?;
    if declared == 0 {
        return Ok(Cow::Borrowed(reader.rest()));
    }
    let len = usize::try_from(declared).map_err(|_| Error::BelowThreshold(declared))?;
    if len < threshold {
        return Err(Error::BelowThreshold(declared));
    }
    check_length(len, MAX_UNCOMPRESSED_LENGTH)?;
    let packet = INFLATER.with_borrow_mut(|inflater| {
        let inflater = inflater.get_or_insert_with(|| Inflate::new(true, WINDOW_BITS));
        inflater.reset(true);
        inflate(inflater, reader.rest(), len)
    })?;
    if packet.len() != len {
        return Err(Error::SizeMismatch {
            declared: len,
            actual: packet.len(),
        });
    }
    Ok(Cow::Owned(packet))
}

/// At most `len` bytes: as in vanilla, what exceeds them is ignored.
fn inflate(inflater: &mut Inflate, input: &[u8], len: usize) -> Result<Vec<u8>, Error> {
    let mut packet = Vec::new();
    let mut written = 0;
    while written < len {
        // Memory follows the bytes produced, not the announced size.
        if written == packet.len() {
            let more = (len - written).min(written.max(64 * 1024));
            packet.reserve_exact(more);
            packet.resize(written + more, 0);
        }
        let read = inflater.total_in();
        let status = inflater.decompress(
            &input[read as usize..],
            &mut packet[written..],
            InflateFlush::NoFlush,
        );
        let status = match status {
            Ok(status) => status,
            // Java's `Inflater` then produces nothing and throws nothing.
            Err(InflateError::NeedDict { .. }) => break,
            Err(_) => return Err(Error::Zlib),
        };
        let stuck = read == inflater.total_in() && written as u64 == inflater.total_out();
        written = inflater.total_out() as usize;
        if status == Status::StreamEnd || stuck {
            break;
        }
    }
    packet.truncate(written);
    Ok(packet)
}

/// Compressed body that the encoder keeps from one packet to the next. A generated chunk takes
/// about 6 KiB.
const KEPT_BODY: usize = 64 * 1024;

/// Frames packets. Nothing carries over from one packet to the next, rejected or not: one encoder
/// serves all the connections of a thread.
#[derive(Default)]
pub struct FrameEncoder {
    /// Reused from one packet to the next, like vanilla's `Deflater`. Allocated only on the first
    /// compressed packet: it weighs hundreds of KiB.
    deflater: Option<Deflate>,
    /// Compressed body, whose length must precede the bytes.
    body: Vec<u8>,
}

impl FrameEncoder {
    /// Appends to `out` the frame of the packet `packet`. `out` is intact on error.
    pub fn encode(
        &mut self,
        packet: &[u8],
        threshold: Option<usize>,
        out: &mut Vec<u8>,
    ) -> Result<(), Error> {
        let Some(threshold) = threshold else {
            return write_frame(&[packet], out);
        };
        // An empty packet stays raw: an announced size of 0 means "raw".
        if packet.len() < threshold || packet.is_empty() {
            return write_frame(&[&[0], packet], out);
        }
        self.body.clear();
        write_length(&mut self.body, packet.len(), MAX_UNCOMPRESSED_LENGTH)?;
        let written = self
            .deflate(packet)
            .and_then(|()| write_frame(&[&self.body], out));
        if self.body.capacity() > KEPT_BODY {
            self.body.clear();
            self.body.shrink_to(KEPT_BODY);
        }
        written
    }

    /// Appends to `body` the zlib stream of `packet`.
    fn deflate(&mut self, packet: &[u8]) -> Result<(), Error> {
        let deflater = self
            .deflater
            .get_or_insert_with(|| Deflate::new(LEVEL, true, WINDOW_BITS));
        deflater.reset();
        // 8 KiB intermediate buffer, like `CompressionEncoder.encodeBuf`.
        let mut chunk = [0; 8192];
        loop {
            let input = &packet[deflater.total_in() as usize..];
            let before = deflater.total_out();
            let status = deflater
                .compress(input, &mut chunk, DeflateFlush::Finish)
                .map_err(|_| Error::Zlib)?;
            let written = (deflater.total_out() - before) as usize;
            self.body.extend_from_slice(&chunk[..written]);
            if status == Status::StreamEnd {
                return Ok(());
            }
        }
    }
}

fn write_frame(parts: &[&[u8]], out: &mut Vec<u8>) -> Result<(), Error> {
    let len = parts.iter().map(|part| part.len()).sum();
    if len == 0 {
        return Err(Error::EmptyFrame);
    }
    write_length(out, len, MAX_FRAME_LENGTH)?;
    parts.iter().for_each(|part| out.extend_from_slice(part));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_compressor_waits_for_a_compressed_packet() {
        let mut encoder = FrameEncoder::default();
        let mut wire = Vec::new();
        encoder.encode(&[7; 1000], None, &mut wire).unwrap();
        encoder.encode(&[7; 255], Some(256), &mut wire).unwrap();
        assert!(encoder.deflater.is_none());
        encoder.encode(&[7; 256], Some(256), &mut wire).unwrap();
        assert!(encoder.deflater.is_some());
    }

    #[test]
    fn a_large_packet_is_released_once_consumed() {
        let mut wire = Vec::new();
        FrameEncoder::default()
            .encode(&[7; 200_000], None, &mut wire)
            .unwrap();
        let mut decoder = FrameDecoder::default();
        decoder.push(&wire[..150_000]);
        decoder.release();
        assert_eq!(decoder.buffered(), 150_000);
        decoder.push(&wire[150_000..]);
        decoder.push(&[5, 1]);
        assert!(decoder.next_packet(None).unwrap().is_some());
        assert!(decoder.buffer.capacity() > 200_000);
        decoder.release();
        assert!(decoder.buffer.capacity() <= 16 * 1024);
        assert_eq!(decoder.buffered(), 2);
    }

    /// Incompressible: its frame exceeds the limit after compression.
    fn noise(len: usize) -> Vec<u8> {
        let mut state = 1u64;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect()
    }

    #[test]
    fn a_refused_packet_leaves_neither_state_nor_memory() {
        let packet = [7; 1000];
        let mut expected = Vec::new();
        FrameEncoder::default()
            .encode(&packet, Some(256), &mut expected)
            .unwrap();
        let mut encoder = FrameEncoder::default();
        let mut wire = Vec::new();
        for refused in [noise(3_000_000), vec![0; MAX_UNCOMPRESSED_LENGTH + 1]] {
            assert!(encoder.encode(&refused, Some(256), &mut wire).is_err());
            assert!(wire.is_empty());
            assert!(encoder.body.capacity() <= KEPT_BODY);
        }
        encoder.encode(&packet, Some(256), &mut wire).unwrap();
        assert_eq!(wire, expected);
    }

    #[test]
    fn the_buffer_of_a_large_compressed_packet_is_given_back() {
        let mut encoder = FrameEncoder::default();
        let mut wire = Vec::new();
        encoder
            .encode(&noise(1_000_000), Some(256), &mut wire)
            .unwrap();
        assert!(wire.len() > 1_000_000);
        assert!(encoder.body.capacity() <= KEPT_BODY);
    }

    #[test]
    fn receive_buffer_stays_bounded() {
        let mut wire = Vec::new();
        FrameEncoder::default()
            .encode(&[7; 1000], None, &mut wire)
            .unwrap();
        let stream = wire.repeat(500);
        let mut decoder = FrameDecoder::default();
        let mut packets = 0;
        // Chunks that never fall on frame boundaries.
        for chunk in stream.chunks(1500) {
            decoder.push(chunk);
            while decoder.next_packet(None).unwrap().is_some() {
                packets += 1;
            }
            assert!(decoder.buffer.len() < wire.len() + 1500);
        }
        assert_eq!(packets, 500);
        assert!(decoder.buffer.capacity() < 4 * (wire.len() + 1500));
    }
}
