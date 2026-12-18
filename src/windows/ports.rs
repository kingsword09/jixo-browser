//! DWebView message channels belong to one main document of one browser.
//! The retained renderer object never appears as a property on window.
#![allow(dead_code)] // Used by the host's DWebView message-port acceptance flow.
use super::javascript::Scripts;
use cef::*;
use fde2e_browser::message::{Command, Reply, Scope};
use std::rc::Rc;

#[derive(Clone)]
pub(super) struct Ports(Rc<Document>);

struct Document {
    scope: Scope,
    browser: Browser,
    scripts: Scripts,
    generation: u64,
    object: String,
}

impl Drop for Document {
    fn drop(&mut self) {
        if self.scripts.document() == Some(self.generation)
            && self.browser.is_valid() != 0
            && let Some(host) = self.browser.host()
            && let Some(mut params) = dictionary_value_create()
        {
            params.set_string(
                Some(&CefString::from("objectId")),
                Some(&CefString::from(self.object.as_str())),
            );
            // Dispose only locally retained ports. Transferred ports have left
            // the map and their lifetime belongs to the receiving document.
            if let Some(mut dispose) = params.copy(0) {
                dispose.set_string(
                    Some(&CefString::from("functionDeclaration")),
                    Some(&CefString::from("function() { this.dispose(); }")),
                );
                host.execute_dev_tools_method(
                    0,
                    Some(&CefString::from("Runtime.callFunctionOn")),
                    Some(&mut dispose),
                );
            }
            host.execute_dev_tools_method(
                0,
                Some(&CefString::from("Runtime.releaseObject")),
                Some(&mut params),
            );
        }
    }
}

impl Ports {
    pub(super) fn connect(
        browser: &Browser,
        scripts: &Scripts,
        done: impl FnOnce(Result<Self, String>) + 'static,
    ) {
        let Some(generation) = scripts.document() else {
            return done(Err("View closed".into()));
        };
        let view = browser.clone();
        let engine = scripts.clone();
        scripts.retain_object(browser, include_str!("message_ports.js"), move |outcome| {
            if engine.document() != Some(generation) {
                return done(Err("Document replaced".into()));
            }
            done(outcome.map(|object| {
                Self(Rc::new(Document {
                    scope: Scope::default(),
                    browser: view,
                    scripts: engine,
                    generation,
                    object,
                }))
            }));
        });
    }

    pub(super) fn run(&self, command: Command, done: impl FnOnce(Result<Reply, String>) + 'static) {
        let document = Rc::clone(&self.0);
        if document.scripts.document() != Some(document.generation) {
            return done(Err("Document replaced".into()));
        }
        let request = match document.scope.encode(&command) {
            Ok(value) => value,
            Err(e) => return done(Err(e)),
        };
        self.0.scripts.call_object(
            &self.0.browser,
            &self.0.object,
            &format!("this.run({request})"),
            move |outcome| {
                if document.scripts.document() != Some(document.generation) {
                    return done(Err("Document replaced".into()));
                }
                done(outcome.and_then(|raw| document.scope.decode(&command, &raw)));
            },
        );
    }
}
