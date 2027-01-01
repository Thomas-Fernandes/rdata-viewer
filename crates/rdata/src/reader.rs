//! Forward-only input: a buffered byte reader with cheap skipping, and the wire
//! encodings R serializes with (XDR, native binary and ASCII; see `InInteger`,
//! `InReal`, `InString` and friends in R's `serialize.c`).

use std::io::{self, BufRead, BufReader, Read};

use crate::error::{Error, Path, Result, shorten};
use crate::memory::Memory;
use crate::sexp::{NA_INTEGER, NA_REAL};

const BUF_SIZE: usize = 1 << 16;

pub struct ByteReader<'a> {
    inner: BufReader<&'a mut dyn Read>,
    consumed: u64,
}

impl<'a> ByteReader<'a> {
    pub fn new(inner: &'a mut dyn Read) -> Self {
        ByteReader {
            inner: BufReader::with_capacity(BUF_SIZE, inner),
            consumed: 0,
        }
    }

    /// Bytes handed out so far (read or skipped).
    pub fn consumed(&self) -> u64 {
        self.consumed
    }

    fn eof(&self) -> Error {
        Error::UnexpectedEof {
            offset: self.consumed,
        }
    }

    /// Fill `out` completely; large reads bypass the internal buffer. They are as
    /// large as it is: where a damaged file ends can depend on what is asked.
    pub fn read_exact(&mut self, mut out: &mut [u8]) -> Result<()> {
        while !out.is_empty() {
            let step = out.len().min(BUF_SIZE);
            let n = match self.inner.read(out.get_mut(..step).unwrap_or_default()) {
                Ok(0) => return Err(self.eof()),
                Ok(n) => n,
                Err(error) => self.recover(error).map(|()| 0)?,
            };
            self.consumed += n as u64;
            out = out.get_mut(n..).unwrap_or_default();
        }
        Ok(())
    }

    /// Lets the caller try again, or not. A compressed file can also end too soon.
    fn recover(&self, error: io::Error) -> Result<()> {
        match error.kind() {
            io::ErrorKind::Interrupted => Ok(()),
            io::ErrorKind::UnexpectedEof => Err(self.eof()),
            _ => Err(error.into()),
        }
    }

    /// What is already in memory.
    fn buffer(&self) -> &[u8] {
        self.inner.buffer()
    }

    /// Takes `n` bytes of the buffer.
    fn advance(&mut self, n: usize) {
        self.inner.consume(n);
        self.consumed += n as u64;
    }

    /// The next `N` bytes.
    #[inline]
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        if let Some(&bytes) = self.buffer().first_chunk() {
            self.advance(N);
            return Ok(bytes);
        }
        let mut bytes = [0; N];
        self.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    /// Discard `n` bytes.
    pub fn skip(&mut self, mut n: u64) -> Result<()> {
        if let Ok(n) = usize::try_from(n)
            && n <= self.buffer().len()
        {
            self.advance(n);
            return Ok(());
        }
        while n > 0 {
            let there = self.fill()?.len();
            if there == 0 {
                return Err(self.eof());
            }
            let step = usize::try_from(n).map_or(there, |n| n.min(there));
            self.advance(step);
            n -= step as u64;
        }
        Ok(())
    }

    /// The next bytes, without consuming them; none at EOF.
    fn fill(&mut self) -> Result<&[u8]> {
        while let Err(error) = self.inner.fill_buf() {
            self.recover(error)?;
        }
        Ok(self.inner.buffer())
    }

    /// Next byte without consuming it; `None` at EOF.
    pub fn peek(&mut self) -> Result<Option<u8>> {
        Ok(self.fill()?.first().copied())
    }

    pub fn byte(&mut self) -> Result<u8> {
        let [byte] = self.array()?;
        Ok(byte)
    }

    /// Skip ASCII whitespace, then replace `out` with the following run of
    /// non-whitespace bytes (`InWord`).
    pub fn word(&mut self, out: &mut Vec<u8>) -> Result<()> {
        /// R refuses longer ones as well.
        const LONGEST: usize = 127;
        out.clear();
        while let Some(byte) = self.peek()? {
            if !byte.is_ascii_whitespace() {
                if out.len() == LONGEST {
                    return Err(Error::Malformed {
                        msg: "a number that is too long".into(),
                        path: Path::default(),
                        offset: self.consumed,
                    });
                }
                out.push(byte);
            } else if !out.is_empty() {
                return Ok(());
            }
            self.byte()?;
        }
        if out.is_empty() {
            return Err(self.eof());
        }
        Ok(())
    }
}

