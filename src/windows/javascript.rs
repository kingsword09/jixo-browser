//! Per-view, UI-thread DWebView JavaScript operations. CEF owns the protocol
//! connection. No debugging socket or page-callable native function is needed.
#![allow(dead_code)] // Used by DWebView JavaScript and message-port acceptance flows.
use cef::*;
use fde2e_browser::javascript::{self, Operation, Outcome};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
};

type Callback = Box<dyn FnOnce(Outcome)>;
type Delivery = Rc<RefCell<Option<(Callback, Outcome)>>>;

struct Request {
    operation: Operation,
    done: Callback,
}

impl Request {
    fn finish(self, result: Outcome) {
        // No application callback while CEF is dispatching a protocol reply.
        let delivery = Rc::new(RefCell::new(Some((self.done, result))));
        if post_task(ThreadId::UI, Some(&mut Deliver::new(Rc::clone(&delivery)))) == 0 {
            deliver(&delivery);
        }
    }
}

fn deliver(delivery: &Delivery) {
    let pending = delivery.borrow_mut().take();
    if let Some((done, outcome)) = pending {
        done(outcome);
    }
}

wrap_task! {
    struct Deliver { delivery: Delivery }
    impl Task {
        fn execute(&self) { deliver(&self.delivery); }
    }
}

#[derive(Default)]
struct State {
    registration: RefCell<Option<Registration>>,
    requests: RefCell<HashMap<i32, Request>>,
    closed: Cell<bool>,
    document: Cell<u64>,
}

impl State {
    fn cancel(&self, reason: &str) {
        let waiting = self.requests.take();
        for (_, request) in waiting {
            request.finish(Err(reason.into()));
        }
    }

    fn take(&self, id: i32) -> Option<Request> {
        self.requests.borrow_mut().remove(&id)
    }
}

wrap_dev_tools_message_observer! {
    struct Observer { state: Weak<State> }
    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(&self, _browser:Option<&mut Browser>, id:i32, success:i32, result:Option<&[u8]>) {
            if let Some(state) = self.state.upgrade()
                && let Some(request) = state.take(id) {
                let outcome = request.operation.decode(success!=0, result.unwrap_or_default());
                request.finish(outcome);
            }
        }
        fn on_dev_tools_agent_detached(&self, _browser: Option<&mut Browser>) {
            if let Some(state) = self.state.upgrade() { state.cancel("JavaScript agent detached"); }
        }
    }
}

wrap_task! {
    struct Expire { state: Weak<State>, id: i32 }
    impl Task {
        fn execute(&self) {
            if let Some(state) = self.state.upgrade()
                && let Some(request) = state.take(self.id) {
                request.finish(Err("JavaScript evaluation timed out".into()));
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct Scripts(Rc<State>);

impl Scripts {
    pub(super) fn close(&self) {
        self.0.closed.set(true);
        self.0.cancel("View closed");
        self.0.registration.take();
    }

    pub(super) fn install(
        &self,
        browser: &Browser,
        code: &str,
        done: impl FnOnce(Outcome) + 'static,
    ) {
        let scripts = self.clone();
        let view = browser.clone();
        let source = javascript::initialize(code);
        self.send(
            browser,
            Operation::EnablePage,
            None,
            "",
            10_000,
            Box::new(move |result| {
                if let Err(error) = result {
                    return done(Err(error));
                }
                scripts.send(
                    &view,
                    Operation::Install,
                    None,
                    &source,
                    10_000,
                    Box::new(done),
                );
            }),
        );
    }

    pub(super) fn evaluate(
        &self,
        browser: &Browser,
        code: &str,
        timeout_ms: i64,
        done: impl FnOnce(Outcome) + 'static,
    ) {
        self.send(
            browser,
            Operation::Evaluate,
            None,
            &javascript::expression(code),
            timeout_ms,
            Box::new(done),
        );
    }

    pub(in crate::windows) fn new_document(&self) {
        self.0.document.set(self.0.document.get().wrapping_add(1));
    }

    pub(super) fn document(&self) -> Option<u64> {
        (!self.0.closed.get()).then(|| self.0.document.get())
    }

    pub(super) fn retain_object(
        &self,
        browser: &Browser,
        source: &str,
        done: impl FnOnce(Outcome) + 'static,
    ) {
        self.send(
            browser,
            Operation::RetainObject,
            None,
            source,
            10_000,
            Box::new(done),
        );
    }

    pub(super) fn call_object(
        &self,
        browser: &Browser,
        object: &str,
        code: &str,
        done: impl FnOnce(Outcome) + 'static,
    ) {
        let function = format!("function() {{ return {}; }}", javascript::expression(code));
        self.send(
            browser,
            Operation::Evaluate,
            Some(object),
            &function,
            10_000,
            Box::new(done),
        );
    }

    fn send(
        &self,
        browser: &Browser,
        operation: Operation,
        object: Option<&str>,
        source: &str,
        timeout: i64,
        done: Callback,
    ) {
        let request = Request { operation, done };
        if self.0.closed.get() {
            return request.finish(Err("View closed".into()));
        }
        let Some(host) = browser.host() else {
            return request.finish(Err("Missing browser host".into()));
        };
        if self.0.registration.borrow().is_none() {
            let mut observer = Observer::new(Rc::downgrade(&self.0));
            let Some(registration) = host.add_dev_tools_message_observer(Some(&mut observer))
            else {
                return request.finish(Err("Could not observe JavaScript results".into()));
            };
            self.0.registration.replace(Some(registration));
        }
        let Some(mut params) = dictionary_value_create() else {
            return request.finish(Err("Could not create script parameters".into()));
        };
        let (method, key) = match operation {
            Operation::EnablePage => ("Page.enable", ""),
            Operation::RetainObject => ("Runtime.evaluate", "expression"),
            Operation::Install => ("Page.addScriptToEvaluateOnNewDocument", "source"),
            Operation::Evaluate => {
                params.set_bool(Some(&CefString::from("returnByValue")), 1);
                params.set_bool(Some(&CefString::from("awaitPromise")), 1);
                if let Some(object) = object {
                    params.set_string(
                        Some(&CefString::from("objectId")),
                        Some(&CefString::from(object)),
                    );
                    ("Runtime.callFunctionOn", "functionDeclaration")
                } else {
                    ("Runtime.evaluate", "expression")
                }
            }
        };
        if !key.is_empty() {
            params.set_string(Some(&CefString::from(key)), Some(&CefString::from(source)));
        }
        let id =
            host.execute_dev_tools_method(0, Some(&CefString::from(method)), Some(&mut params));
        if id == 0 {
            return request.finish(Err("JavaScript request was not submitted".into()));
        }
        self.0.requests.borrow_mut().insert(id, request);
        if post_delayed_task(
            ThreadId::UI,
            Some(&mut Expire::new(Rc::downgrade(&self.0), id)),
            timeout,
        ) == 0
            && let Some(request) = self.0.take(id)
        {
            request.finish(Err("Could not start JavaScript deadline".into()));
        }
    }
}
