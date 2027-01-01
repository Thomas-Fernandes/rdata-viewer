//! Texts that are ready to be shown, and how R writes strings.

use rdata::{Name, Text, TextEncoding};
use serde::Serialize;
use ts_rs::TS;

/// A text for the screen. Nothing else has to be decided to show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Shown {
    pub text: String,
    pub state: State,
}

/// How a text can differ from an ordinary value. The screen must show it.
///
/// - `missing`: `NA`. A text can also be made of these two letters.
/// - `unreadable`: it cannot be shown as R does. The text says what is there,
///   such as the bytes of an unknown encoding, `\xe9`, or why.
/// - `stored`: as the file stores it. It has a class that we do not know, and that
///   R may print in its own way. Only in lists: a column says it once for all.
/// - `cut`: the start of something longer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Value,
    Missing,
    Unreadable,
    Stored,
    Cut,
}

/// Characters shown of one text. Nobody reads more in a cell.
const LONGEST: usize = 1000;

impl Shown {
    pub fn value(text: impl Into<String>) -> Self {
        Shown {
            text: text.into(),
            state: State::Value,
        }
    }

    pub fn missing(text: &str) -> Self {
        Shown {
            text: text.into(),
            state: State::Missing,
        }
    }

    pub fn unreadable(text: impl Into<String>) -> Self {
        Shown {
            text: text.into(),
            state: State::Unreadable,
        }
    }

    /// Like in a printed data frame, where strings have no quotes.
    pub fn string(string: Option<Text>) -> Self {
        let Some(string) = string else {
            return Shown::missing("<NA>");
        };
        // One more, so that `cut` knows that there are others.
        let longest = LONGEST + 1;
        match &string.text {
            Some(text) => Shown::value(escape(text.chars().take(longest), None)),
            // A character takes four bytes at most.
            None => {
                let start = string.bytes.get(..4 * longest).unwrap_or(string.bytes);
                bytes(string.encoding, start)
            }
        }
        .cut()
    }

    /// A string with its line breaks, and with its end.
    pub fn whole_string(string: Option<Text>) -> Self {
        match string {
            Some(Text {
                text: Some(text), ..
            }) => Shown::value(text),
            Some(string) => bytes(string.encoding, string.bytes),
            None => Shown::missing("<NA>"),
        }
    }

    /// Several texts in one. When one of them is cut, or cannot be read, the whole
    /// is too.
    pub fn join(texts: impl IntoIterator<Item = Shown>, separator: &str) -> Self {
        let mut all = Shown::value("");
        for (i, shown) in texts.into_iter().enumerate() {
            // A character takes four bytes at most: what is next would be cut.
            if all.text.len() > 4 * LONGEST {
                break;
            }
            if i > 0 {
                all.text.push_str(separator);
            }
            all.text.push_str(&shown.text);
            if matches!(shown.state, State::Unreadable | State::Cut) {
                all.state = shown.state;
            }
        }
        all.cut()
    }

    pub fn name(name: &Name) -> Self {
        match name {
            Name::Text(text) => Shown::value(escape(text.chars(), None)).cut(),
            Name::Unreadable { .. } => Shown::unreadable(name.to_string()),
        }
    }

    /// Keeps the start of a text that is too long for a cell.
    pub fn cut(mut self) -> Self {
        if let Some((end, _)) = self.text.char_indices().nth(LONGEST) {
            self.text.truncate(end);
            self.state = State::Cut;
        }
        self
    }
}

/// Bytes that are not a text, as R writes them.
fn bytes(encoding: TextEncoding, bytes: &[u8]) -> Shown {
    let prefix = match encoding {
        // A number that R rounds in a way we cannot foresee.
        TextEncoding::Number => return Shown::value(String::from_utf8_lossy(bytes)),
        TextEncoding::Bytes => "\\\\x",
        _ => "\\x",
    };
    let hidden = |byte: &u8| format!("{prefix}{byte:02x}");
    let text: String = match encoding {
        TextEncoding::Utf8 | TextEncoding::Unknown => bytes
            .utf8_chunks()
            .map(|chunk| {
                let invalid: String = chunk.invalid().iter().map(hidden).collect();
                escape(chunk.valid().chars(), None) + &invalid
            })
            .collect(),
        _ => bytes
            .iter()
            .map(|byte| match byte.is_ascii() {
                true => escape([char::from(*byte)].into_iter(), None),
                false => hidden(byte),
            })
            .collect(),
    };
    Shown::unreadable(text)
}

/// Writes what cannot be printed as R does: `\n`, `\001`, `\u2028`. `quote` is
/// also written with a backslash.
pub fn escape(characters: impl Iterator<Item = char>, quote: Option<char>) -> String {
    let mut text = String::new();
    for c in characters {
        match c {
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            '\u{7}' => text.push_str("\\a"),
            '\u{8}' => text.push_str("\\b"),
            '\u{b}' => text.push_str("\\v"),
            '\u{c}' => text.push_str("\\f"),
            '\0'..='\x1f' | '\x7f' => text.push_str(&format!("\\{:03o}", u32::from(c))),
            '\u{80}'..='\u{9f}' | '\u{2028}' | '\u{2029}' => {
                text.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            c if Some(c) == quote => text.extend(['\\', c]),
            c => text.push(c),
        }
    }
    text
}

/// A string as R code.
pub fn quoted(text: &str) -> String {
    format!("\"{}\"", escape(text.chars(), Some('"')))
}
