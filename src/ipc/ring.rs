use std::sync::atomic::{
    AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::time::{Duration, Instant};

pub const SLOTS: usize = 16;
pub const CAPACITY: usize = super::PIECE;
pub const BYTES: usize = size_of::<Ring>();
const MAGIC: u64 = 0x4a49584f49504301;
const BUSY: u64 = u64::MAX;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingError {
    InvalidLayout,
    StaleGeneration,
    Closed,
    Full,
    Empty,
    InvalidLength,
    Timeout,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    Reject,
    Wait(Duration),
    DropOldest,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum Kind {
    Reliable,
    Audio,
    Video,
}
#[repr(C, align(64))]
struct Cursor(AtomicU64);
#[repr(C, align(64))]
struct Payload([AtomicU64; CAPACITY / 8]);
#[repr(C, align(64))]
struct Slot {
    sequence: AtomicU64,
    length: AtomicU64,
    kind: AtomicU64,
    payload: Payload,
}
#[repr(C, align(64))]
pub struct Ring {
    magic: AtomicU64,
    generation: AtomicU64,
    closed: AtomicU64,
    producer: Cursor,
    consumer: Cursor,
    slots: [Slot; SLOTS],
}
impl Ring {
    pub fn allocate(generation: u64) -> Box<Self> {
        let mut ring = unsafe { Box::<Self>::new_zeroed().assume_init() };
        ring.initialize(generation);
        ring
    }
    fn initialize(&mut self, generation: u64) {
        self.generation.store(generation, Relaxed);
        for (i, slot) in self.slots.iter().enumerate() {
            slot.sequence.store(i as u64, Relaxed);
        }
        self.magic.store(MAGIC, Release);
    }
    pub(crate) unsafe fn initialize_region(
        ptr: *mut u8,
        size: usize,
        generation: u64,
    ) -> Result<(), RingError> {
        if ptr.is_null() || size != BYTES || !ptr.cast::<Self>().is_aligned() {
            return Err(RingError::InvalidLayout);
        }
        unsafe {
            ptr.write_bytes(0, BYTES);
            (*ptr.cast::<Self>()).initialize(generation)
        }
        Ok(())
    }
    pub(crate) fn validate(&self, generation: u64) -> Result<(), RingError> {
        if self.magic.load(Acquire) != MAGIC {
            return Err(RingError::InvalidLayout);
        }
        if self.generation.load(Acquire) != generation {
            return Err(RingError::StaleGeneration);
        }
        if self.closed.load(Acquire) != 0 {
            return Err(RingError::Closed);
        }
        Ok(())
    }
    pub fn close(&self) {
        self.closed.store(1, Release)
    }
    pub fn consumed(&self) -> u64 {
        self.consumer.0.load(Acquire)
    }
    pub fn published(&self) -> u64 {
        self.producer.0.load(Acquire)
    }
    pub fn write(
        &self,
        generation: u64,
        data: &[u8],
        kind: Kind,
        overflow: Overflow,
    ) -> Result<u64, RingError> {
        if !(1..=CAPACITY).contains(&data.len()) {
            return Err(RingError::InvalidLength);
        }
        let start = Instant::now();
        loop {
            self.validate(generation)?;
            let pos = self.published();
            if pos >= BUSY - SLOTS as u64 {
                self.close();
                return Err(RingError::Closed);
            }
            let slot = &self.slots[pos as usize % SLOTS];
            if slot
                .sequence
                .compare_exchange(pos, BUSY, Acquire, Relaxed)
                .is_ok()
            {
                let (chunks, tail) = data.as_chunks::<8>();
                for (word, chunk) in slot.payload.0.iter().zip(chunks) {
                    word.store(u64::from_ne_bytes(*chunk), Relaxed);
                }

                if !tail.is_empty() {
                    let mut last = [0; 8];
                    last[..tail.len()].copy_from_slice(tail);
                    slot.payload.0[data.len() / 8].store(u64::from_ne_bytes(last), Relaxed);
                }
                slot.length.store(data.len() as u64, Relaxed);
                slot.kind.store(kind as u64, Relaxed);
                self.validate(generation)?;
                slot.sequence.store(pos + 1, Release);
                self.producer.0.store(pos + 1, Release);
                return Ok(pos);
            }
            match overflow {
                Overflow::Wait(timeout) if start.elapsed() < timeout => std::thread::yield_now(),
                Overflow::Wait(_) => return Err(RingError::Timeout),
                Overflow::DropOldest
                    if kind != Kind::Reliable
                        && pos.checked_sub(self.consumed()) == Some(SLOTS as u64) =>
                {
                    let oldest = pos - SLOTS as u64;
                    if slot
                        .sequence
                        .compare_exchange(oldest + 1, BUSY, Acquire, Relaxed)
                        .is_err()
                    {
                        return Err(RingError::Full);
                    }
                    if slot.kind.load(Relaxed) == Kind::Reliable as u64 {
                        slot.sequence.store(oldest + 1, Release);
                        return Err(RingError::Full);
                    }
                    self.release(oldest, slot);
                }
                _ => return Err(RingError::Full),
            }
        }
    }
    fn release(&self, pos: u64, slot: &Slot) {
        self.consumer.0.store(pos + 1, Release);
        slot.sequence.store(pos + SLOTS as u64, Release);
    }
    pub fn read(&self, generation: u64) -> Result<(u64, Kind, Vec<u8>), RingError> {
        self.validate(generation)?;
        let pos = self.consumed();
        if pos >= BUSY - SLOTS as u64 {
            return Err(RingError::Closed);
        }
        let slot = &self.slots[pos as usize % SLOTS];
        slot.sequence
            .compare_exchange(pos + 1, BUSY, Acquire, Relaxed)
            .map_err(|_| RingError::Empty)?;
        let len = slot.length.load(Relaxed) as usize;
        if !(1..=CAPACITY).contains(&len) {
            self.close();
            return Err(RingError::InvalidLength);
        }
        let kind = match slot.kind.load(Relaxed) {
            0 => Kind::Reliable,
            1 => Kind::Audio,
            2 => Kind::Video,
            _ => {
                self.close();
                return Err(RingError::InvalidLayout);
            }
        };
        let mut data = vec![0; len];
        let (chunks, tail) = data.as_chunks_mut::<8>();
        for (chunk, word) in chunks.iter_mut().zip(&slot.payload.0) {
            chunk.copy_from_slice(&word.load(Relaxed).to_ne_bytes());
        }

        if !tail.is_empty() {
            tail.copy_from_slice(
                &slot.payload.0[len / 8].load(Relaxed).to_ne_bytes()[..tail.len()],
            );
        }
        self.validate(generation)?;
        self.release(pos, slot);
        Ok((pos, kind, data))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_media_can_drop_oldest_but_reliable_slots_cannot_be_evicted() {
        let ring = Ring::allocate(9);
        for i in 0..SLOTS {
            ring.write(9, &[i as u8], Kind::Video, Overflow::Reject)
                .unwrap();
        }
        assert_eq!(
            ring.write(9, b"a", Kind::Audio, Overflow::Reject),
            Err(RingError::Full)
        );
        assert_eq!(
            ring.write(9, b"a", Kind::Audio, Overflow::Wait(Duration::ZERO)),
            Err(RingError::Timeout)
        );
        assert_eq!(
            ring.write(9, b"audio", Kind::Audio, Overflow::DropOldest),
            Ok(SLOTS as u64)
        );
        for i in 1..SLOTS {
            assert_eq!(ring.read(9), Ok((i as u64, Kind::Video, vec![i as u8])));
        }
        assert_eq!(
            ring.read(9),
            Ok((SLOTS as u64, Kind::Audio, b"audio".to_vec()))
        );
        for _ in 0..SLOTS {
            ring.write(9, b"rpc", Kind::Reliable, Overflow::Reject)
                .unwrap();
        }
        assert_eq!(
            ring.write(9, b"video", Kind::Video, Overflow::DropOldest),
            Err(RingError::Full)
        );
        assert_eq!(ring.read(9).unwrap().2, b"rpc");
    }
    #[test]
    fn publication_survives_wraparound_and_close_discards_unread_slots() {
        let ring = Ring::allocate(7);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for i in 0..10_000u64 {
                    assert_eq!(
                        ring.write(
                            7,
                            &i.to_le_bytes(),
                            Kind::Reliable,
                            Overflow::Wait(Duration::from_secs(5))
                        ),
                        Ok(i)
                    );
                }
            });
            let start = Instant::now();
            for i in 0..10_000u64 {
                loop {
                    match ring.read(7) {
                        Ok((n, _, bytes)) => {
                            assert_eq!(n, i);
                            assert_eq!(bytes, i.to_le_bytes());
                            break;
                        }
                        Err(RingError::Empty) if start.elapsed() < Duration::from_secs(15) => {
                            std::thread::yield_now()
                        }
                        other => panic!("{other:?}"),
                    }
                }
            }
        });
        assert_eq!(ring.read(8), Err(RingError::StaleGeneration));
        assert_eq!(
            ring.write(7, &[], Kind::Audio, Overflow::Reject),
            Err(RingError::InvalidLength)
        );
        ring.write(7, b"x", Kind::Reliable, Overflow::Reject)
            .unwrap();
        ring.close();
        assert_eq!(ring.read(7), Err(RingError::Closed));
        assert_eq!(
            ring.write(7, b"x", Kind::Audio, Overflow::Reject),
            Err(RingError::Closed)
        );
    }
    #[test]
    fn blocked_producer_observes_close_and_cannot_reuse_a_retired_generation() {
        let mut ring = Ring::allocate(1);
        assert_eq!(std::mem::offset_of!(Slot, payload) % 64, 0);
        for _ in 0..SLOTS {
            ring.write(1, b"old", Kind::Reliable, Overflow::Reject)
                .unwrap();
        }
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                ring.write(
                    1,
                    b"blocked",
                    Kind::Reliable,
                    Overflow::Wait(Duration::from_secs(5)),
                )
            });
            ring.close();
            assert_eq!(writer.join().unwrap(), Err(RingError::Closed));
        });
        let pointer = std::ptr::from_mut(ring.as_mut()).cast();
        unsafe { Ring::initialize_region(pointer, BYTES, 2).unwrap() };
        assert_eq!(ring.read(1), Err(RingError::StaleGeneration));
        assert_eq!(
            ring.write(1, b"stale", Kind::Video, Overflow::Reject),
            Err(RingError::StaleGeneration)
        );
        assert_eq!(ring.read(2), Err(RingError::Empty));
        assert_eq!(
            ring.write(2, b"new", Kind::Reliable, Overflow::Reject),
            Ok(0)
        );
        assert_eq!(ring.read(2).unwrap().2, b"new");
    }
    #[test]
    fn invalid_layout_or_length_never_exposes_memory() {
        assert_eq!(
            unsafe { Ring::initialize_region(std::ptr::null_mut(), 0, 9) },
            Err(RingError::InvalidLayout)
        );
        let ring = Ring::allocate(1);
        ring.write(1, b"x", Kind::Reliable, Overflow::Reject)
            .unwrap();
        ring.slots[0].length.store(u64::MAX, Relaxed);
        assert_eq!(ring.read(1), Err(RingError::InvalidLength));
        assert_eq!(ring.read(1), Err(RingError::Closed));
    }
}
