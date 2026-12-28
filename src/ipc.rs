#[cfg(all(
    test,
    any(
        target_os = "macos",
        all(target_os = "windows", target_arch = "x86_64")
    )
))]
mod mapping;
mod permission;
pub mod ring;
mod segment;
#[cfg(test)]
mod tests;

pub(crate) use permission::grants;
use permission::{Access, valid_name};
pub use permission::{Grant, Identity};
pub use segment::{MAX_SEGMENT, PIECE};
use segment::{POOL_LIMIT, Segment, Upload};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub const CONTROL: usize = 64 * 1024;
const CREDIT: usize = 512 * 1024;
const CALLS: usize = 32;
const LEASE: u64 = 30_000;
pub(crate) const CONSUMER_TIMEOUT: u64 = 5_000;
const CHANNEL_LIFE: u64 = 300_000;
type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Denied,
    Closed,
    Invalid,
    Quota,
    Range,
    Expired,
    Failed,
}

impl Error {
    pub fn code(self) -> &'static str {
        match self {
            Self::Denied => "DENIED",
            Self::Closed => "CLOSED",
            Self::Invalid => "INVALID",
            Self::Quota => "QUOTA",
            Self::Range => "RANGE",
            Self::Expired => "TIMEOUT",
            Self::Failed => "FAILED",
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command {
    Serve {
        service: String,
    },
    Stop {
        service: String,
    },
    Open {
        target: String,
        service: String,
        #[serde(default, rename = "sharedMemory")]
        shared_memory: bool,
    },
    Request {
        channel: String,
        method: String,
        binary: bool,
        stream: bool,
        timeout: u32,
    },
    Cancel {
        channel: String,
        request: u32,
    },
    Reply {
        channel: String,
        request: u32,
        binary: bool,
        failed: bool,
    },
    Emit {
        channel: String,
        name: String,
        binary: bool,
    },
    Ack {
        channel: String,
        event: u32,
    },
    Push {
        channel: String,
        request: u32,
    },
    Commit {
        channel: String,
        request: u32,
        mime: String,
        length: usize,
    },
    Read {
        channel: String,
        blob: String,
        offset: usize,
        length: usize,
    },
    Release {
        channel: String,
        blob: String,
    },
    Close {
        channel: String,
    },
}

impl Command {
    pub fn limit(&self) -> usize {
        match self {
            Self::Request { .. } | Self::Reply { .. } | Self::Emit { .. } => CONTROL,
            Self::Push { .. } => PIECE,
            _ => 0,
        }
    }
}

pub struct Delivery {
    pub to: i32,
    pub header: Value,
    pub data: Vec<u8>,
}

impl Delivery {
    fn new(to: i32, header: Value) -> Self {
        Self {
            to,
            header,
            data: Vec::new(),
        }
    }
    fn bytes(mut self, data: Vec<u8>) -> Self {
        self.data = data;
        self
    }
    pub fn error(to: i32, id: u32, error: Error) -> Self {
        Self::new(to, json!({"kind":"error","id":id,"code":error.code()}))
    }
}

struct Document {
    identity: Identity,
    services: HashSet<String>,
    sequence: u32,
}

struct Pending {
    deadline: u64,
    size: usize,
    upload: Option<Upload>,
}

struct Event {
    size: usize,
    deadline: u64,
}

struct Channel {
    client: i32,
    provider: i32,
    service: String,
    stream: bool,
    shared_memory: bool,
    deadline: u64,
    pending: HashMap<u32, Pending>,
    events: HashMap<u32, Event>,
    blobs: HashMap<String, Segment>,
}

impl Channel {
    fn check_credit(&self, size: usize) -> Result<()> {
        let used = self.pending.values().map(|p| p.size).sum::<usize>()
            + self.events.values().map(|e| e.size).sum::<usize>();
        if self.pending.len() + self.events.len() >= CALLS || used + size > CREDIT {
            return Err(Error::Quota);
        }
        Ok(())
    }
    fn cancel(&mut self, channel: &str, request: u32) -> Result<Delivery> {
        self.pending.remove(&request).ok_or(Error::Closed)?;
        Ok(Delivery::new(
            self.provider,
            json!({"kind":"cancel","channel":channel,"request":request}),
        ))
    }
    fn storage(&self) -> usize {
        self.pending
            .values()
            .filter_map(|p| p.upload.as_ref())
            .map(|u| u.size)
            .sum::<usize>()
            + self.blobs.values().map(|b| b.size).sum::<usize>()
    }
}

pub fn token() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Failed)?;
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}