/// One of R's serialization encodings. Every vector element and every string
/// goes through these methods, so the parser is independent of the encoding.
pub trait Wire {
    fn consumed(&self) -> u64;
    fn skip_bytes(&mut self, n: u64) -> Result<()>;
    fn int(&mut self) -> Result<i32>;
    fn ints(&mut self, out: &mut [i32]) -> Result<()>;
    fn reals(&mut self, out: &mut [f64]) -> Result<()>;
    fn raw(&mut self, out: &mut [u8]) -> Result<()>;
    /// Replaces `out` by `len` bytes of string data (CHARSXP contents, encoding
    /// or builtin names).
    fn string(&mut self, len: u64, out: &mut Vec<u8>, memory: &mut Memory) -> Result<()>;
    /// The same, where they are, if they are stored as they are and already in
    /// memory. They still have to be skipped.
    fn string_in_memory(&self, _len: u64) -> Option<&[u8]> {
        None
    }
    fn skip_ints(&mut self, n: u64) -> Result<()>;
    fn skip_reals(&mut self, n: u64) -> Result<()>;
    fn skip_raw(&mut self, n: u64) -> Result<()>;
    fn skip_string(&mut self, len: u64) -> Result<()>;
}

/// XDR (big-endian, R's default) or native binary. R writes native binary in
/// the writer's byte order without recording it; little-endian is assumed.
pub struct Binary<'a> {
    r: ByteReader<'a>,
    big_endian: bool,
}

impl<'a> Binary<'a> {
    pub fn xdr(r: ByteReader<'a>) -> Self {
        Binary {
            r,
            big_endian: true,
        }
    }

    pub fn native(r: ByteReader<'a>) -> Self {
        Binary {
            r,
            big_endian: false,
        }
    }
}

impl Wire for Binary<'_> {
    fn consumed(&self) -> u64 {
        self.r.consumed()
    }

    fn skip_bytes(&mut self, n: u64) -> Result<()> {
        self.r.skip(n)
    }

    #[inline(always)]
    fn int(&mut self) -> Result<i32> {
        let b = self.r.array()?;
        Ok(if self.big_endian {
            i32::from_be_bytes(b)
        } else {
            i32::from_le_bytes(b)
        })
    }

    fn ints(&mut self, out: &mut [i32]) -> Result<()> {
        self.r.read_exact(bytemuck::cast_slice_mut(out))?;
        if self.big_endian {
            out.iter_mut().for_each(|x| *x = i32::from_be(*x));
        } else {
            out.iter_mut().for_each(|x| *x = i32::from_le(*x));
        }
        Ok(())
    }

    fn reals(&mut self, out: &mut [f64]) -> Result<()> {
        self.r.read_exact(bytemuck::cast_slice_mut(out))?;
        if self.big_endian {
            out.iter_mut()
                .for_each(|x| *x = f64::from_bits(u64::from_be(x.to_bits())));
        } else {
            out.iter_mut()
                .for_each(|x| *x = f64::from_bits(u64::from_le(x.to_bits())));
        }
        Ok(())
    }

    fn raw(&mut self, out: &mut [u8]) -> Result<()> {
        self.r.read_exact(out)
    }

    fn string(&mut self, len: u64, out: &mut Vec<u8>, memory: &mut Memory) -> Result<()> {
        memory.fill(out, len, |out| self.r.read_exact(out))
    }

    fn string_in_memory(&self, len: u64) -> Option<&[u8]> {
        self.r.buffer().get(..usize::try_from(len).ok()?)
    }

    fn skip_ints(&mut self, n: u64) -> Result<()> {
        self.r.skip(n.saturating_mul(4))
    }

    fn skip_reals(&mut self, n: u64) -> Result<()> {
        self.r.skip(n.saturating_mul(8))
    }

    fn skip_raw(&mut self, n: u64) -> Result<()> {
        self.r.skip(n)
    }

    fn skip_string(&mut self, len: u64) -> Result<()> {
        self.r.skip(len)
    }
}

/// `saveRDS(ascii = TRUE)` / `save(ascii = TRUE)`: one whitespace-separated word
/// per number, doubles as `%.16g` (or C99 hex floats for `save(ascii = NA)`),
/// raw bytes as two hex digits, strings with C-style escapes.
pub struct Ascii<'a> {
    r: ByteReader<'a>,
    word: Vec<u8>,
}

impl<'a> Ascii<'a> {
    pub fn new(r: ByteReader<'a>) -> Self {
        Ascii {
            r,
            word: Vec::new(),
        }
    }

    fn malformed(&self, what: &str) -> Error {
        Error::Malformed {
            msg: format!(
                "{:?} is not {what}",
                shorten(&String::from_utf8_lossy(&self.word))
            ),
            path: Path::default(),
            offset: self.r.consumed(),
        }
    }

