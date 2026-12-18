//! CEF MessagePort adapter backed by the engine-neutral `PortBridge`.
use super::javascript::{CefScriptView, CefScripts};
use crate::{
    engine::ports::PortBridge,
    message::{Command, Reply},
};
use cef::Browser;

#[derive(Clone)]
pub struct CefPorts(PortBridge<CefScriptView>);

impl CefPorts {
    pub fn connect(
        browser: &Browser,
        scripts: &CefScripts,
        done: impl FnOnce(Result<Self, String>) + 'static,
    ) {
        PortBridge::connect(scripts.bind(browser), move |result| done(result.map(Self)));
    }

    pub fn run(&self, command: Command, done: impl FnOnce(Result<Reply, String>) + 'static) {
        self.0.run(command, done);
    }
}
