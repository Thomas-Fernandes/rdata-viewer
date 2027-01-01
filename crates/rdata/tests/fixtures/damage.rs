//! Damages valid files at random, always in the same way, to look for crashes.

use std::io::Read;

/// The damaged copies of a file. The damage is done under the compression,
/// which would hide it from the parser.
pub fn copies(file: &[u8], count: u64) -> impl Iterator<Item = Vec<u8>> {
    let mut content = Vec::new();
    if file.starts_with(&[0x1f, 0x8b]) {
        let mut decoder = flate2::read::GzDecoder::new(file);
        decoder.read_to_end(&mut content).expect("a gzip file");
    } else {
        content.extend(file);
    }
    (1..=count).map(move |seed| damaged(content.clone(), seed))
}

fn damaged(mut content: Vec<u8>, seed: u64) -> Vec<u8> {
    let mut random = Random(seed);
    for _ in 0..=random.below(3) {
        let position = random.below(content.len());
        content[position] = [0, 1, 0x7f, 0x80, 0xff, random.below(256) as u8][random.below(6)];
    }
    if random.below(10) == 0 {
        content.truncate(random.below(content.len()));
    }
    content
}

/// SplitMix64: small, and the same numbers everywhere.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) % limit as u64) as usize
    }
}
