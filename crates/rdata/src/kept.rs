//! The long vectors that are kept while the file is read, because a screen
//! starts with them: it would have to read the whole file again.

use crate::error::Error;
use crate::sexp::Value;

#[derive(Default)]
pub struct Kept {
    /// How many bytes can still be kept.
    pub room: usize,
    /// Whether some were, even for a while.
    is_used: bool,
    /// Whether one of them is damaged.
    pub is_damaged: bool,
    /// Whether a long vector was left in the file.
    pub is_partial: bool,
    /// Each with its [`Skipped::offset`](crate::Skipped::offset).
    pub vectors: Vec<(u64, Value)>,
}

/// What an object is for the screen that shows the file first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The objects of an .RData, together.
    File,
    /// An object of the file, or a column. This many lists with a class can still
    /// be inside each other in it: tables, and times in them.
    Shown(u8),
    /// In a list of the file. A table is shown, and nothing else.
    Listed,
    /// The names, the levels or the labels of something that is shown.
    Label,
    /// Inside something else: it is shown only when somebody asks for it.
    Inside,
}

impl Role {
    pub const OBJECT: Role = Role::Shown(2);

    /// The role of the elements of a list, which can be a table.
    pub fn of_elements(self, has_class: bool) -> Role {
        match (self, has_class) {
            (Role::File, _) => Role::OBJECT,
            (Role::Shown(more @ 1..), true) => Role::Shown(more - 1),
            (Role::Listed, true) => Role::Shown(1),
            (Role::OBJECT, false) => Role::Listed,
            (Role::Label, false) => Role::Label,
            _ => Role::Inside,
        }
    }
}

impl Kept {
    pub fn new(room: usize) -> Self {
        Kept {
            room,
            ..Kept::default()
        }
    }

    /// Decides whether to keep a vector of this size or more. The first ones are
    /// kept: once one is refused for its size, so are all those after it.
    pub fn accept(&mut self, role: Role, size: u64) -> bool {
        let is_wanted = matches!(role, Role::Shown(_) | Role::Label);
        let is_kept = is_wanted && size <= self.room as u64;
        if is_wanted && !is_kept {
            self.room = 0;
        }
        self.is_used |= is_kept;
        self.is_partial |= !is_kept;
        is_kept
    }

    /// Keeps a vector, unless it is larger than what was accepted or not whole.
    pub fn add(&mut self, offset: u64, vector: Value, is_whole: bool) {
        match self.room.checked_sub(vector.size()) {
            Some(left) if is_whole => {
                self.room = left;
                self.vectors.push((offset, vector));
            }
            _ => {
                self.room = 0;
                self.is_partial = true;
            }
        }
    }

    /// Whether the file may open when nothing is kept.
    pub fn explains(&self, error: &Error) -> bool {
        match error {
            Error::TooLarge | Error::OutOfMemory => self.is_used,
            Error::Malformed { .. } => self.is_damaged,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use crate::{Document, Result, Strings};

    const NUMBERS: &str = "13\n3\n1\n2\n3\n";
    const FRAME: u32 = 19 + 256;
    const LIST: u32 = 19;

    fn texts(text: &str, count: usize) -> String {
        format!("16\n{count}\n") + &format!("262153\n{}\n{text}\n", text.len()).repeat(count)
    }

    fn list(kind: u32, elements: &[&str]) -> String {
        format!("{kind}\n{}\n{}", elements.len(), elements.concat())
    }

    fn pairlist(value: &str) -> String {
        format!("1026\n1\n262153\n1\na\n{value}254\n")
    }

    /// Opens a file where every vector is long, and counts how many times.
    fn open(object: &str, room: usize) -> (Result<Document>, u32) {
        open_content(&format!("A\n2\n263682\n131840\n{object}"), room)
    }

    fn open_content(content: &str, room: usize) -> (Result<Document>, u32) {
        let count = Cell::new(0);
        let open = || {
            count.set(count.get() + 1);
            Ok(content.as_bytes())
        };
        let document = crate::read(open, 0, room);
        let count = count.get();
        if let Ok(document) = &document {
            let without = crate::read(open, 0, 0).unwrap();
            assert_eq!(
                format!("{:?}", document.root),
                format!("{:?}", without.root)
            );
        }
        (document, count)
    }

    fn count_kept(object: &str, room: usize) -> usize {
        let (document, count) = open(object, room);
        assert_eq!(count, 1);
        document.unwrap().kept.len()
    }

    #[test]
    fn texts_are_kept_for_what_they_take() {
        let table = |count| list(FRAME, &[NUMBERS, &texts("some text", count), NUMBERS]);
        assert_eq!(count_kept(&table(30), 1000), 3);
        // Enough for a place for each, then for exactly the numbers and 12 texts.
        for room in [12 + 30 * Strings::EACH, 12 + 12 * (9 + Strings::EACH)] {
            assert_eq!(count_kept(&table(30), room), 1, "the texts are too long");
        }
        // Left out long before there is no room.
        assert_eq!(count_kept(&table(9000), 100_000), 1);
    }

    #[test]
    fn only_the_first_tables_are_kept() {
        let table = list(FRAME, &[NUMBERS, NUMBERS]);
        let times = list(FRAME, &[&list(FRAME, &[NUMBERS, NUMBERS]), NUMBERS]);
        for (object, expected) in [
            (NUMBERS, 1),
            (&table, 2),
            (&times, 3),
            (&list(LIST, &[NUMBERS, &table, &times]), 5),
            (&list(LIST, &[&list(LIST, &[&table])]), 0),
            (&list(FRAME, &["13\n0\n", &table]), 0),
            (&list(FRAME, &[&list(FRAME, &[&table])]), 0),
            (&pairlist(&table), 2),
            (&pairlist(NUMBERS), 0),
            (&pairlist(&pairlist(&table)), 0),
        ] {
            assert_eq!(count_kept(object, 1000), expected, "{object:?}");
            // As an object of an .RData.
            let object = pairlist(object);
            let (document, _) =
                open_content(&format!("RDA2\nA\n2\n263682\n131840\n{object}"), 1000);
            assert_eq!(document.unwrap().kept.len(), expected, "{object:?}");
        }
    }

    /// A file is only read again when what is kept may be why it is refused.
    #[test]
    fn a_refused_file_is_read_once() {
        for (rest, expected) in [
            ("13\n3\n1\n", "it ends after"),
            ("99\n", "objects of unknown type"),
        ] {
            let table = list(FRAME, &[NUMBERS, NUMBERS, rest]);
            let (document, count) = open(&table, 1000);
            let error = document.unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
            assert_eq!(count, 1, "{error}");
        }
        // The texts take too much, and what is after them is skipped.
        let damaged = texts("some text", 30).replacen("30", "31", 1) + "13\n";
        let (document, count) = open(&list(FRAME, &[&damaged]), 31 * Strings::EACH);
        let error = document.unwrap_err().to_string();
        assert!(error.contains("expected a string"), "{error}");
        assert_eq!(count, 1, "{error}");
        // Only the first strings of a column that is left in the file are checked.
        let strings = "262153\n1\na\n".repeat(10) + "262153\n1\n\\0\n";
        let (document, count) = open(&format!("16\n11\n{strings}"), 1000);
        assert!(document.unwrap().kept.is_empty());
        assert_eq!(count, 2);
    }
}
