use crate::{bundle::valid_id, profile::ProfileName};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub peer: String,
    pub service: String,
    pub incoming: bool,
    pub stream: bool,
    pub shared_memory: bool,
}

pub(super) fn valid_name(name: &str) -> bool {
    (1..=96).contains(&name.len())
        && name.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
}

pub(crate) fn grants(metadata: &Value) -> Result<Vec<Grant>, String> {
    let mut result = Vec::new();
    for text in metadata["dweb_permissions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let mut parts = text.split(':');
        let incoming = match parts.next() {
            Some("ipc") => false,
            Some("ipc-accept") => true,
            _ => continue,
        };
        let peer = parts.next().unwrap_or_default();
        let service = parts.next().unwrap_or_default();
        if !valid_id(peer) || !valid_name(service) || result.len() >= 64 {
            return Err("Invalid IPC permission".into());
        }
        let mut stream = false;
        let mut shared_memory = false;
        for right in parts {
            match right {
                "stream" if !stream => stream = true,
                "shared-memory" if !shared_memory => shared_memory = true,
                _ => return Err("Invalid IPC permission".into()),
            }
        }
        if shared_memory && !stream {
            return Err("Shared memory requires stream permission".into());
        }
        result.push(Grant {
            peer: peer.into(),
            service: service.into(),
            incoming,
            stream,
            shared_memory,
        });
    }
    Ok(result)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub module: String,
    pub digest: String,
    pub parent: ProfileName,
    pub profile: ProfileName,
    pub generation: u64,
    pub grants: Vec<Grant>,
}

pub(super) enum Access {
    Request,
    Stream,
    SharedMemory,
}

impl Identity {
    pub(super) fn permits(
        &self,
        peer: &str,
        service: &str,
        incoming: bool,
        access: Access,
    ) -> bool {
        self.grants.iter().any(|grant| {
            grant.incoming == incoming
                && grant.peer == peer
                && grant.service == service
                && match access {
                    Access::Request => true,
                    Access::Stream => grant.stream,
                    Access::SharedMemory => grant.stream && grant.shared_memory,
                }
        })
    }
}
