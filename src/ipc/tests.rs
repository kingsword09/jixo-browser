use super::*;
use crate::profile::ProfileName;
use sha2::{Digest, Sha256};

const CLIENT: &str = "editor.demo.dweb";
const SERVICE: &str = "photos.demo.dweb";
fn identity(incoming: bool) -> Identity {
    let (module, peer, direction) = if incoming {
        (SERVICE, CLIENT, "ipc-accept")
    } else {
        (CLIENT, SERVICE, "ipc")
    };
    Identity {
        module: module.into(),
        digest: "a".repeat(64),
        parent: ProfileName::default(),
        profile: ProfileName::new(module, "revision").unwrap(),
        generation: 1,
        grants: grants(
            &json!({"dweb_permissions":[format!("{direction}:{peer}:media.read:stream")]}),
        )
        .unwrap(),
    }
}
fn setup(client: Identity, provider: Identity) -> Broker {
    let mut b = Broker::default();
    b.bind(1, client).unwrap();
    b.bind(2, provider).unwrap();
    b.dispatch(
        2,
        1,
        Command::Serve {
            service: "media.read".into(),
        },
        vec![],
        0,
    )
    .unwrap();
    b
}
fn connected() -> (Broker, String) {
    let mut b = setup(identity(false), identity(true));
    let channel = b.open(1, SERVICE.into(), "media.read".into(), 0).unwrap();
    (b, channel)
}
fn request(ch: &str, stream: bool) -> Command {
    Command::Request {
        channel: ch.into(),
        method: "echo".into(),
        binary: true,
        stream,
        timeout: 500,
    }
}
fn check_error(result: Result<Vec<Delivery>>, error: Error) {
    assert_eq!(result.err(), Some(error))
}

#[test]
fn exact_bilateral_permissions_and_profile_scope() {
    for invalid in [
        "ipc:*.dweb:abc",
        "ipc:photos.demo.dweb:*",
        "ipc:photos.demo.dweb:read:write",
        "ipc:photos.demo.dweb:read:stream:extra",
    ] {
        assert!(grants(&json!({"dweb_permissions":[invalid]})).is_err());
    }
    for i in 0..3 {
        let mut p = identity(true);
        let mut c = identity(false);
        match i {
            0 => p.parent = ProfileName::browser("other").unwrap(),
            1 => p.grants[0].peer = "third.demo.dweb".into(),
            _ => c.grants.clear(),
        }
        let mut b = setup(c, p);
        assert_eq!(
            b.open(1, SERVICE.into(), "media.read".into(), 0),
            Err(Error::Denied)
        );
    }
    let mut p = identity(true);
    p.grants[0].stream = false;
    let mut b = setup(identity(false), p);
    let ch = b.open(1, SERVICE.into(), "media.read".into(), 0).unwrap();
    check_error(
        b.dispatch(1, 1, request(&ch, true), vec![], 1),
        Error::Denied,
    );
    let mut c = identity(false);
    c.profile = c.profile.private("session").unwrap();
    assert_eq!(b.bind(3, c), Err(Error::Denied));
    assert!(
        serde_json::from_value::<Command>(
            json!({"op":"open","target":SERVICE,"service":"media.read","sender":CLIENT})
        )
        .is_err()
    );
}

#[test]
fn bounded_credit_is_returned_by_cancellation_reply_and_timeout() {
    let (mut b, ch) = connected();
    check_error(
        b.dispatch(1, 1, request(&ch, false), vec![0; CONTROL + 1], 0),
        Error::Quota,
    );
    for seq in 2..10 {
        b.dispatch(1, seq, request(&ch, false), vec![1; CONTROL], 0)
            .unwrap();
    }
    check_error(
        b.dispatch(1, 10, request(&ch, false), vec![1], 0),
        Error::Quota,
    );
    b.dispatch(
        1,
        11,
        Command::Cancel {
            channel: ch.clone(),
            request: 2,
        },
        vec![],
        0,
    )
    .unwrap();
    let reply = |request| Command::Reply {
        channel: ch.clone(),
        request,
        binary: true,
        failed: false,
    };
    check_error(b.dispatch(2, 2, reply(2), vec![], 0), Error::Closed);
    check_error(b.dispatch(1, 12, reply(3), vec![], 0), Error::Closed);
    b.dispatch(2, 3, reply(3), vec![], 0).unwrap();
    for seq in 13..15 {
        b.dispatch(1, seq, request(&ch, false), vec![0; CONTROL], 0)
            .unwrap();
    }
    check_error(
        b.dispatch(1, 14, request(&ch, false), vec![], 0),
        Error::Invalid,
    );
    let output = b.expire(500);
    assert_eq!(
        output
            .iter()
            .filter(|m| m.header["code"] == "TIMEOUT")
            .count(),
        8
    );
    assert_eq!(
        output
            .iter()
            .filter(|m| m.header["kind"] == "cancel")
            .count(),
        8
    );
    check_error(b.dispatch(2, 4, reply(4), vec![], 501), Error::Closed);
    b.dispatch(1, 15, request(&ch, false), vec![1; CONTROL], 501)
        .unwrap();
}

