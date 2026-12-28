use crate::{bundle::valid_id, profile::ProfileName};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub peer: String,
    pub service: String,
    pub incoming: bool,
    pub stream: bool,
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
        let right = parts.next();
        if !valid_id(peer)
            || !valid_name(service)
            || !matches!(right, None | Some("stream"))
            || parts.next().is_some()
            || result.len() >= 64
        {
            return Err("Invalid IPC permission".into());
        }
        result.push(Grant {
            peer: peer.into(),
            service: service.into(),
            incoming,
            stream: right.is_some(),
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

impl Identity {
    pub(super) fn permits(&self, peer: &str, service: &str, incoming: bool, stream: bool) -> bool {
        self.grants.iter().any(|grant| {
            grant.incoming == incoming
                && grant.peer == peer
                && grant.service == service
                && (!stream || grant.stream)
        })
    }
}
