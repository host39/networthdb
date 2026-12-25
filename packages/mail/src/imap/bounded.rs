use std::fmt;
use std::io::{self, ErrorKind};
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Stops oversized replies before the IMAP library reserves a buffer for their literals.
pub(super) struct Bounded<S> {
    inner: S,
    remaining: usize,
    literal: usize,
    suffix: [u8; 32],
    suffix_len: usize,
}

impl<S> fmt::Debug for Bounded<S> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Bounded")
            .field("remaining", &self.remaining)
            .finish_non_exhaustive()
    }
}

impl<S> Bounded<S> {
    pub(super) fn new(inner: S, limit: usize) -> Self {
        Self {
            inner,
            remaining: limit,
            literal: 0,
            suffix: [0; 32],
            suffix_len: 0,
        }
    }

    pub(super) fn limit(&mut self, limit: usize) {
        self.remaining = limit;
    }

    fn check(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        self.remaining -= bytes.len();
        while !bytes.is_empty() {
            if self.literal != 0 {
                let length = self.literal.min(bytes.len());
                self.literal -= length;
                bytes = &bytes[length..];
                continue;
            }
            let end = bytes.iter().position(|byte| *byte == b'\n');
            let length = end.map_or(bytes.len(), |index| index + 1);
            let line = &bytes[..length];
            let keep = line.len().min(self.suffix.len());
            let previous = self.suffix_len.min(self.suffix.len() - keep);
            self.suffix
                .copy_within(self.suffix_len - previous..self.suffix_len, 0);
            self.suffix[previous..previous + keep].copy_from_slice(&line[line.len() - keep..]);
            self.suffix_len = previous + keep;
            if end.is_some() {
                if let Some(size) = literal_size(&self.suffix[..self.suffix_len]) {
                    if size > self.remaining + bytes.len() - length {
                        return Err(too_large());
                    }
                    self.literal = size;
                }
                self.suffix_len = 0;
            }
            bytes = &bytes[length..];
        }
        Ok(())
    }
}

fn literal_size(line: &[u8]) -> Option<usize> {
    let tail = line.strip_suffix(b"}\r\n")?;
    let start = tail.iter().rposition(|byte| *byte == b'{')?;
    let size = &tail[start + 1..];
    let size = size.strip_suffix(b"+").unwrap_or(size);
    if size.is_empty() || size.iter().any(|byte| !byte.is_ascii_digit()) {
        return None;
    }
    Some(size.iter().fold(0usize, |value, byte| {
        value
            .saturating_mul(10)
            .saturating_add(usize::from(byte - b'0'))
    }))
}

fn too_large() -> io::Error {
    io::Error::new(
        ErrorKind::FileTooLarge,
        "IMAP response exceeds its byte limit",
    )
}

impl<S: AsyncRead + Unpin> AsyncRead for Bounded<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        output: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let length = output.remaining().min(self.remaining);
        if length == 0 && output.remaining() != 0 {
            return Poll::Ready(Err(too_large()));
        }
        let mut bounded = ReadBuf::new(output.initialize_unfilled_to(length));
        ready!(Pin::new(&mut self.inner).poll_read(context, &mut bounded))?;
        let count = bounded.filled().len();
        self.check(bounded.filled())?;
        output.advance(count);
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Bounded<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        input: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(context, input)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(context)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt;

    use super::*;

    #[tokio::test]
    async fn literal_is_checked_before_all_its_bytes_are_read() {
        let message = b"* example {4}\r\ntext\r\n";
        let mut received = Vec::new();
        Bounded::new(&message[..], 32)
            .read_to_end(&mut received)
            .await
            .expect("fits");
        assert_eq!(received, message);
        let refused = Bounded::new(&message[..], 16)
            .read_to_end(&mut Vec::new())
            .await
            .expect_err("does not fit");
        assert_eq!(refused.kind(), ErrorKind::FileTooLarge);
    }
}
