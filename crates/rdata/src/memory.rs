//! Counts the memory that a file asks for. A tiny file can describe a billion
//! objects, and a program cannot go on once it has no memory left.
//!
//! A vector grows in one of two ways: twice as large each time when nobody knows
//! how many elements will come, or by steps up to the length that the file
//! announces.

use crate::error::{Error, Result};

/// What one file can use. WebAssembly has at most 4 GB, and needs more than
/// this while a vector moves to a larger place.
pub const LIMIT: u64 = 2 << 30;
/// What an allocation costs besides its content, or a little less: 8 bytes in
/// WebAssembly, 16 elsewhere.
pub const OVERHEAD: usize = 2 * size_of::<usize>();

pub struct Memory {
    left: u64,
}

impl Memory {
    pub fn new(limit: u64) -> Self {
        Memory { left: limit }
    }

    /// Counts a small object. Rust stops the program when it cannot create one,
    /// so the limit has to come first.
    pub fn count(&mut self, bytes: usize) -> Result<()> {
        self.take(bytes.saturating_add(OVERHEAD))
    }

    fn take(&mut self, bytes: usize) -> Result<()> {
        let left = self.left.checked_sub(bytes as u64);
        self.left = left.ok_or(Error::TooLarge)?;
        Ok(())
    }

    /// Makes room for `more` elements after those of `v`.
    pub fn reserve<T>(&mut self, v: &mut Vec<T>, more: usize) -> Result<()> {
        let new = more.saturating_sub(v.capacity() - v.len());
        let bytes = new.saturating_mul(size_of::<T>());
        // A vector that grows gives its first place back.
        let overhead = if v.capacity() == 0 { OVERHEAD } else { 0 };
        self.take(bytes.saturating_add(overhead))?;
        v.try_reserve_exact(more).map_err(|_| Error::OutOfMemory)
    }

    /// Makes room for at least one more element, when nobody knows how many
    /// will come.
    fn grow<T>(&mut self, v: &mut Vec<T>) -> Result<()> {
        if v.len() < v.capacity() {
            return Ok(());
        }
        self.reserve(v, v.len().max(1))
    }

    pub fn push<T>(&mut self, v: &mut Vec<T>, element: T) -> Result<()> {
        self.grow(v)?;
        v.push(element);
        Ok(())
    }

    pub fn extend(&mut self, v: &mut Vec<u8>, bytes: &[u8]) -> Result<()> {
        if v.capacity() - v.len() < bytes.len() {
            self.reserve(v, bytes.len().max(v.len()))?;
        }
        v.extend_from_slice(bytes);
        Ok(())
    }

    /// Drops a vector that was only needed for a while.
    pub fn free<T>(&mut self, v: Vec<T>) {
        if v.capacity() > 0 {
            self.left += (v.capacity() * size_of::<T>() + OVERHEAD) as u64;
        }
    }

    /// Gives back the room that a vector does not use.
    pub fn shrink<T>(&mut self, v: &mut Vec<T>) {
        let before = v.capacity();
        v.shrink_to_fit();
        self.left += ((before - v.capacity()) * size_of::<T>()) as u64;
    }

    /// Makes room for at least one more of the `n` elements that a file
    /// announces. It may lie, so the room is at most 16 times what was really
    /// read. The last move then only needs a sixteenth more than `n`.
    pub fn make_room<T>(&mut self, v: &mut Vec<T>, n: u64) -> Result<()> {
        const FIRST: u64 = 16;
        const STEP: u64 = 16;
        if v.len() < v.capacity() {
            return Ok(());
        }
        let read = v.len() as u64;
        let mut room = n;
        while room / STEP > read.max(FIRST) {
            room /= STEP;
        }
        let more = usize::try_from(room.saturating_sub(read)).map_err(|_| Error::TooLarge)?;
        self.reserve(v, more)
    }

    /// A vector of `n` elements.
    pub fn filled<T: Clone + Default>(
        &mut self,
        n: u64,
        read: impl FnMut(&mut [T]) -> Result<()>,
    ) -> Result<Vec<T>> {
        let mut v = Vec::new();
        self.fill(&mut v, n, read)?;
        Ok(v)
    }

    /// Replaces the content of `v` by `n` elements.
    pub fn fill<T: Clone + Default>(
        &mut self,
        v: &mut Vec<T>,
        n: u64,
        mut read: impl FnMut(&mut [T]) -> Result<()>,
    ) -> Result<()> {
        /// Small enough for the cache of the processor.
        const STEP: usize = 1 << 17;
        v.clear();
        while (v.len() as u64) < n {
            self.make_room(v, n)?;
            let start = v.len();
            let left = usize::try_from(n - start as u64).unwrap_or(usize::MAX);
            v.resize(v.capacity().min(start + STEP.min(left)), T::default());
            read(v.get_mut(start..).unwrap_or_default())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_announced_length_is_not_trusted() {
        let mut v: Vec<i32> = Vec::new();
        Memory::new(LIMIT).make_room(&mut v, 200_000_000).unwrap();
        assert!(v.capacity() <= 256);
    }

    #[test]
    fn everything_is_counted() {
        let mut memory = Memory::new(1000);
        let mut v = Vec::new();
        while memory.push(&mut v, 0_u64).is_ok() {}
        assert_eq!(v.len(), 64);
        assert!(memory.count(1000).is_err());
        v.truncate(1);
        memory.shrink(&mut v);
        assert!(memory.count(500).is_ok());
    }

    #[test]
    fn what_is_dropped_is_given_back() {
        let mut memory = Memory::new(1000);
        for _ in 0..100 {
            let mut v = Vec::new();
            (0..100).for_each(|i| memory.push(&mut v, i).unwrap());
            memory.free(v);
        }
        assert_eq!(memory.left, 1000);
    }
}
