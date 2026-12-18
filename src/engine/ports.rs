//! Engine-neutral document-scoped DWebView message channel bridge.
//! The retained renderer object never appears as a property on window.
use crate::{
    engine::javascript::{ERR_DOCUMENT_REPLACED, ERR_VIEW_CLOSED, ScriptEngine},
    message::{Command, Reply, Scope},
};
use std::rc::Rc;

pub const MESSAGE_PORTS_SCRIPT: &str = include_str!("message_ports.js");
pub const DISPOSE_PORTS_FUNCTION: &str = "function() { this.dispose(); }";

pub struct PortBridge<E: ScriptEngine>(Rc<Document<E>>);

impl<E: ScriptEngine> Clone for PortBridge<E> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

struct Document<E: ScriptEngine> {
    scope: Scope,
    engine: E,
    generation: u64,
    object: String,
}

impl<E: ScriptEngine> Drop for Document<E> {
    fn drop(&mut self) {
        if self.engine.lifecycle().is_current(self.generation) {
            // Dispose only locally retained ports. Transferred ports have left
            // the map and their lifetime belongs to the receiving document.
            self.engine
                .release_object(&self.object, Some(DISPOSE_PORTS_FUNCTION));
        }
    }
}

impl<E: ScriptEngine> PortBridge<E> {
    pub fn connect(engine: E, done: impl FnOnce(Result<Self, String>) + 'static) {
        let Some(generation) = engine.lifecycle().document() else {
            return done(Err(ERR_VIEW_CLOSED.into()));
        };
        let retained_engine = engine.clone();
        engine.retain_object(MESSAGE_PORTS_SCRIPT, move |outcome| {
            if !retained_engine.lifecycle().is_current(generation) {
                return done(Err(ERR_DOCUMENT_REPLACED.into()));
            }
            done(outcome.map(|object| {
                Self(Rc::new(Document {
                    scope: Scope::default(),
                    engine: retained_engine,
                    generation,
                    object,
                }))
            }));
        });
    }

    pub fn run(&self, command: Command, done: impl FnOnce(Result<Reply, String>) + 'static) {
        let document = Rc::clone(&self.0);
        if !document.engine.lifecycle().is_current(document.generation) {
            return done(Err(ERR_DOCUMENT_REPLACED.into()));
        }
        let request = match document.scope.encode(&command) {
            Ok(value) => value,
            Err(error) => return done(Err(error)),
        };
        self.0.engine.call_object(
            &self.0.object,
            &format!("this.run({request})"),
            move |outcome| {
                if !document.engine.lifecycle().is_current(document.generation) {
                    return done(Err(ERR_DOCUMENT_REPLACED.into()));
                }
                done(outcome.and_then(|raw| document.scope.decode(&command, &raw)));
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine::javascript::DocumentLifecycle,
        javascript::Outcome,
        message::{Payload, Port},
    };
    use std::cell::RefCell;

    #[derive(Default)]
    struct MockState {
        retained_sources: Vec<String>,
        calls: Vec<(String, String)>,
        releases: Vec<(String, Option<String>)>,
        next_retain: Option<Outcome>,
        next_call: Option<Outcome>,
        defer_retain: Option<Box<dyn FnOnce(Outcome)>>,
        defer_call: Option<Box<dyn FnOnce(Outcome)>>,
    }

    #[derive(Clone, Default)]
    struct MockEngine {
        lifecycle: DocumentLifecycle,
        state: Rc<RefCell<MockState>>,
    }

    impl ScriptEngine for MockEngine {
        fn lifecycle(&self) -> &DocumentLifecycle {
            &self.lifecycle
        }

        fn install_document_start(&self, _code: &str, done: impl FnOnce(Outcome) + 'static) {
            done(Ok("1".into()));
        }

        fn evaluate(&self, _code: &str, _timeout_ms: i64, done: impl FnOnce(Outcome) + 'static) {
            done(Ok("null".into()));
        }

        fn retain_object(&self, source: &str, done: impl FnOnce(Outcome) + 'static) {
            let immediate = {
                let mut state = self.state.borrow_mut();
                state.retained_sources.push(source.to_owned());
                state.next_retain.take()
            };
            if let Some(outcome) = immediate {
                done(outcome);
            } else {
                self.state.borrow_mut().defer_retain = Some(Box::new(done));
            }
        }

        fn call_object(&self, object_id: &str, code: &str, done: impl FnOnce(Outcome) + 'static) {
            let immediate = {
                let mut state = self.state.borrow_mut();
                state.calls.push((object_id.to_owned(), code.to_owned()));
                state.next_call.take()
            };
            if let Some(outcome) = immediate {
                done(outcome);
            } else {
                self.state.borrow_mut().defer_call = Some(Box::new(done));
            }
        }

        fn release_object(&self, object_id: &str, dispose_function: Option<&str>) {
            self.state
                .borrow_mut()
                .releases
                .push((object_id.to_owned(), dispose_function.map(str::to_owned)));
        }
    }

    #[test]
    fn connect_fails_when_view_is_closed() {
        let engine = MockEngine::default();
        engine.lifecycle.close();
        let result = Rc::new(RefCell::new(None));
        let capture = Rc::clone(&result);
        PortBridge::connect(engine.clone(), move |outcome| {
            *capture.borrow_mut() = Some(outcome.err());
        });
        assert_eq!(
            result.borrow().as_ref().and_then(|o| o.as_deref()),
            Some("View closed")
        );
        assert!(engine.state.borrow().retained_sources.is_empty());
    }

    #[test]
    fn bridge_exchanges_messages_and_disposes_on_drop_only_for_current_document() {
        let engine = MockEngine::default();
        engine.state.borrow_mut().next_retain = Some(Ok("obj-7".into()));
        let bridge = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&bridge);
        PortBridge::connect(engine.clone(), move |outcome| {
            *slot.borrow_mut() = Some(outcome.unwrap());
        });
        let ports = bridge.borrow_mut().take().unwrap();
        assert_eq!(
            engine.state.borrow().retained_sources,
            vec![MESSAGE_PORTS_SCRIPT.to_owned()]
        );

        engine.state.borrow_mut().next_call = Some(Ok("[1,2]".into()));
        let created = Rc::new(RefCell::new(None));
        let capture = Rc::clone(&created);
        ports.run(Command::Create, move |reply| {
            *capture.borrow_mut() = Some(reply.unwrap());
        });
        let Some(Reply::Channel(a, b)) = created.borrow_mut().take() else {
            panic!("expected created channel")
        };

        engine.state.borrow_mut().next_call = Some(Ok("true".into()));
        let posted = Rc::new(RefCell::new(None));
        let capture = Rc::clone(&posted);
        ports.run(
            Command::Post {
                to: Some(a),
                data: Payload::Bytes(vec![0, 42, 255]),
                transfer: vec![b],
            },
            move |reply| {
                *capture.borrow_mut() = Some(reply);
            },
        );
        assert_eq!(posted.borrow_mut().take(), Some(Ok(Reply::Done)));
        assert_eq!(engine.state.borrow().calls.len(), 2);
        assert_eq!(engine.state.borrow().calls[0].0, "obj-7");

        drop(ports);
        assert_eq!(
            engine.state.borrow().releases,
            vec![("obj-7".into(), Some(DISPOSE_PORTS_FUNCTION.into()))]
        );
    }

    #[test]
    fn stale_document_rejects_in_flight_and_skips_release_on_drop() {
        let engine = MockEngine::default();
        engine.state.borrow_mut().next_retain = Some(Ok("obj-1".into()));
        let bridge = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&bridge);
        PortBridge::connect(engine.clone(), move |outcome| {
            *slot.borrow_mut() = Some(outcome.unwrap());
        });
        let ports = bridge.borrow_mut().take().unwrap();

        // Start a deferred call, then advance document generation before reply arrives.
        let reply_slot = Rc::new(RefCell::new(None));
        let capture = Rc::clone(&reply_slot);
        ports.run(Command::Create, move |reply| {
            *capture.borrow_mut() = Some(reply);
        });
        engine.lifecycle.new_document();
        let deferred = engine.state.borrow_mut().defer_call.take().unwrap();
        deferred(Ok("[1,2]".into()));
        assert_eq!(
            reply_slot.borrow_mut().take(),
            Some(Err("Document replaced".into()))
        );

        // Subsequent calls fail immediately without reaching the engine.
        let after_slot = Rc::new(RefCell::new(None));
        let capture = Rc::clone(&after_slot);
        ports.run(Command::Create, move |reply| {
            *capture.borrow_mut() = Some(reply);
        });
        assert_eq!(
            after_slot.borrow_mut().take(),
            Some(Err("Document replaced".into()))
        );
        assert_eq!(engine.state.borrow().calls.len(), 1);

        // Dropping a stale bridge must not release objects in the new document.
        drop(ports);
        assert!(engine.state.borrow().releases.is_empty());
    }