    fn real(&mut self) -> Result<f64> {
        self.r.word(&mut self.word)?;
        let w = self.word.as_slice();
        Ok(match w {
            b"NA" => NA_REAL,
            b"NaN" => f64::NAN,
            b"Inf" => f64::INFINITY,
            b"-Inf" => f64::NEG_INFINITY,
            _ => std::str::from_utf8(w)
                .ok()
                .and_then(parse_c_double)
                .ok_or_else(|| self.malformed("a double"))?,
        })
    }

    fn byte(&mut self) -> Result<u8> {
        self.r.word(&mut self.word)?;
        std::str::from_utf8(&self.word)
            .ok()
            .and_then(|w| u8::from_str_radix(w, 16).ok())
            .ok_or_else(|| self.malformed("a byte"))
    }

    /// `InString`: skip leading whitespace, then decode `len` (escaped) bytes.
    fn decode_string(&mut self, len: u64, mut keep: impl FnMut(u8) -> Result<()>) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        while self.r.peek()?.is_some_and(|b| b.is_ascii_whitespace()) {
            self.r.byte()?;
        }
        for _ in 0..len {
            let mut c = self.r.byte()?;
            if c == b'\\' {
                c = match self.r.byte()? {
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'v' => 0x0b,
                    b'b' => 0x08,
                    b'r' => b'\r',
                    b'f' => 0x0c,
                    b'a' => 0x07,
                    d @ b'0'..=b'7' => {
                        let mut v = (d - b'0') as u32;
                        for _ in 0..2 {
                            match self.r.peek()? {
                                Some(d @ b'0'..=b'7') => {
                                    self.r.byte()?;
                                    v = v * 8 + (d - b'0') as u32;
                                }
                                _ => break,
                            }
                        }
                        v as u8
                    }
                    // `\\`, `\?`, `\'`, `\"` and anything unknown stand for themselves.
                    other => other,
                };
            }
            keep(c)?;
        }
        Ok(())
    }
}

impl Wire for Ascii<'_> {
    fn consumed(&self) -> u64 {
        self.r.consumed()
    }

    fn skip_bytes(&mut self, n: u64) -> Result<()> {
        self.r.skip(n)
    }

    fn int(&mut self) -> Result<i32> {
        self.r.word(&mut self.word)?;
        if self.word == b"NA" {
            return Ok(NA_INTEGER);
        }
        std::str::from_utf8(&self.word)
            .ok()
            .and_then(|w| w.parse().ok())
            .ok_or_else(|| self.malformed("an integer"))
    }

    fn ints(&mut self, out: &mut [i32]) -> Result<()> {
        for x in out {
            *x = self.int()?;
        }
        Ok(())
    }

    fn reals(&mut self, out: &mut [f64]) -> Result<()> {
        for x in out {
            *x = self.real()?;
        }
        Ok(())
    }

    fn raw(&mut self, out: &mut [u8]) -> Result<()> {
        for x in out {
            *x = self.byte()?;
        }
        Ok(())
    }

    fn string(&mut self, len: u64, out: &mut Vec<u8>, memory: &mut Memory) -> Result<()> {
        out.clear();
        self.decode_string(len, |byte| {
            memory.make_room(out, len)?;
            out.push(byte);
            Ok(())
        })
    }

    fn skip_ints(&mut self, n: u64) -> Result<()> {
        (0..n).try_for_each(|_| self.r.word(&mut self.word))
    }

    fn skip_reals(&mut self, n: u64) -> Result<()> {
        self.skip_ints(n)
    }

    fn skip_raw(&mut self, n: u64) -> Result<()> {
        self.skip_ints(n)
    }

    fn skip_string(&mut self, len: u64) -> Result<()> {
        self.decode_string(len, |_| Ok(()))
    }
}

