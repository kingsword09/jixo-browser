//! End-to-end host-to-page exchange. Only called in the loopback JS fixture.
use crate::mac::shell::{Action, Tab, current, ports::Ports};
use cef::Browser;
use fde2e_browser::message::{Command, Payload, Port, Reply};

fn fail(error: impl std::fmt::Debug) {
    eprintln!("Web message acceptance failed: {error:?}");
    Action::Quit.later();
}

pub(super) fn start(tab: &Tab, browser: &Browser) {
    Ports::connect(browser, &tab.scripts, |result| {
        let ports = match result {
            Ok(ports) => ports,
            Err(e) => return fail(e),
        };
        let call = ports.clone();
        call.run(Command::Create, move |result| {
            let Ok(Reply::Channel(host, peer)) = result else {
                return fail(result);
            };
            let exchange = Exchange {
                ports,
                host,
                peer,
                nested: None,
            };
            exchange.advance(0, Ok(Reply::Done));
        });
    });
}

fn payload() -> Vec<u8> {
    (0..65_539).map(|i| (i % 256) as u8).collect()
}

struct Exchange {
    ports: Ports,
    host: Port,
    peer: Port,
    nested: Option<Port>,
}

impl Exchange {
    fn advance(mut self, step: u8, reply: Result<Reply, String>) {
        let retired = matches!(&reply,Err(error) if error.contains("Closed or transferred"));
        let next = match (step, &reply) {
            (0, Ok(Reply::Done)) => Command::Post {
                to: None,
                data: Payload::Text("通道 A 🦀".into()),
                transfer: vec![self.peer],
            },
            (1, Ok(Reply::Done)) => Command::Read(self.peer),
            (2, _) if retired => Command::Read(self.host),
            (3, Ok(Reply::Message(Payload::Text(text), ports)))
                if text == "来自页面 🌐" && ports.len() == 1 =>
            {
                self.nested = Some(ports[0]);
                Command::Read(self.host)
            }
            (4, Ok(Reply::Message(Payload::Text(text), ports)))
                if text == "second" && ports.is_empty() =>
            {
                Command::Post {
                    to: self.nested,
                    data: Payload::Bytes(payload()),
                    transfer: vec![],
                }
            }
            (5, Ok(Reply::Done)) => Command::Read(self.nested.unwrap()),
            (6, Ok(Reply::Message(Payload::Bytes(bytes), ports)))
                if *bytes == payload() && ports.is_empty() =>
            {
                Command::Read(self.nested.unwrap())
            }
            (7, Ok(Reply::Message(Payload::Bytes(bytes), ports)))
                if bytes == &[0, 255, 42] && ports.is_empty() =>
            {
                Command::Post {
                    to: None,
                    data: Payload::Bytes(vec![0, 128, 255]),
                    transfer: vec![],
                }
            }
            (8, Ok(Reply::Done)) => Command::Read(self.host),
            (9, Ok(Reply::Message(Payload::Text(text), ports)))
                if text == "window bytes ok" && ports.is_empty() =>
            {
                Command::Close(self.nested.unwrap())
            }
            (10, Ok(Reply::Done)) => Command::Read(self.nested.unwrap()),
            (11, _) if retired => {
                let Some(shell) = current() else { return };
                println!(
                    "CEF nested MessagePort transfer, ordered text, 65539-byte subarray, ArrayBuffer and close confirmed"
                );
                shell
                    .test
                    .previous_port
                    .replace(Some((self.ports, self.host)));
                shell.navigate(&format!(
                    "{}/second",
                    shell.options.url.trim_end_matches("/first")
                ));
                return;
            }
            _ => {
                let detail = match reply {
                    Err(error) => error,
                    Ok(Reply::Message(Payload::Bytes(bytes), _)) => {
                        format!("unexpected bytes, length {}", bytes.len())
                    }
                    Ok(value) => format!("{value:?}"),
                };
                return fail((step, detail));
            }
        };
        self.ports
            .clone()
            .run(next, move |result| self.advance(step + 1, result));
    }
}

pub(super) fn verify_old_document() {
    let Some((ports, port)) = current().and_then(|s| s.test.previous_port.take()) else {
        return fail("Missing previous port");
    };
    ports.run(Command::Read(port), |result| {
        if result == Err("Document replaced".into()) {
            println!("CEF old message port rejected after navigation");
        } else {
            fail(result);
        }
    });
}
