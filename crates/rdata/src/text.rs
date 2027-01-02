//! Strings. R stores bytes, and marks some of them with an encoding.

use std::borrow::Cow;
use std::fmt;

use crate::error::Result;
use crate::memory::Memory;

/// One string. `text` is `None` when R cannot read the bytes, or when we cannot
/// say what R reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Text<'a> {
    pub encoding: TextEncoding,
    pub bytes: &'a [u8],
    pub text: Option<Cow<'a, str>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    /// ASCII, or marked as UTF-8.
    Utf8,
    /// Marked as latin1, which R reads as Windows-1252.
    Latin1,
    /// Marked as bytes: never text.
    Bytes,
    /// Not marked, and the file does not say more. R takes it for UTF-8.
    Unknown,
    /// Not marked, in the encoding that the file names and that we do not know.
    Other,
    /// The file holds a number, that R rounds to 15 digits in a way we cannot
    /// foresee. The bytes are the number, with all its digits.
    Number,
}

impl<'a> Text<'a> {
    pub(crate) fn new(encoding: TextEncoding, bytes: &'a [u8]) -> Self {
        let text = match encoding {
            TextEncoding::Bytes | TextEncoding::Other | TextEncoding::Number => None,
            TextEncoding::Latin1 => show_latin1(bytes).map(Cow::Owned),
            TextEncoding::Utf8 | TextEncoding::Unknown => {
                std::str::from_utf8(bytes).ok().map(Cow::Borrowed)
            }
        };
        Text {
            encoding,
            bytes,
            text,
        }
    }
}

/// The name of a variable, an argument or an attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Name {
    Text(String),
    /// Like a [`Text`] without a text.
    Unreadable {
        encoding: TextEncoding,
        bytes: Vec<u8>,
    },
}

impl Name {
    pub fn text(&self) -> Option<&str> {
        match self {
            Name::Text(text) => Some(text),
            Name::Unreadable { .. } => None,
        }
    }
}

/// For messages: a name without a text is shown as `caf\xe9`.
impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Name::Text(text) => write!(f, "{text}"),
            Name::Unreadable { bytes, .. } => write!(f, "{}", bytes.escape_ascii()),
        }
    }
}

/// How to read the strings that are not marked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Native {
    Unknown,
    Windows1252,
    Latin1,
    Other,
}

impl Native {
    /// From the encoding named by a version 3 file. This is what R 4.6 does
    /// with each name, exceptions included.
    pub fn from_name(name: &str) -> Self {
        if name == "ISO-8859-1" {
            return Native::Windows1252;
        }
        match name.to_ascii_uppercase().as_str() {
            // R cannot convert from ASCII, and then leaves the bytes as they are.
            "UTF-8" | "ANSI_X3.4-1968" | "US-ASCII" => Native::Unknown,
            "CP1252" | "WINDOWS-1252" => Native::Windows1252,
            "ISO-8859-1" | "ISO8859-1" | "LATIN1" => Native::Latin1,
            _ => Native::Other,
        }
    }

    /// Writes `bytes` to `text` in UTF-8. When R would keep them as they are, or
    /// when we do not know, `text` has no meaning and the answer is what the
    /// bytes are.
    pub fn convert(
        self,
        bytes: &[u8],
        text: &mut Vec<u8>,
        memory: &mut Memory,
    ) -> Result<TextEncoding> {
        text.clear();
        for &byte in bytes {
            let character = match self {
                Native::Latin1 => Some(char::from(byte)),
                Native::Windows1252 => windows_1252(byte),
                Native::Unknown => None,
                Native::Other => return Ok(TextEncoding::Other),
            };
            let Some(character) = character else {
                return Ok(TextEncoding::Unknown);
            };
            memory.extend(text, character.encode_utf8(&mut [0; 4]).as_bytes())?;
        }
        Ok(TextEncoding::Utf8)
    }
}

/// A character vector. Its text is in blocks, which never move once full: one
/// large block would need twice its size each time it has to grow.
#[derive(Debug, Clone, Default)]
pub struct Strings {
    blocks: Vec<Block>,
}

/// Strings in each block but the last.
const BLOCK: usize = 4096;

#[derive(Debug, Clone, Default)]
struct Block {
    bytes: Vec<u8>,
    /// Where each string ends, and its encoding. `None` is `NA_character_`.
    ends: Vec<usize>,
    encodings: Vec<Option<TextEncoding>>,
}

