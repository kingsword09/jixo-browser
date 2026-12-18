//! Thin Windows host binding over the shared CEF MessagePort adapter.
#[allow(unused_imports)] // Used by the host's DWebView message-port acceptance flow.
pub(super) use crate::engine::cef::ports::CefPorts as Ports;
