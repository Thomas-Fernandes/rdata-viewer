//! Where things are in a file.

use std::fmt;
use std::str::FromStr;

use serde::{Serialize, Serializer};
use ts_rs::TS;

/// The way to an element from the top of the file, written like `0/3/@2`. It
/// holds positions and not names, which can be absent, repeated or unreadable:
/// it always finds the same element again in the same file.
#[derive(Debug, Clone, Default, PartialEq, Eq, TS)]
#[ts(type = "string")]
pub struct Path(pub Vec<Step>);

/// Positions are counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// An object of the file, an element, a column or a variable.
    Item(u64),
    /// An attribute, or the slot of an S4 object.
    Attribute(u64),
    /// A matrix in an array.
    Slice(u64),
    /// The environment of a function.
    Environment,
}

impl Path {
    pub fn with(&self, step: Step) -> Self {
        let mut steps = self.0.clone();
        steps.push(step);
        Path(steps)
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, step) in self.0.iter().enumerate() {
            if i > 0 {
                write!(f, "/")?;
            }
            match step {
                Step::Item(k) => write!(f, "{k}")?,
                Step::Attribute(k) => write!(f, "@{k}")?,
                Step::Slice(k) => write!(f, "#{k}")?,
                Step::Environment => write!(f, "env")?,
            }
        }
        Ok(())
    }
}

impl Serialize for Path {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl FromStr for Path {
    type Err = std::num::ParseIntError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let steps = text.split('/').filter(|step| !step.is_empty());
        let steps = steps.map(|step| {
            if step == "env" {
                return Ok(Step::Environment);
            }
            if let Some(k) = step.strip_prefix('@') {
                return k.parse().map(Step::Attribute);
            }
            if let Some(k) = step.strip_prefix('#') {
                return k.parse().map(Step::Slice);
            }
            step.parse().map(Step::Item)
        });
        steps.collect::<Result<_, _>>().map(Path)
    }
}
