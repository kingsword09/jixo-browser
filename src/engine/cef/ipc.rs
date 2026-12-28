mod renderer;
mod shared;
use super::diagnostics;
use crate::ipc::{Broker, Command, Delivery, Error, Identity, PIECE, token};
use cef::*;
pub use renderer::renderer_app;
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Instant,
};

const NAME: &str = "jixo.ipc";
const VERSION: i32 = 1;
const HEADER: usize = 2048;

pub fn extra_info(identity: Option<&Identity>) -> Option<DictionaryValue> {
    let identity = identity?;
    let caps = super::capabilities().ipc;
    if caps.select(false, false) != Some(crate::engine::capabilities::IpcTransport::Binary)
        || caps.select(true, false) != Some(crate::engine::capabilities::IpcTransport::BlobRef)
    {
        return None;
    }
    let extra = dictionary_value_create()?;
    extra.set_string(
        Some(&CefString::from(NAME)),
        Some(&CefString::from(origin(&identity.module).as_str())),
    );
    Some(extra)
}
fn origin(module: &str) -> String {
    format!("https://www.{module}/")
}
fn owns(frame: &Frame, origin: &str) -> bool {
    frame.is_valid() != 0
        && frame.is_main() != 0
        && CefString::from(&frame.url())
            .to_string()
            .starts_with(origin)
}
fn send(
    frame: &Frame,
    pid: ProcessId,
    nonce: &str,
    id: u32,
    header: &str,
    data: &[u8],
) -> Option<()> {
    if header.len() > HEADER || data.len() > PIECE || id > i32::MAX as u32 {
        return None;
    }
    let mut msg = process_message_create(Some(&CefString::from(NAME)))?;
    let list = msg.argument_list()?;
    if list.set_int(0, VERSION) == 0
        || list.set_string(1, Some(&CefString::from(nonce))) == 0
        || list.set_int(2, id as i32) == 0
        || list.set_string(3, Some(&CefString::from(header))) == 0
    {
        return None;
    }
    if !data.is_empty() && list.set_binary(4, Some(&mut binary_value_create(Some(data))?)) == 0 {
        return None;
    }
    frame.send_process_message(pid, Some(&mut msg));
    Some(())
}
struct Packet {
    nonce: String,
    id: u32,
    header: String,
    data: Vec<u8>,
}
fn small_string(value: CefStringUserfree, max: usize) -> Option<String> {
    let raw: Option<&sys::_cef_string_utf16_t> = (&value).into();
    if raw?.length > max {
        return None;
    }
    let result = CefString::from(&value).to_string();
    (result.len() <= max).then_some(result)
}
fn parse(msg: &ProcessMessage) -> Option<Packet> {
    if small_string(msg.name(), 32)? != NAME {
        return None;
    }
    let list = msg.argument_list()?;
    if !matches!(list.size(), 4 | 5)
        || list.get_type(0) != ValueType::INT
        || list.int(0) != VERSION
        || list.get_type(1) != ValueType::STRING
        || list.get_type(2) != ValueType::INT
        || list.get_type(3) != ValueType::STRING
        || (list.size() == 5 && list.get_type(4) != ValueType::BINARY)
    {
        return None;
    }
    let nonce = small_string(list.string(1), 32)?;
    if nonce.len() != 32 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let id = u32::try_from(list.int(2)).ok()?;
    let header = small_string(list.string(3), HEADER)?;
    let data = if list.size() == 5 {
        let value = list.binary(4)?;
        let len = value.size();
        if !(1..=PIECE).contains(&len) {
            return None;
        }
        let mut buf = vec![0; len];
        if value.data(Some(&mut buf), 0) != len {
            return None;
        }
        buf
    } else {
        Vec::new()
    };
    Some(Packet {
        nonce,
        id,
        header,
        data,
    })
}

