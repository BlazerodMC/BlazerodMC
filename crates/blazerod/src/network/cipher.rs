//! The stream of a connection, encrypted both ways from the moment its keys are set:
//! vanilla's `CipherDecoder` and `CipherEncoder`.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use blazerod_protocol::crypto::{Decryptor, Encryptor};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Bytes encrypted ahead of the socket.
const CHUNK: usize = 8192;

pub struct Encrypted<S> {
    stream: S,
    ciphers: Option<(Decryptor, Encryptor)>,
    /// Encrypted bytes, written from `sent` on: once encrypted, they have to go.
    pending: Vec<u8>,
    sent: usize,
}

impl<S> Encrypted<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream,
            ciphers: None,
            pending: Vec::new(),
            sent: 0,
        }
    }

    /// Encrypts what is read and written from now on.
    pub fn enable(&mut self, ciphers: (Decryptor, Encryptor)) {
        self.ciphers = Some(ciphers);
    }
}

impl<S: AsyncWrite + Unpin> Encrypted<S> {
    fn drain(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while self.sent < self.pending.len() {
            let rest = &self.pending[self.sent..];
            let written = ready!(Pin::new(&mut self.stream).poll_write(cx, rest))?;
            if written == 0 {
                return Poll::Ready(Err(io::ErrorKind::WriteZero.into()));
            }
            self.sent += written;
        }
        self.pending.clear();
        self.sent = 0;
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Encrypted<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let start = buffer.filled().len();
        ready!(Pin::new(&mut self.stream).poll_read(cx, buffer))?;
        if let Some((decryptor, _)) = &mut self.ciphers {
            decryptor.decrypt(&mut buffer.filled_mut()[start..]);
        }
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Encrypted<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.ciphers.is_none() {
            return Pin::new(&mut self.stream).poll_write(cx, bytes);
        }
        ready!(self.drain(cx))?;
        let length = bytes.len().min(CHUNK);
        let this = &mut *self;
        this.pending.extend_from_slice(&bytes[..length]);
        if let Some((_, encryptor)) = &mut this.ciphers {
            encryptor.encrypt(&mut this.pending);
        }
        // What the socket does not take now goes with the next call or the flush.
        if let Poll::Ready(Err(error)) = this.drain(cx) {
            return Poll::Ready(Err(error));
        }
        Poll::Ready(Ok(length))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(self.drain(cx))?;
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(self.drain(cx))?;
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests;