impl Strings {
    pub(crate) fn push(
        &mut self,
        string: Option<(TextEncoding, &[u8])>,
        memory: &mut Memory,
    ) -> Result<()> {
        if self.len().is_multiple_of(BLOCK) {
            memory.push(&mut self.blocks, Block::default())?;
        }
        let Some(block) = self.blocks.last_mut() else {
            return Ok(()); // there is always one
        };
        if let Some((_, bytes)) = string {
            memory.extend(&mut block.bytes, bytes)?;
        }
        memory.push(&mut block.ends, block.bytes.len())?;
        memory.push(&mut block.encodings, string.map(|(encoding, _)| encoding))?;
        if block.ends.len() == BLOCK {
            memory.shrink(&mut block.bytes);
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.blocks
            .last()
            .map_or(0, |last| (self.blocks.len() - 1) * BLOCK + last.ends.len())
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Bytes that each string takes besides its text.
    pub(crate) const EACH: usize = size_of::<usize>() + size_of::<Option<TextEncoding>>();

    /// Bytes of memory that the strings use, or a little less.
    pub(crate) fn size(&self) -> usize {
        let size = |block: &Block| {
            size_of_val(block.bytes.as_slice())
                + size_of_val(block.ends.as_slice())
                + size_of_val(block.encodings.as_slice())
        };
        self.blocks.iter().map(size).sum()
    }

    /// `None` for `NA`, and past the end.
    pub fn get(&self, i: usize) -> Option<Text<'_>> {
        let (encoding, bytes) = self.stored(i)?;
        Some(Text::new(encoding, bytes))
    }

    /// Whether it is `NA`, or past the end. It does not read the text.
    pub fn is_missing(&self, i: usize) -> bool {
        let block = self.blocks.get(i / BLOCK);
        let encoding = block.and_then(|block| block.encodings.get(i % BLOCK));
        encoding.is_none_or(Option::is_none)
    }

    /// The same, as it is in the file.
    fn stored(&self, i: usize) -> Option<(TextEncoding, &[u8])> {
        let block = self.blocks.get(i / BLOCK)?;
        let i = i % BLOCK;
        let encoding = (*block.encodings.get(i)?)?;
        let start = match i.checked_sub(1) {
            Some(previous) => *block.ends.get(previous)?,
            None => 0,
        };
        let bytes = block.bytes.get(start..*block.ends.get(i)?)?;
        Some((encoding, bytes))
    }

    /// A copy of the first `n` strings.
    pub(crate) fn first(&self, n: usize, memory: &mut Memory) -> Result<Self> {
        let mut first = Strings::default();
        for i in 0..n.min(self.len()) {
            first.push(self.stored(i), memory)?;
        }
        Ok(first)
    }

    pub fn iter(&self) -> impl Iterator<Item = Option<Text<'_>>> {
        (0..self.len()).map(|i| self.get(i))
    }
}

/// R writes the bytes that have no meaning as `<81>`. `None` only when there is
/// not enough memory, as one string can be very long.
fn show_latin1(bytes: &[u8]) -> Option<String> {
    let length = |&byte: &u8| windows_1252(byte).map_or(4, char::len_utf8);
    let mut text = String::new();
    text.try_reserve_exact(bytes.iter().map(length).sum())
        .ok()?;
    for &byte in bytes {
        match windows_1252(byte) {
            Some(character) => text.push(character),
            None => text.push_str(&format!("<{byte:02x}>")),
        }
    }
    Some(text)
}

/// Windows-1252 differs from Latin-1 only in 0x80..=0x9f.
fn windows_1252(byte: u8) -> Option<char> {
    const FROM_0X80: [char; 32] = [
        '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0',
        '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => FROM_0X80
            .get(usize::from(byte - 0x80))
            .copied()
            .filter(|&character| character != '\0'),
        _ => Some(char::from(byte)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::LIMIT;

    #[test]
    fn strings_are_found_in_every_block() {
        let mut memory = Memory::new(LIMIT);
        let mut strings = Strings::default();
        for i in 0..2 * BLOCK + 1 {
            let text = i.to_string();
            let string = (TextEncoding::Utf8, text.as_bytes());
            strings
                .push((i != BLOCK).then_some(string), &mut memory)
                .unwrap();
        }
        assert_eq!(strings.len(), 2 * BLOCK + 1);
        for (i, string) in strings.iter().enumerate() {
            let text = string.and_then(|string| string.text);
            assert_eq!(text, (i != BLOCK).then(|| i.to_string().into()));
        }
        assert_eq!(strings.get(2 * BLOCK + 1), None);
        let (texts, places) = (31_658, (2 * BLOCK + 1) * (size_of::<usize>() + 1));
        assert_eq!(strings.size(), texts + places);
    }

    /// What `enc2utf8()` gives in R 4.6 for the bytes 80 to 9f.
    #[test]
    fn marked_latin1_is_windows_1252() {
        let bytes: Vec<u8> = (0x80..=0x9f).collect();
        assert_eq!(
            show_latin1(&bytes).unwrap(),
            "€<81>‚ƒ„…†‡ˆ‰Š‹Œ<8d>Ž<8f><90>‘’“”•–—˜™š›œ<9d>žŸ"
        );
    }

    /// What R 4.6 gives for strings without a mark, by encoding of the file.
    #[test]
    fn unmarked_strings_follow_the_encoding_of_the_file() {
        let convert = |name, bytes: &[u8]| {
            let mut text = Vec::new();
            let native = Native::from_name(name);
            let encoding = native.convert(bytes, &mut text, &mut Memory::new(LIMIT));
            match encoding.unwrap() {
                TextEncoding::Utf8 => Ok(String::from_utf8(text).unwrap()),
                other => Err(other),
            }
        };
        assert_eq!(convert("ISO-8859-1", b"\x80").unwrap(), "€");
        assert_eq!(convert("CP1252", b"\xc3\xa9").unwrap(), "Ã©");
        assert_eq!(convert("latin1", b"\x80").unwrap(), "\u{80}");
        for name in ["UTF-8", "ANSI_X3.4-1968", "US-ASCII"] {
            assert_eq!(convert(name, b"\xc3\xa9"), Err(TextEncoding::Unknown));
        }
        assert_eq!(convert("CP1252", b"\xc3\x81"), Err(TextEncoding::Unknown));
        assert_eq!(convert("GB18030", b"\xc3\xa9"), Err(TextEncoding::Other));
    }

    #[test]
    fn names_without_a_text_are_escaped_in_messages() {
        let name = Name::Unreadable {
            encoding: TextEncoding::Unknown,
            bytes: b"caf\xe9".to_vec(),
        };
        assert_eq!((name.text(), name.to_string()), (None, "caf\\xe9".into()));
    }
}