#[derive(Clone)]
struct Binding {
    origin: String,
    frame: String,
    nonce: String,
    context: Option<String>,
}
#[derive(Default)]
struct Host {
    endpoints: HashMap<i32, Binding>,
    broker: Broker,
    rings: shared::Leases,
}
thread_local! {
    static HOST: RefCell<Host>=RefCell::default();
    static START:Instant=Instant::now();
    static SCHEDULED:Cell<bool>=const{Cell::new(false)};
}
fn now() -> u64 {
    START.with(|start| start.elapsed().as_millis() as u64)
}
fn current(frame: &Frame, binding: &Binding) -> bool {
    owns(frame, &binding.origin)
        && CefString::from(&frame.identifier()).to_string() == binding.frame
}
fn deliver(messages: Vec<Delivery>) {
    let mut messages = std::collections::VecDeque::from(messages);
    while let Some(mut msg) = messages.pop_front() {
        if let Some(error) = shared::retire(&msg) {
            messages.push_back(error);
        }
        let Some(endpoint) = HOST.with_borrow(|s| s.endpoints.get(&msg.to).cloned()) else {
            continue;
        };
        if let Some(frame) =
            browser_host_get_browser_by_identifier(msg.to).and_then(|b| b.main_frame())
            && current(&frame, &endpoint)
        {
            if shared::route(&frame, &endpoint.nonce, &mut msg) {
                continue;
            }
            send(
                &frame,
                ProcessId::RENDERER,
                &endpoint.nonce,
                0,
                &msg.header.to_string(),
                &msg.data,
            );
        }
    }
    if HOST.with_borrow(|s| s.broker.active())
        && !SCHEDULED.replace(true)
        && post_delayed_task(ThreadId::UI, Some(&mut Sweep::new()), 100) == 0
    {
        SCHEDULED.set(false)
    }
}
wrap_task! {
    struct Sweep;
    impl Task {
        fn execute(&self){
            SCHEDULED.set(false);
            deliver(shared::sweep());
        }
    }
}
pub fn revoke(id: i32) {
    let output = HOST.with_borrow_mut(|s| {
        s.endpoints.remove(&id);
        s.broker.revoke(id)
    });
    if !output.is_empty() && diagnostics::enabled() {
        let bytes = HOST.with_borrow(|s| s.broker.storage());
        diagnostics::record("ipc.storage", json!({"bytes":bytes,"revoked":id}));
    }
    deliver(output);
}
pub fn revoke_module(module: &str) {
    let origin = origin(module);
    let ids: Vec<_> = HOST.with_borrow(|s| {
        s.endpoints
            .iter()
            .filter(|(_, b)| b.origin == origin)
            .map(|(id, _)| *id)
            .collect()
    });
    for id in ids {
        revoke(id)
    }
}
pub fn clear() {
    let old = HOST.replace(Host::default());
    drop(old);
}
pub fn navigate(id: i32, frame: &Frame, identity: Option<Identity>, generation: u64) {
    revoke(id);
    let Some(mut identity) = identity else { return };
    let origin = origin(&identity.module);
    if !owns(frame, &origin) {
        return;
    }
    let Ok(nonce) = token() else { return };
    let binding = Binding {
        origin,
        frame: CefString::from(&frame.identifier()).to_string(),
        nonce,
        context: None,
    };
    identity.generation = generation;
    HOST.with_borrow_mut(|s| {
        if s.broker.bind(id, identity).is_ok() {
            s.endpoints.insert(id, binding);
        }
    });
}
pub fn receive(
    browser: Option<&mut Browser>,
    frame: Option<&mut Frame>,
    source: ProcessId,
    message: Option<&mut ProcessMessage>,
) -> i32 {
    let (Some(browser), Some(frame), Some(message)) = (browser, frame, message) else {
        return 0;
    };
    if source != ProcessId::RENDERER || frame.is_main() == 0 {
        return 0;
    }
    let id = browser.identifier();
    let Some(binding) = HOST.with_borrow(|s| s.endpoints.get(&id).cloned()) else {
        return 0;
    };
    if !current(frame, &binding) || !browser.main_frame().is_some_and(|f| current(&f, &binding)) {
        return 0;
    }
    let Some(packet) = parse(message) else {
        return 0;
    };
    if packet.id == 0
        && packet.header == "hello"
        && packet.data.is_empty()
        && binding.context.is_none()
    {
        HOST.with_borrow_mut(|s| {
            if let Some(b) = s.endpoints.get_mut(&id) {
                b.context = Some(packet.nonce.clone());
            }
        });
        let caps = super::capabilities().ipc;
        diagnostics::record(
            "ipc.connected",
            json!({"browser":id,"control":caps.control_message,"binary":caps.array_buffer_message,"blob":caps.blob_stream,"shared":caps.shared_buffer_to_js}),
        );
        send(
            frame,
            ProcessId::RENDERER,
            &packet.nonce,
            0,
            &binding.nonce,
            &[],
        );
        return 1;
    }
    if binding.context.is_none() || binding.nonce != packet.nonce {
        return 1;
    }
    if packet.id == 0 && packet.header == "bye" {
        revoke(id);
        return 1;
    }
    if packet.id == 0 {
        if packet.data.is_empty()
            && let Some(reply) = shared::acknowledge(id, &packet.header)
        {
            deliver(vec![reply]);
        }
        return 1;
    }
    let mut report_storage = false;
    let messages = match serde_json::from_str::<Command>(&packet.header) {
        Ok(command) => {
            report_storage = diagnostics::enabled()
                && matches!(
                    &command,
                    Command::Commit { .. } | Command::Release { .. } | Command::Close { .. }
                );
            HOST.with_borrow_mut(|s| s.broker.receive(id, packet.id, command, packet.data, now()))
        }
        Err(_) => vec![Delivery::error(id, packet.id, Error::Invalid)],
    };
    if report_storage {
        let bytes = HOST.with_borrow(|s| s.broker.storage());
        diagnostics::record("ipc.storage", json!({"bytes":bytes}));
    }
    deliver(messages);
    1
}
