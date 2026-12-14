//! A Bevy asset reader over bytes the caller owns that hands the buffer
//! itself to a loader reading everything, where Bevy's `VecReader` copies it.
//!
//! Every decoded image passes through a reader on the page's only thread; a
//! whole monster sheet is 24 MiB, several milliseconds per copy on a slow CPU.

// Only the browser/Electron reader (and tests) read through it.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use bevy::asset::io::{Reader, ReaderNotSeekableError, SeekableReader, StackFuture, VecReader, STACK_FUTURE_SIZE};
use futures_io::AsyncRead;

pub(crate) struct OwnedReader {
    bytes: VecReader,
    /// Some of the bytes were read in pieces: the rest must be copied.
    started: bool,
}

impl OwnedReader {
    pub(crate) fn new(bytes: Vec<u8>) -> Self {
        Self { bytes: VecReader::new(bytes), started: false }
    }
}

impl AsyncRead for OwnedReader {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut [u8]) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.started = true;
        Pin::new(&mut this.bytes).poll_read(cx, buf)
    }
}

impl Reader for OwnedReader {
    fn read_to_end<'a>(&'a mut self, buf: &'a mut Vec<u8>) -> StackFuture<'a, io::Result<usize>, STACK_FUTURE_SIZE> {
        if self.started || !buf.is_empty() {
            return self.bytes.read_to_end(buf);
        }
        self.started = true;
        *buf = std::mem::take(&mut self.bytes.bytes);
        let read = buf.len();
        StackFuture::from(async move { Ok(read) })
    }

    fn seekable(&mut self) -> Result<&mut dyn SeekableReader, ReaderNotSeekableError> {
        self.started = true;
        self.bytes.seekable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::tasks::block_on;

    #[test]
    fn reading_everything_hands_over_the_buffer_itself() {
        // Arrange
        let bytes = vec![7_u8; 64];
        let buffer = bytes.as_ptr();
        let mut reader = OwnedReader::new(bytes);
        let mut out = Vec::new();

        // Act
        let read = block_on(Reader::read_to_end(&mut reader, &mut out)).unwrap();

        // Assert
        assert_eq!((read, out.as_ptr()), (64, buffer));
    }

    #[test]
    fn a_reader_read_twice_is_empty_the_second_time() {
        // Arrange
        let mut reader = OwnedReader::new(vec![7_u8; 4]);
        block_on(Reader::read_to_end(&mut reader, &mut Vec::new())).unwrap();
        let mut out = Vec::new();

        // Act
        let read = block_on(Reader::read_to_end(&mut reader, &mut out)).unwrap();

        // Assert
        assert_eq!((read, out), (0, vec![]));
    }

    #[test]
    fn bytes_already_in_the_buffer_are_kept() {
        // Arrange
        let mut reader = OwnedReader::new(vec![3, 4]);
        let mut out = vec![1, 2];

        // Act
        let read = block_on(Reader::read_to_end(&mut reader, &mut out)).unwrap();

        // Assert
        assert_eq!((read, out), (2, vec![1, 2, 3, 4]));
    }

    #[test]
    fn a_partly_read_reader_gives_only_the_rest() {
        // Arrange
        let mut reader = OwnedReader::new(vec![1, 2, 3, 4]);
        let mut first = [0_u8; 3];
        let mut context = Context::from_waker(std::task::Waker::noop());
        let polled = Pin::new(&mut reader).poll_read(&mut context, &mut first);
        assert!(matches!(polled, Poll::Ready(Ok(3))));
        let mut out = Vec::new();

        // Act
        block_on(Reader::read_to_end(&mut reader, &mut out)).unwrap();

        // Assert
        assert_eq!(out, vec![4]);
    }
}