/// Parse a double as C's `strtod` would for R's output: decimal (`%.16g`) or
/// hexadecimal floating point (`%a`, e.g. `-0x1.8p+3`).
fn parse_c_double(s: &str) -> Option<f64> {
    let (neg, body) = match s.strip_prefix('-') {
        Some(body) => (true, body),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) else {
        // Rust also accepts words such as "inf" that C prints differently; R never writes them.
        return s.parse().ok();
    };
    let (mant, exp) = hex.split_once(['p', 'P']).unwrap_or((hex, "0"));
    // Beyond this it is 0 or infinite anyway, and the loops below must end.
    let mut exp = exp.parse::<i64>().ok()?.clamp(-10_000, 10_000);
    let (int, frac) = mant.split_once('.').unwrap_or((mant, ""));
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    let mut m: u64 = 0;
    for c in int.chars().chain(frac.chars()) {
        if m >> 60 != 0 {
            return None; // R never writes this many
        }
        m = m * 16 + c.to_digit(16)? as u64;
    }
    exp -= 4 * frac.len() as i64;
    // m * 2^exp with a single rounding: m is exact, and scaling by an exactly
    // representable power of two rounds once (twice only for absurd exponents).
    let mut v = m as f64;
    while exp > 1000 {
        v *= 2f64.powi(1000);
        exp -= 1000;
    }
    while exp < -1000 {
        v *= 2f64.powi(-1000);
        exp += 1000;
    }
    v *= 2f64.powi(exp as i32);
    Some(if neg { -v } else { v })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_always_read_by_the_same_steps() {
        struct Zeros(Vec<usize>);
        impl Read for Zeros {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                self.0.push(out.len());
                out.fill(0);
                Ok(out.len())
            }
        }
        let mut zeros = Zeros(Vec::new());
        let mut r = ByteReader::new(&mut zeros);
        r.array::<4>().unwrap();
        r.read_exact(&mut vec![1; 1_000_000]).unwrap();
        r.skip(300_000).unwrap();
        r.read_exact(&mut vec![1; 2 * BUF_SIZE]).unwrap();
        assert_eq!(r.consumed(), 1_300_004 + 2 * BUF_SIZE as u64);
        assert!(zeros.0.iter().all(|&n| n == BUF_SIZE), "{:?}", zeros.0);
    }

    #[test]
    fn c_doubles() {
        assert_eq!(
            parse_c_double("3.141592653589793"),
            Some(std::f64::consts::PI)
        );
        assert_eq!(parse_c_double("1e+05"), Some(1e5));
        assert_eq!(parse_c_double("-0"), Some(-0.0));
        assert_eq!(parse_c_double("0x1.8p+1"), Some(3.0));
        assert_eq!(parse_c_double("-0x1.999999999999ap-4"), Some(-0.1));
        assert_eq!(parse_c_double("0x0p+0"), Some(0.0));
        assert_eq!(parse_c_double("0x1p-1074"), Some(f64::from_bits(1)));
        assert_eq!(
            parse_c_double("0x0.0000000000001p-1022"),
            Some(f64::from_bits(1))
        );
        assert_eq!(parse_c_double("0x1.fffffffffffffp+1023"), Some(f64::MAX));
        assert_eq!(
            parse_c_double("0x1p9223372036854775807"),
            Some(f64::INFINITY)
        );
        assert_eq!(parse_c_double("0x8000000000000000p-63"), Some(1.0));
        assert_eq!(parse_c_double("0x10000000000000000p-64"), None);
        assert_eq!(parse_c_double("0x"), None);
        assert_eq!(parse_c_double("abc"), None);
    }

    /// Hands out one byte per read, so every word straddles a refill.
    struct Trickle(io::Cursor<Vec<u8>>);

    impl Read for Trickle {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            let n = out.len().min(1);
            self.0.read(&mut out[..n])
        }
    }

    #[test]
    fn words_span_buffer_refills() {
        let text = format!("  12\n{}\n-7", "9".repeat(10));
        let mut input = Trickle(io::Cursor::new(text.clone().into_bytes()));
        let mut r = ByteReader::new(&mut input);
        let mut w = Vec::new();
        r.word(&mut w).unwrap();
        assert_eq!(w, b"12");
        r.word(&mut w).unwrap();
        assert_eq!(w, "9".repeat(10).as_bytes());
        r.word(&mut w).unwrap();
        assert_eq!(w, b"-7");
        assert_eq!(r.consumed(), text.len() as u64);
        assert!(r.word(&mut w).is_err());
    }

    /// R 4.6 reads a number of 127 characters, and refuses one more.
    #[test]
    fn words_are_not_endless() {
        let read = |length| {
            let text = "0".repeat(length);
            let mut input = text.as_bytes();
            Ascii::new(ByteReader::new(&mut input)).int()
        };
        assert_eq!(read(127).unwrap(), 0);
        assert!(read(128).is_err());
    }

    #[test]
    fn ascii_strings_unescape() {
        let mut input = b"\n a\\040b\\n\\\\\\303\\251\\0x\n".as_slice();
        let mut a = Ascii::new(ByteReader::new(&mut input));
        let mut out = Vec::new();
        a.string(9, &mut out, &mut Memory::new(1000)).unwrap();
        assert_eq!(out, b"a b\n\\\xc3\xa9\0x");
    }
}
