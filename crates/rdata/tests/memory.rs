//! Memory needed to read a large file. Only WebAssembly can tell its peak: its
//! memory never shrinks.

#![cfg(target_arch = "wasm32")]

use std::io::{self, Read};
use std::iter::once;

use flate2::Compression;
use flate2::read::GzEncoder;

const ROWS: u32 = 3_000_000;

#[test]
fn peak_is_at_most_one_and_a_half_times_the_values() {
    let start = memory();
    let document = rdata::read(|| Ok(table()), 1000, 0).expect("the table without its columns");
    drop(document);
    let used = memory() - start;
    assert!(used < 1 << 20, "{used} bytes to skip the columns");

    let texts: usize = (0..ROWS).map(|row| text(row).len()).sum();
    // For each row: an integer, a double, a string and where it ends.
    let values = (4 + 8 + 4) * ROWS as usize + texts;
    let document = rdata::read(|| Ok(table()), u64::MAX, 0).expect("the table");
    let peak = memory() as f64 / values as f64;
    drop(document);
    println!("peak: {peak:.2} times the values");
    assert!(peak <= 1.5, "{peak:.2} times the values");
}

fn memory() -> usize {
    core::arch::wasm32::memory_size::<0>() * 65536
}

fn text(row: u32) -> String {
    format!("row {row}")
}

/// A compressed list of three columns, written while it is read.
fn table() -> impl Read {
    let header = once([b"X\n".as_slice(), &numbers(&[2, 0, 0, 19, 3])].concat());
    let integers = (0..ROWS).map(|row| numbers(&[row]));
    let doubles = (0..ROWS).map(|row| f64::from(row).to_be_bytes().to_vec());
    let strings = (0..ROWS).map(|row| {
        let text = text(row);
        [&numbers(&[9, text.len() as u32]), text.as_bytes()].concat()
    });
    let file = header
        .chain(once(numbers(&[13, ROWS])))
        .chain(integers)
        .chain(once(numbers(&[14, ROWS])))
        .chain(doubles)
        .chain(once(numbers(&[16, ROWS])))
        .chain(strings);
    let file = Pieces {
        pieces: file,
        current: io::Cursor::default(),
    };
    GzEncoder::new(file, Compression::fast())
}

fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|x| x.to_be_bytes()).collect()
}

struct Pieces<I> {
    pieces: I,
    current: io::Cursor<Vec<u8>>,
}

impl<I: Iterator<Item = Vec<u8>>> Read for Pieces<I> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let length = self.current.read(buffer)?;
        if length > 0 {
            return Ok(length);
        }
        self.current = io::Cursor::new(self.pieces.next().unwrap_or_default());
        self.current.read(buffer)
    }
}
