//! Finds how a file is compressed and decompresses it while it is read.

use std::io::{self, BufRead, BufReader, Cursor, Read};

use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};

use crate::error::{Error, Path, Result};

const BUFFER: usize = 64 * 1024;
/// xz files say how much memory they need, in KB. R's own need 65 MB.
const XZ_MEMORY: u32 = 256 * 1024;

/// The content of a file, once decompressed.
pub struct Content<'a> {
    input: Box<dyn Read + 'a>,
    /// Whether there is a checksum to verify. R ignores the one of gzip.
    checked: bool,
}

impl<'a> Content<'a> {
    pub fn new(mut file: impl Read + 'a) -> Result<Self> {
        let mut magic = Vec::new();
        file.by_ref().take(6).read_to_end(&mut magic)?;
        let start = Cursor::new(magic.clone());
        let file = BufReader::with_capacity(BUFFER, start.chain(file));
        let (input, checked): (Box<dyn Read + 'a>, bool) = match magic.as_slice() {
            [0x1f, 0x8b, ..] => (Box::new(flate2::bufread::MultiGzDecoder::new(file)), false),
            [b'B', b'Z', b'h', ..] => (Box::new(bzip2::bufread::MultiBzDecoder::new(file)), true),
            [0xfd, b'7', b'z', b'X', b'Z', 0] => {
                let decoder = lzma_rust2::XzReader::new_mem_limit(file, true, XZ_MEMORY);
                (Box::new(decoder), true)
            }
            [0x28, 0xb5, 0x2f, 0xfd, ..] => {
                let decoder = FrameDecoder::new();
                (Box::new(Zstd { file, decoder }), true)
            }
            [0x5d, 0, 0, ..] => {
                return Err(Error::Unsupported {
                    what: "the old .lzma compression".into(),
                    path: Path::default(),
                    offset: 0,
                });
            }
            _ => (Box::new(file), false),
        };
        Ok(Content { input, checked })
    }

    /// Reads up to the end, where the checksums are, once the objects are read.
    pub fn verify(mut self) -> Result<()> {
        /// Nothing should be left. R ignores what is, and it may be endless.
        const LONGEST: u64 = 1 << 20;
        if self.checked {
            io::copy(&mut self.input.by_ref().take(LONGEST), &mut io::sink())?;
        }
        Ok(())
    }
}

impl Read for Content<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.input.read(buffer)
    }
}

/// zstd data is made of frames, one after the other. ruzstd reads one, and
/// leaves it to us to compare its checksum.
struct Zstd<R> {
    file: R,
    /// Finished before the first frame, and between two.
    decoder: FrameDecoder,
}

impl<R: BufRead> Zstd<R> {
    /// Whether there is another frame. R ignores what is not one.
    fn next_frame(&mut self) -> io::Result<bool> {
        use FrameDecoderError::ReadFrameHeaderError as Header;
        use ReadFrameHeaderError::{BadMagicNumber, MagicNumberReadError, SkipFrame};
        loop {
            match self.decoder.reset(&mut self.file) {
                Ok(()) => return Ok(true),
                Err(Header(BadMagicNumber(_) | MagicNumberReadError(_))) => return Ok(false),
                // It holds something else than data.
                Err(Header(SkipFrame { length, .. })) => {
                    let mut frame = self.file.by_ref().take(length.into());
                    io::copy(&mut frame, &mut io::sink())?;
                }
                Err(error) => return Err(io::Error::other(error)),
            }
        }
    }

    fn verify(&self) -> io::Result<()> {
        let expected = self.decoder.get_checksum_from_data();
        if expected.is_some() && expected != self.decoder.get_calculated_checksum() {
            return Err(io::Error::other("the zstd checksum does not match"));
        }
        Ok(())
    }
}

impl<R: BufRead> Read for Zstd<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.decoder.can_collect() == 0 {
            if self.decoder.is_finished() {
                self.verify()?;
                if !self.next_frame()? {
                    return Ok(0);
                }
            } else {
                let step = BlockDecodingStrategy::UptoBlocks(1);
                let blocks = self.decoder.decode_blocks(&mut self.file, step);
                blocks.map_err(io::Error::other)?;
            }
        }
        self.decoder.read(buffer)
    }
}