    #[test]
    fn connect_rejects_when_document_changes_while_retaining() {
        let engine = MockEngine::default();
        let outcome_slot = Rc::new(RefCell::new(None));
        let capture = Rc::clone(&outcome_slot);
        PortBridge::connect(engine.clone(), move |outcome| {
            *capture.borrow_mut() = Some(outcome.err());
        });
        engine.lifecycle.new_document();
        let deferred = engine.state.borrow_mut().defer_retain.take().unwrap();
        deferred(Ok("obj-late".into()));
        assert_eq!(
            outcome_slot.borrow().as_ref().and_then(|o| o.as_deref()),
            Some("Document replaced")
        );
        // Never constructed Document, so release_object is not called.
        assert!(engine.state.borrow().releases.is_empty());
    }

    #[test]
    fn cross_scope_port_is_rejected_before_reaching_engine() {
        let engine = MockEngine::default();
        engine.state.borrow_mut().next_retain = Some(Ok("obj-a".into()));
        let first = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&first);
        PortBridge::connect(engine.clone(), move |outcome| {
            *slot.borrow_mut() = Some(outcome.unwrap());
        });
        let first = first.borrow_mut().take().unwrap();

        engine.state.borrow_mut().next_retain = Some(Ok("obj-b".into()));
        let second = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&second);
        PortBridge::connect(engine.clone(), move |outcome| {
            *slot.borrow_mut() = Some(outcome.unwrap());
        });
        let second = second.borrow_mut().take().unwrap();

        engine.state.borrow_mut().next_call = Some(Ok("[1,2]".into()));
        let foreign_port: Rc<RefCell<Option<Port>>> = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&foreign_port);
        first.run(Command::Create, move |reply| {
            if let Ok(Reply::Channel(port, _)) = reply {
                *slot.borrow_mut() = Some(port);
            }
        });
        let foreign = foreign_port.borrow_mut().take().unwrap();

        let err = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&err);
        second.run(Command::Close(foreign), move |reply| {
            *slot.borrow_mut() = Some(reply);
        });
        assert_eq!(
            err.borrow_mut().take(),
            Some(Err("Port belongs to another document".into()))
        );
        assert_eq!(engine.state.borrow().calls.len(), 1);
    }
}