#[derive(Default)]
pub struct Broker {
    documents: HashMap<i32, Document>,
    channels: HashMap<String, Channel>,
}

impl Broker {
    pub fn bind(&mut self, id: i32, identity: Identity) -> Result<()> {
        if self.documents.contains_key(&id)
            || identity.parent.is_private()
            || identity.profile.is_private()
            || identity.generation == 0
            || !crate::bundle::valid_id(&identity.module)
            || identity.digest.len() != 64
            || !identity.digest.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::Denied);
        }
        self.documents.insert(
            id,
            Document {
                identity,
                services: HashSet::new(),
                sequence: 0,
            },
        );
        Ok(())
    }
    pub fn active(&self) -> bool {
        !self.channels.is_empty()
    }
    pub fn storage(&self) -> usize {
        self.channels.values().map(Channel::storage).sum()
    }
    fn close(&mut self, key: &str) -> Vec<Delivery> {
        let Some(ch) = self.channels.remove(key) else {
            return vec![];
        };
        [ch.client, ch.provider]
            .map(|to| Delivery::new(to, json!({"kind":"closed","channel":key})))
            .into()
    }
    fn close_matching(&mut self, matches: impl Fn(&Channel) -> bool) -> Vec<Delivery> {
        let keys: Vec<_> = self
            .channels
            .iter()
            .filter(|(_, ch)| matches(ch))
            .map(|(k, _)| k.clone())
            .collect();
        keys.into_iter().flat_map(|k| self.close(&k)).collect()
    }
    pub fn revoke(&mut self, id: i32) -> Vec<Delivery> {
        self.documents.remove(&id);
        self.close_matching(|ch| ch.client == id || ch.provider == id)
    }
    pub fn expire(&mut self, now: u64) -> Vec<Delivery> {
        let mut output = self.close_matching(|ch| {
            now >= ch.deadline || ch.events.values().any(|event| now >= event.deadline)
        });
        for (key, ch) in &mut self.channels {
            ch.blobs.retain(|_, b| now < b.deadline);
            ch.pending.retain(|&request, p| {
                if now < p.deadline {
                    return true;
                }
                output.push(Delivery::error(ch.client, request, Error::Expired));
                output.push(Delivery::new(
                    ch.provider,
                    json!({"kind":"cancel","channel":key,"request":request}),
                ));
                false
            });
        }
        output
    }
    fn open(
        &mut self,
        from: i32,
        target: String,
        service: String,
        shared_memory: bool,
        now: u64,
    ) -> Result<String> {
        let client = &self.documents[&from].identity;
        if target == client.module || !client.permits(&target, &service, false, Access::Request) {
            return Err(Error::Denied);
        }
        let (&provider, document) = self
            .documents
            .iter()
            .find(|(_, d)| {
                d.identity.parent == client.parent
                    && d.identity.module == target
                    && d.services.contains(&service)
                    && d.identity
                        .permits(&client.module, &service, true, Access::Request)
            })
            .ok_or(Error::Denied)?;
        if self.channels.len() >= 128
            || self
                .channels
                .values()
                .filter(|c| c.client == from || c.provider == provider)
                .count()
                >= 32
        {
            return Err(Error::Quota);
        }
        let key = token()?;
        let stream = client.permits(&target, &service, false, Access::Stream)
            && document
                .identity
                .permits(&client.module, &service, true, Access::Stream);
        let shared_memory = shared_memory
            && stream
            && client.permits(&target, &service, false, Access::SharedMemory)
            && document
                .identity
                .permits(&client.module, &service, true, Access::SharedMemory);
        self.channels.insert(
            key.clone(),
            Channel {
                client: from,
                provider,
                service,
                stream,
                shared_memory,
                deadline: now.saturating_add(CHANNEL_LIFE),
                pending: HashMap::new(),
                events: HashMap::new(),
                blobs: HashMap::new(),
            },
        );
        Ok(key)
    }
    fn channel(&mut self, from: i32, key: &str, provider: bool) -> Result<&mut Channel> {
        self.channels
            .get_mut(key)
            .filter(|c| from == if provider { c.provider } else { c.client })
            .ok_or(Error::Closed)
    }
    pub(crate) fn shared_consumer(&self, key: &str) -> Option<i32> {
        self.channels
            .get(key)
            .filter(|c| c.shared_memory)
            .map(|c| c.client)
    }
    pub(crate) fn retire_ring(&mut self, key: &str) -> Vec<Delivery> {
        if self.shared_consumer(key).is_some() {
            self.close(key)
        } else {
            vec![]
        }
    }
    pub fn receive(
        &mut self,
        from: i32,
        id: u32,
        command: Command,
        bytes: Vec<u8>,
        now: u64,
    ) -> Vec<Delivery> {
        let mut output = self.expire(now);
        match self.dispatch(from, id, command, bytes, now) {
            Ok(messages) => output.extend(messages),
            Err(error) => output.push(Delivery::error(from, id, error)),
        }
        output
    }
    fn dispatch(
        &mut self,
        from: i32,
        id: u32,
        command: Command,
        bytes: Vec<u8>,
        now: u64,
    ) -> Result<Vec<Delivery>> {
        use Command::*;
        let doc = self.documents.get_mut(&from).ok_or(Error::Closed)?;
        if id <= doc.sequence {
            return Err(Error::Invalid);
        }
        doc.sequence = id;
        if bytes.len() > command.limit() {
            return Err(Error::Quota);
        }
        let ok = Delivery::new(from, json!({"kind":"ok","id":id}));
        match command {
            Serve { service } => {
                if !doc
                    .identity
                    .grants
                    .iter()
                    .any(|g| g.incoming && g.service == service)
                {
                    return Err(Error::Denied);
                }
                let owner = doc.identity.module.clone();
                let parent = doc.identity.parent.clone();
                if self.documents.values().any(|d| {
                    d.identity.module == owner
                        && d.identity.parent == parent
                        && d.services.contains(&service)
                }) {
                    return Err(Error::Denied);
                }
                self.documents
                    .get_mut(&from)
                    .unwrap()
                    .services
                    .insert(service);
            }
            Stop { service } => {
                if !doc.services.remove(&service) {
                    return Err(Error::Denied);
                }
                let mut replies =
                    self.close_matching(|c| c.provider == from && c.service == service);
                replies.push(ok);
                return Ok(replies);
            }
            Open {
                target,
                service,
                shared_memory,
            } => {
                let channel = self.open(from, target, service, shared_memory, now)?;
                return Ok(vec![Delivery::new(
                    from,
                    json!({"kind":"ok","id":id,"channel":channel}),
                )]);
            }
            Request {
                channel,
                method,
                binary,
                stream,
                timeout,
            } => {
                let peer = doc.identity.module.clone();
                let ch = self.channel(from, &channel, false)?;
                if stream && !ch.stream {
                    return Err(Error::Denied);
                }
                if !valid_name(&method) || !(1..=30_000).contains(&timeout) {
                    return Err(Error::Invalid);
                }
                ch.check_credit(bytes.len())?;
                ch.pending.insert(
                    id,
                    Pending {
                        deadline: now.saturating_add(timeout.into()),
                        size: bytes.len(),
                        upload: stream.then(Upload::default),
                    },
                );
                return Ok(vec![Delivery::new(ch.provider,json!({"kind":"request","request":id,"channel":channel,"peer":peer,"service":ch.service,"method":method,"binary":binary,"stream":stream})).bytes(bytes)]);
            }
            Reply {
                channel,
                request,
                binary,
                failed,
            } => {
                let ch = self.channel(from, &channel, true)?;
                let p = ch.pending.get(&request).ok_or(Error::Closed)?;
                if p.upload.is_some() && !failed {
                    return Err(Error::Invalid);
                }
                ch.pending.remove(&request);
                let reply = if failed {
                    Delivery::error(ch.client, request, Error::Failed)
                } else {
                    Delivery::new(
                        ch.client,
                        json!({"kind":"reply","id":request,"binary":binary}),
                    )
                    .bytes(bytes)
                };
                return Ok(vec![reply, ok]);
            }
            Cancel { channel, request } => {
                let ch = self.channel(from, &channel, false)?;
                return Ok(vec![ch.cancel(&channel, request)?, ok]);
            }
            Emit {
                channel,
                name,
                binary,
            } => {
                if !valid_name(&name) {
                    return Err(Error::Invalid);
                }
                let ch = self.channel(from, &channel, true)?;
                ch.check_credit(bytes.len())?;
                ch.events.insert(
                    id,
                    Event {
                        size: bytes.len(),
                        deadline: now.saturating_add(CONSUMER_TIMEOUT),
                    },
                );
                return Ok(vec![Delivery::new(
                    ch.client,
                    json!({"kind":"event","event":id,"channel":channel,"name":name,"binary":binary}),
                ).bytes(bytes)]);
            }
            Ack { channel, event } => {
                let ch = self.channel(from, &channel, false)?;
                ch.events.remove(&event).ok_or(Error::Closed)?;
                return Ok(vec![
                    Delivery::new(ch.provider, json!({"kind":"ok","id":event})),
                    ok,
                ]);
            }
            Push { channel, request } => {
                if self.storage() + bytes.len() > POOL_LIMIT {
                    return Err(Error::Quota);
                }
                let ch = self.channel(from, &channel, true)?;
                let p = ch.pending.get_mut(&request).ok_or(Error::Closed)?;
                p.upload.as_mut().ok_or(Error::Denied)?.push(bytes)?;
            }
            Commit {
                channel,
                request,
                mime,
                length,
            } => {
                let ch = self.channel(from, &channel, true)?;
                if ch.blobs.len() >= 8 {
                    return Err(Error::Quota);
                }
                if mime.len() > 128
                    || !mime.is_ascii()
                    || mime.bytes().any(|c| c.is_ascii_control())
                {
                    return Err(Error::Invalid);
                }
                let p = ch.pending.get(&request).ok_or(Error::Closed)?;
                if p.upload.as_ref().is_none_or(|u| u.size != length) {
                    return Err(Error::Invalid);
                }
                let blob = token()?;
                let s = ch
                    .pending
                    .remove(&request)
                    .unwrap()
                    .upload
                    .unwrap()
                    .commit(now.saturating_add(LEASE));
                let reply = Delivery::new(
                    ch.client,
                    json!({"kind":"blob","id":request,"blob":blob,"channel":channel,"length":length,"checksum":s.checksum,"mime":mime}),
                );
                ch.blobs.insert(blob, s);
                return Ok(vec![reply, ok]);
            }
            Read {
                channel,
                blob,
                offset,
                length,
            } => {
                let ch = self.channel(from, &channel, false)?;
                let s = ch.blobs.get(&blob).ok_or(Error::Closed)?;
                return Ok(vec![
                    Delivery::new(from, json!({"kind":"bytes","id":id,"channel":channel}))
                        .bytes(s.read(offset, length)?),
                ]);
            }
            Release { channel, blob } => {
                self.channel(from, &channel, false)?
                    .blobs
                    .remove(&blob)
                    .ok_or(Error::Closed)?;
            }
            Close { channel } => {
                self.channel(from, &channel, false)?;
                let mut replies = self.close(&channel);
                replies.push(ok);
                return Ok(replies);
            }
        }
        Ok(vec![ok])
    }
}
