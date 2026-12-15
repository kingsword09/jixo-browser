//! The host uses scoped handles. Only renderer-side integer IDs cross the
//! per-document object boundary.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Port {
    scope: Scope,
    id: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Payload {
    Text(String),
    Bytes(Vec<u8>),
}

#[derive(Debug)]
pub enum Command {
    Create,
    Post {
        to: Option<Port>,
        data: Payload,
        transfer: Vec<Port>,
    },
    Read(Port),
    Close(Port),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Channel(Port, Port),
    Message(Payload, Vec<Port>),
    Done,
}

impl Default for Scope {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl Scope {
    pub fn encode(self, command: &Command) -> Result<String, String> {
        let id = |port: Port| {
            (port.scope == self)
                .then_some(port.id)
                .ok_or("Port belongs to another document")
        };
        let request = match command {
            Command::Create => json!({"op":"create"}),
            Command::Read(port) => json!({"op":"read","id":id(*port)?}),
            Command::Close(port) => json!({"op":"close","id":id(*port)?}),
            Command::Post { to, data, transfer } => {
                let ids = transfer
                    .iter()
                    .copied()
                    .map(id)
                    .collect::<Result<Vec<_>, _>>()?;
                if ids
                    .iter()
                    .enumerate()
                    .any(|(i, value)| ids[..i].contains(value))
                    || to.is_some_and(|target| transfer.contains(&target))
                {
                    return Err("Invalid transfer list".into());
                }
                let payload = match data {
                    Payload::Text(text) => json!({"text":text}),
                    Payload::Bytes(bytes) => json!({"bytes":STANDARD.encode(bytes)}),
                };
                json!({"op":"post","id":to.map(id).transpose()?,"payload":payload,"transfer":ids})
            }
        };
        Ok(request.to_string())
    }

    pub fn decode(self, command: &Command, raw: &str) -> Result<Reply, String> {
        let value: Value = serde_json::from_str(raw).map_err(|_| "Malformed web message")?;
        let port = |value: &Value| {
            let id = value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|v| *v != 0)
                .ok_or("Invalid message port")?;
            Ok::<_, String>(Port { scope: self, id })
        };
        match command {
            Command::Create => {
                let a = port(&value[0])?;
                let b = port(&value[1])?;
                if a == b || value.as_array().is_none_or(|v| v.len() != 2) {
                    return Err("Invalid message channel".into());
                }
                Ok(Reply::Channel(a, b))
            }
            Command::Read(_) => {
                let ports = value["ports"]
                    .as_array()
                    .ok_or("Missing port list")?
                    .iter()
                    .map(port)
                    .collect::<Result<Vec<_>, _>>()?;
                let payload = match (value["text"].as_str(), value["bytes"].as_str()) {
                    (Some(text), None) => Payload::Text(text.into()),
                    (None, Some(encoded)) => Payload::Bytes(
                        STANDARD
                            .decode(encoded)
                            .map_err(|_| "Invalid binary web message")?,
                    ),
                    _ => return Err("Unsupported message payload".into()),
                };
                Ok(Reply::Message(payload, ports))
            }
            Command::Post { .. } | Command::Close(_) if value == true => Ok(Reply::Done),
            _ => Err("Missing message acknowledgement".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_belong_to_one_document_and_transfer_only_once() {
        let scope = Scope::default();
        let Reply::Channel(a, b) = scope.decode(&Command::Create, "[1,2]").unwrap() else {
            panic!()
        };
        let post = |transfer| Command::Post {
            to: Some(a),
            data: Payload::Text("引号\"\\\n".into()),
            transfer,
        };
        assert!(scope.encode(&post(vec![a])).is_err());
        assert!(scope.encode(&post(vec![b, b])).is_err());
        assert!(Scope::default().encode(&Command::Read(b)).is_err());
        let raw = scope.encode(&post(vec![b])).unwrap();
        let json: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["payload"]["text"], "引号\"\\\n");
        for bad in ["[0,2]", "[2,2]", "[1]", "[1,2,3]", "null"] {
            assert!(scope.decode(&Command::Create, bad).is_err());
        }
    }

    #[test]
    fn binary_web_messages_preserve_nuls_and_high_bytes() {
        let scope = Scope::default();
        let port = Port { scope, id: 1 };
        let bytes = vec![0, 42, 255, 128, 0];
        let raw = scope
            .encode(&Command::Post {
                to: None,
                data: Payload::Bytes(bytes.clone()),
                transfer: vec![port],
            })
            .unwrap();
        let encoded: Value = serde_json::from_str(&raw).unwrap();
        let reply = json!({"bytes":encoded["payload"]["bytes"],"ports":[1]});
        assert_eq!(
            scope
                .decode(&Command::Read(port), &reply.to_string())
                .unwrap(),
            Reply::Message(Payload::Bytes(bytes), vec![port])
        );
        assert!(
            scope
                .decode(&Command::Read(port), r#"{"bytes":"!!","ports":[]}"#)
                .is_err()
        );
    }
}