#[test]
fn event_ack_and_close_are_scoped_to_channel_roles() {
    let (mut b, ch) = connected();
    let emit = || Command::Emit {
        channel: ch.clone(),
        name: "change".into(),
        binary: true,
    };
    for id in 2..34 {
        b.dispatch(2, id, emit(), vec![1], 0).unwrap();
    }
    check_error(b.dispatch(2, 34, emit(), vec![], 0), Error::Quota);
    let ack = || Command::Ack {
        channel: ch.clone(),
        event: 2,
    };
    check_error(b.dispatch(2, 35, ack(), vec![], 0), Error::Closed);
    b.dispatch(1, 1, ack(), vec![], 0).unwrap();
    b.dispatch(2, 36, emit(), vec![], 0).unwrap();
    assert_eq!(b.expire(CHANNEL_LIFE).len(), 2);
    assert!(!b.active());
}

#[test]
fn committed_segments_are_immutable_scoped_and_reclaimed() {
    for mode in 0..4 {
        let (mut b, ch) = connected();
        b.dispatch(1, 1, request(&ch, true), vec![], 0).unwrap();
        let push = || Command::Push {
            channel: ch.clone(),
            request: 1,
        };
        for (id, data) in [(2, b"abc".to_vec()), (3, b"def".to_vec())] {
            b.dispatch(2, id, push(), data, 0).unwrap();
        }
        assert_eq!(b.storage(), 6);
        let commit = |length| Command::Commit {
            channel: ch.clone(),
            request: 1,
            length,
            mime: "image/png".into(),
        };
        check_error(b.dispatch(2, 4, commit(5), vec![], 0), Error::Invalid);
        let reply = b.dispatch(2, 5, commit(6), vec![], 0).unwrap();
        assert_eq!(
            reply[0].header["checksum"],
            format!("{:x}", Sha256::digest(b"abcdef"))
        );
        let blob = reply[0].header["blob"].as_str().unwrap().to_owned();
        check_error(b.dispatch(2, 6, push(), vec![1], 1), Error::Closed);
        let read = |key: &str, offset| Command::Read {
            channel: key.into(),
            blob: blob.clone(),
            offset,
            length: 4,
        };
        let other = b.open(1, SERVICE.into(), "media.read".into(), 1).unwrap();
        check_error(b.dispatch(1, 2, read(&other, 0), vec![], 1), Error::Closed);
        check_error(b.dispatch(2, 7, read(&ch, 0), vec![], 1), Error::Closed);
        check_error(
            b.dispatch(1, 3, read(&ch, usize::MAX), vec![], 1),
            Error::Range,
        );
        assert_eq!(
            b.dispatch(1, 4, read(&ch, 1), vec![], 2).unwrap()[0].data,
            b"bcde"
        );
        match mode {
            0 => {
                b.dispatch(
                    1,
                    5,
                    Command::Release {
                        channel: ch.clone(),
                        blob: blob.clone(),
                    },
                    vec![],
                    3,
                )
                .unwrap();
            }
            1 => {
                b.expire(LEASE);
            }
            _ => {
                let id = mode - 1;
                b.revoke(id);
                let mut replacement = identity(id == 2);
                replacement.generation += 1;
                b.bind(id, replacement).unwrap();
            }
        }
        assert_eq!(b.storage(), 0);
        check_error(
            b.dispatch(1, 6, read(&ch, 1), vec![], LEASE + 1),
            Error::Closed,
        );
    }
}

#[test]
fn unfinished_upload_is_freed_on_timeout_and_service_stop() {
    for timeout in [true, false] {
        let (mut b, ch) = connected();
        b.dispatch(1, 1, request(&ch, true), vec![], 0).unwrap();
        b.dispatch(
            2,
            2,
            Command::Push {
                channel: ch,
                request: 1,
            },
            vec![42; PIECE],
            0,
        )
        .unwrap();
        if timeout {
            b.expire(500);
        } else {
            b.dispatch(
                2,
                3,
                Command::Stop {
                    service: "media.read".into(),
                },
                vec![],
                10,
            )
            .unwrap();
        }
        assert_eq!(b.storage(), 0);
    }
}

#[test]
fn duplicate_release_and_replaced_provider_cannot_reuse_descriptors() {
    let (mut broker, channel) = connected();
    broker
        .dispatch(1, 1, request(&channel, true), vec![], 0)
        .unwrap();
    broker
        .dispatch(
            2,
            2,
            Command::Push {
                channel: channel.clone(),
                request: 1,
            },
            vec![9; 16],
            1,
        )
        .unwrap();
    let replies = broker
        .dispatch(
            2,
            3,
            Command::Commit {
                channel: channel.clone(),
                request: 1,
                mime: "application/octet-stream".into(),
                length: 16,
            },
            vec![],
            2,
        )
        .unwrap();
    let blob = replies[0].header["blob"].as_str().unwrap().to_string();
    let release = || Command::Release {
        channel: channel.clone(),
        blob: blob.clone(),
    };
    broker.dispatch(1, 2, release(), vec![], 3).unwrap();
    check_error(broker.dispatch(1, 3, release(), vec![], 4), Error::Closed);
    assert_eq!(broker.storage(), 0);
    let mut updated = identity(true);
    updated.digest = "b".repeat(64);
    updated.profile = ProfileName::new(SERVICE, "next-revision").unwrap();
    assert_eq!(broker.bind(2, updated.clone()), Err(Error::Denied));
    broker.revoke(2);
    broker.bind(2, updated).unwrap();
    check_error(
        broker.dispatch(1, 4, request(&channel, false), vec![], 5),
        Error::Closed,
    );
    assert_eq!(
        broker.open(1, SERVICE.into(), "media.read".into(), 6),
        Err(Error::Denied)
    );
}
