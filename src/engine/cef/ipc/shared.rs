use super::{Delivery, HOST, diagnostics, now, send, token};
use crate::ipc::ring::{BYTES, Kind, Overflow, Ring, SLOTS};
use cef::*;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashMap, ptr::NonNull};

const PREFIX: &str = "jixo.ring.";
const PROBE_MS: u64 = 1500;

const MAX_RINGS: usize = 8;

struct Region {
    _region: SharedMemoryRegion,
    pointer: NonNull<Ring>,
    generation: u64,
}
impl Region {
    fn open(message: &ProcessMessage, key: &str) -> Option<Self> {
        if message.is_valid() == 0 {
            return None;
        }
        let region = message.shared_memory_region()?;
        if region.is_valid() == 0 || region.size() != BYTES {
            return None;
        }
        let pointer = NonNull::new(region.memory().cast::<Ring>())?;
        if !pointer.as_ptr().is_aligned() {
            return None;
        }
        let value = Self {
            _region: region,
            pointer,
            generation: generation(key)?,
        };
        value.ring().validate(value.generation).ok()?;
        Some(value)
    }
    fn ring(&self) -> &Ring {
        unsafe { self.pointer.as_ref() }
    }
}
fn generation(key: &str) -> Option<u64> {
    if key.len() != 32 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(&key[..16], 16).ok()
}
struct Lease {
    region: Region,
    consumer: i32,
    challenge: String,
    pending: Option<u32>,
    consumed: u64,
    last_progress: u64,
    bytes: u64,
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.region.ring().close()
    }
}
#[derive(Default)]
pub(super) struct Leases(HashMap<String, Lease>);
impl Leases {
    fn take(&mut self, key: &str) -> Option<Lease> {
        let lease = self.0.remove(key)?;
        diagnostics::record(
            "ipc.ring.release",
            json!({"active":self.0.len(),"bytes":lease.bytes,"slots":lease.region.ring().published().saturating_sub(1)}),
        );
        Some(lease)
    }
}
fn offer(frame: &Frame, nonce: &str, key: &str, consumer: i32, id: u32) -> Option<()> {
    if super::super::capabilities().shared_buffers
        == crate::engine::capabilities::SharedBufferSupport::Unsupported
        || std::env::var_os("JIXO_IPC_DISABLE_RING").is_some()
        || !HOST.with_borrow(|s| {
            s.rings.0.len() < MAX_RINGS && s.broker.shared_consumer(key) == Some(consumer)
        })
    {
        return None;
    }
    let name = format!("{PREFIX}{nonce}.{key}");
    let builder =
        shared_process_message_builder_create(Some(&CefString::from(name.as_str())), BYTES)?;
    if builder.is_valid() == 0 {
        return None;
    }
    unsafe {
        Ring::initialize_region(builder.memory().cast(), builder.size(), generation(key)?).ok()?
    };
    let mut message = builder.build()?;
    let region = Region::open(&message, key)?;
    let challenge = token().ok()?;
    region
        .ring()
        .write(
            region.generation,
            challenge.as_bytes(),
            Kind::Reliable,
            Overflow::Reject,
        )
        .ok()?;
    let lease = Lease {
        region,
        consumer,
        challenge,
        pending: Some(id),
        consumed: 0,
        last_progress: now(),
        bytes: 0,
    };
    HOST.with_borrow_mut(|s| s.rings.0.insert(key.to_owned(), lease));
    frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    Some(())
}
fn opened(consumer: i32, key: &str, id: u32, enabled: bool) -> Delivery {
    Delivery {
        to: consumer,
        header: json!({"kind":"ok","channel":key,"id":id,"sharedMemory":enabled}),
        data: Vec::new(),
    }
}
pub(super) fn acknowledge(consumer: i32, header: &str) -> Option<Delivery> {
    let (key, proof) = header.strip_prefix("ring:")?.split_once(':')?;
    HOST.with_borrow_mut(|host| {
        let lease = host.rings.0.get_mut(key)?;
        if lease.consumer != consumer || host.broker.shared_consumer(key) != Some(consumer) {
            return None;
        }
        if diagnostics::enabled()
            && std::env::var_os("JIXO_IPC_TEST_DROP_PROBE_ACK").is_some()
            && std::env::args_os().any(|arg| arg.as_encoded_bytes().starts_with(b"--ipc-test="))
            && proof == lease.challenge
        {
            return None;
        }
        let id = lease.pending.take()?;
        let ring = lease.region.ring();
        let enabled = proof == lease.challenge
            && ring.validate(lease.region.generation).is_ok()
            && ring.published() == 1
            && ring.consumed() == 1
            && now().saturating_sub(lease.last_progress) < PROBE_MS;
        if enabled {
            lease.consumed = 1;
            lease.last_progress = now()
        } else {
            host.rings.take(key);
        }
        diagnostics::record(
            "ipc.ring.probe",
            json!({"enabled":enabled,"regionBytes":BYTES}),
        );
        Some(opened(consumer, key, id, enabled))
    })
}
fn stalled(published: u64, consumed: u64, last_progress: u64, time: u64) -> bool {
    published.checked_sub(consumed).is_none_or(|n| {
        n > SLOTS as u64
            || (n > 0 && time.saturating_sub(last_progress) >= crate::ipc::CONSUMER_TIMEOUT)
    })
}
pub(super) fn sweep() -> Vec<Delivery> {
    let time = now();
    HOST.with_borrow_mut(|host| {
        let mut messages = host.broker.expire(time);
        let mut remove = Vec::new();
        for (key, lease) in &mut host.rings.0 {
            if let Some(id) = lease.pending {
                if time.saturating_sub(lease.last_progress) >= PROBE_MS
                    && host.broker.shared_consumer(key) == Some(lease.consumer)
                {
                    diagnostics::record(
                        "ipc.ring.timeout",
                        json!({"consumed":lease.region.ring().consumed()}),
                    );
                    messages.push(opened(lease.consumer, key, id, false));
                    remove.push(key.clone());
                }
                continue;
            }
            let ring = lease.region.ring();
            let consumed = ring.consumed();
            if consumed > lease.consumed {
                lease.last_progress = time;
                lease.consumed = consumed;
            }
            if consumed < lease.consumed
                || stalled(ring.published(), consumed, lease.last_progress, time)
                || ring.validate(lease.region.generation).is_err()
            {
                messages.extend(host.broker.retire_ring(key));
            }
        }
        for key in remove {
            host.rings.take(&key);
        }
        messages
    })
}
pub(super) fn retire(msg: &Delivery) -> Option<Delivery> {
    if msg.header["kind"] != "closed" {
        return None;
    }
    let key = msg.header["channel"].as_str()?;
    let lease = HOST.with_borrow_mut(|s| s.rings.take(key))?;
    Some(Delivery::error(
        lease.consumer,
        lease.pending?,
        crate::ipc::Error::Closed,
    ))
}
pub(super) fn route(frame: &Frame, nonce: &str, msg: &mut Delivery) -> bool {
    let Some(key) = msg.header["channel"].as_str() else {
        return false;
    };
    if msg.header["kind"] == "ok"
        && msg.header.get("sharedMemory").is_none()
        && let Some(id) = msg.header["id"].as_u64()
    {
        return offer(frame, nonce, key, msg.to, id as u32).is_some();
    }
    if msg.data.is_empty()
        || !(msg.header["kind"] == "bytes"
            || (msg.header["kind"] == "event" && msg.header["binary"] == true))
    {
        return false;
    }
    let sequence = HOST.with_borrow_mut(|s| {
        let lease = s.rings.0.get_mut(key)?;
        if lease.pending.is_some()
            || msg.to != lease.consumer
            || s.broker.shared_consumer(key) != Some(msg.to)
        {
            return None;
        }
        let ring = lease.region.ring();
        if ring.published() == ring.consumed() {
            lease.last_progress = now();
        }
        let sequence = ring
            .write(
                lease.region.generation,
                &msg.data,
                Kind::Reliable,
                Overflow::Reject,
            )
            .ok()?;
        lease.bytes += msg.data.len() as u64;
        Some(sequence)
    });
    if let Some(sequence) = sequence {
        msg.header["ringSequence"] = json!(sequence);
        msg.data.clear();
    }
    false
}
thread_local! {static REGIONS:RefCell<HashMap<(i32,String),Region>>=RefCell::default();}
pub(super) fn forget(id: i32) {
    REGIONS.with_borrow_mut(|r| r.retain(|(browser, _), _| *browser != id))
}
pub(super) fn accept(
    id: i32,
    frame: &Frame,
    nonce: &str,
    name: &str,
    message: &ProcessMessage,
) -> Option<()> {
    let (target, key) = name.strip_prefix(PREFIX)?.split_once('.')?;
    if target != nonce {
        return None;
    }
    generation(key)?;
    let result = Region::open(message, key).and_then(|region| {
        let (0, Kind::Reliable, bytes) = region.ring().read(region.generation).ok()? else {
            return None;
        };
        let challenge = String::from_utf8(bytes).ok()?;
        generation(&challenge)?;
        REGIONS.with_borrow_mut(|r| r.insert((id, key.to_owned()), region));
        Some(challenge)
    });
    send(
        frame,
        ProcessId::BROWSER,
        nonce,
        0,
        &format!("ring:{key}:{}", result.unwrap_or_default()),
        &[],
    )
}
pub(super) fn consume(id: i32, header: &str, data: &mut Vec<u8>) -> Option<()> {
    let h: Value = serde_json::from_str(header).ok()?;
    if h.get("ringSequence").is_none() && h["kind"] != "closed" && h["sharedMemory"] != false {
        return Some(());
    }
    let key = (id, h["channel"].as_str()?.to_owned());
    REGIONS.with_borrow_mut(|regions| {
        if h["kind"] == "closed" || h["sharedMemory"] == false {
            regions.remove(&key);
            return Some(());
        }
        let sequence = h["ringSequence"].as_u64()?;
        let region = regions.get(&key)?;
        let (received, Kind::Reliable, bytes) = region.ring().read(region.generation).ok()? else {
            return None;
        };
        if sequence != received {
            return None;
        }
        *data = bytes;
        Some(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stalled_or_impossible_cursors_are_retired() {
        assert!(stalled(4, 3, 50, 5050));
        assert!(!stalled(4, 4, 50, 7000));
        assert!(!stalled(4, 3, 50, 5049));
        assert!(stalled(2, 3, 1, 1));
        assert!(stalled(100, 1, 1, 1));
    }
}
