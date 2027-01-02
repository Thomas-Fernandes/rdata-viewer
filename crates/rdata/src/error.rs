use std::fmt;
use std::io;
use std::rc::Rc;

use crate::text::Name;

/// Why a file is refused. In words, it is only the reason, for the person who
/// opens it.
#[derive(Debug)]
pub enum Error {
    /// The bytes could not be obtained or decompressed.
    Io(io::Error),
    UnexpectedEof {
        offset: u64,
    },
    NotSerialized,
    /// What the file describes takes more memory than one file may use.
    TooLarge,
    /// The computer has no memory left for it.
    OutOfMemory,
    /// The file may be fine, but this reader does not know how to read it.
    Unsupported {
        what: String,
        path: Path,
        offset: u64,
    },
    /// R never writes this.
    Malformed {
        msg: String,
        path: Path,
        offset: u64,
    },
}

pub type Result<T> = std::result::Result<T, Error>;

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Error::Io(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "{error}"),
            Error::UnexpectedEof { offset } => {
                write!(f, "it ends after {} bytes", grouped(*offset))
            }
            Error::NotSerialized => write!(f, "this is not an R data file"),
            Error::TooLarge | Error::OutOfMemory => {
                write!(f, "opening this file takes too much memory")
            }
            Error::Unsupported { what, path, offset } => {
                write!(f, "cannot read {what}{path} (byte {})", grouped(*offset))
            }
            Error::Malformed { msg, path, offset } => {
                write!(f, "{msg}{path} (byte {})", grouped(*offset))
            }
        }
    }
}

/// Written like `4,216`.
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// One level of an object.
#[derive(Debug, Clone)]
pub enum Step {
    /// Counted from 0.
    Element(u64),
    Tag(Rc<Name>),
    Attribute(Rc<Name>),
    /// Something that has no name in R code.
    Part(&'static str),
}

/// Where something is in a file, shown like R code: `$fit[[2]]@names`.
#[derive(Debug, Clone, Default)]
pub struct Path(pub Vec<Step>);

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        /// A damaged file can hold objects inside each other a thousand times.
        const SHOWN: usize = 8;
        if !self.0.is_empty() {
            write!(f, " at ")?;
        }
        for step in self.0.iter().take(SHOWN) {
            match step {
                Step::Element(k) => write!(f, "[[{}]]", k + 1)?,
                Step::Tag(name) => write!(f, "${}", shorten(&name.to_string()))?,
                Step::Attribute(name) => write!(f, "@{}", shorten(&name.to_string()))?,
                Step::Part(part) => write!(f, "<{part}>")?,
            }
        }
        if self.0.len() > SHOWN {
            write!(f, "...")?;
        }
        Ok(())
    }
}

/// The start of a text that comes from a file and may be of any length.
pub fn shorten(text: &str) -> String {
    const LONGEST: usize = 40;
    let mut short: String = text.chars().take(LONGEST).collect();
    if short.len() < text.len() {
        short.push_str("...");
    }
    short
}
