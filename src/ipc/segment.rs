use super::{Error, Result};
use sha2::{Digest, Sha256};

pub const PIECE: usize = 256 * 1024;
pub const MAX_SEGMENT: usize = 256 * 1024 * 1024;
pub(super) const POOL_LIMIT: usize = 320 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Upload {
    parts: Vec<Vec<u8>>,
    pub size: usize,
    hash: Sha256,
}

impl Upload {
    pub fn push(&mut self, bytes: Vec<u8>) -> Result<()> {
        if bytes.is_empty()
            || bytes.len() > PIECE
            || self.size + bytes.len() > MAX_SEGMENT
            || self.parts.len() >= 4096
        {
            return Err(Error::Quota);
        }
        self.hash.update(&bytes);
        self.size += bytes.len();
        self.parts.push(bytes);
        Ok(())
    }
    pub fn commit(self, deadline: u64) -> Segment {
        let mut offset = 0;
        let parts = self
            .parts
            .into_iter()
            .map(|part| {
                offset += part.len();
                (offset, part)
            })
            .collect();
        Segment {
            parts,
            size: self.size,
            checksum: format!("{:x}", self.hash.finalize()),
            deadline,
        }
    }
}

pub(super) struct Segment {
    parts: Vec<(usize, Vec<u8>)>,
    pub size: usize,
    pub checksum: String,
    pub deadline: u64,
}

impl Segment {
    pub fn read(&self, offset: usize, length: usize) -> Result<Vec<u8>> {
        if !(1..=PIECE).contains(&length)
            || offset.checked_add(length).is_none_or(|end| end > self.size)
        {
            return Err(Error::Range);
        }
        let first = self.parts.partition_point(|(end, _)| *end <= offset);
        let mut data = Vec::with_capacity(length);
        for (end, part) in &self.parts[first..] {
            let start = offset.saturating_sub(end - part.len());
            let take = (length - data.len()).min(part.len() - start);
            data.extend_from_slice(&part[start..start + take]);
            if data.len() == length {
                break;
            }
        }
        Ok(data)
    }
}
