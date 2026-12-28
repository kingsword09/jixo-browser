use super::{HEADER, NAME, PIECE, owns, parse, send, token};
use cef::*;
use std::{cell::RefCell, collections::HashMap};

#[cfg(all(target_os = "macos", jixo_renderer))]
#[unsafe(no_mangle)]
pub extern "C" fn jixo_renderer_app() -> *mut sys::cef_app_t {
    renderer_app().into()
}

pub fn renderer_app() -> App {
    RendererApp::new()
}
wrap_app! {
    struct RendererApp;
    impl App {
        fn render_process_handler(&self)->Option<RenderProcessHandler>{Some(Renderer::new())}
    }
}

#[derive(Clone)]
struct Page {
    context: V8Context,
    receive: V8Value,
    key: String,
    nonce: Option<String>,
}
thread_local! {
    static ORIGINS:RefCell<HashMap<i32,String>>=RefCell::default();
    static PAGES:RefCell<HashMap<i32,Page>>=RefCell::default();
}
fn eligible(id: i32, frame: &Frame) -> bool {
    ORIGINS
        .with_borrow(|origins| origins.get(&id).cloned())
        .is_some_and(|origin| owns(frame, &origin))
}
fn install(id: i32, frame: &Frame, context: &V8Context) -> Option<()> {
    if !eligible(id, frame) {
        return None;
    }
    let key = token().ok()?;
    let mut init = None;
    let code = CefString::from(include_str!("../../ipc.js"));
    let mut exception = None;
    if context.eval(Some(&code), None, 1, Some(&mut init), Some(&mut exception)) == 0 {
        return None;
    }
    let sender = v8_value_create_function(
        Some(&CefString::from("post")),
        Some(&mut SendFrame::new(id, key.clone())),
    )?;
    let receive = init?.execute_function(None, Some(&[Some(sender)]))?;
    if receive.is_function() == 0 {
        return None;
    }
    let page = Page {
        context: context.clone(),
        receive,
        key: key.clone(),
        nonce: None,
    };
    super::shared::forget(id);
    PAGES.with_borrow_mut(|pages| pages.insert(id, page));
    send(frame, ProcessId::BROWSER, &key, 0, "hello", &[])
}
fn dispatch(id: i32, frame: &Frame, message: &ProcessMessage) -> Option<()> {
    if !eligible(id, frame) {
        return None;
    }
    let page = PAGES.with_borrow(|p| p.get(&id).cloned())?;
    if page.context.is_valid() == 0 || page.context.is_same(Some(&mut frame.v8_context()?)) == 0 {
        return None;
    }
    if message.is_valid() == 0 {
        return None;
    }
    let name = super::small_string(message.name(), 96)?;
    if name != NAME {
        return super::shared::accept(id, frame, page.nonce.as_deref()?, &name, message);
    }
    let mut packet = parse(message)?;
    let header = if page.nonce.is_none() && packet.nonce == page.key && packet.header.len() == 32 {
        PAGES.with_borrow_mut(|p| {
            if let Some(page) = p.get_mut(&id) {
                page.nonce = Some(packet.header);
            }
        });
        "ready".to_owned()
    } else if page.nonce.as_ref() == Some(&packet.nonce) {
        super::shared::consume(id, &packet.header, &mut packet.data)?;
        packet.header
    } else {
        return None;
    };
    if page.context.enter() == 0 {
        return None;
    }
    let text = v8_value_create_string(Some(&CefString::from(header.as_str())));
    let bytes = if packet.data.is_empty() {
        v8_value_create_null()
    } else {
        v8_value_create_array_buffer_with_copy(packet.data.as_mut_ptr(), packet.data.len())
    };
    page.receive.execute_function(None, Some(&[text, bytes]));
    page.context.exit();
    Some(())
}
wrap_render_process_handler! {
    struct Renderer;
    impl RenderProcessHandler {
        fn on_browser_created(&self,browser:Option<&mut Browser>,extra:Option<&mut DictionaryValue>){
            if let (Some(b),Some(extra))=(browser,extra){
                let origin=CefString::from(&extra.string(Some(&CefString::from(NAME)))).to_string();
                if origin.starts_with("https://www.") && origin.ends_with(".dweb/"){
                    let id=b.identifier();
                    ORIGINS.with_borrow_mut(|o|o.insert(id,origin));
                }
            }
        }
        fn on_browser_destroyed(&self,browser:Option<&mut Browser>){
            if let Some(b)=browser {let id=b.identifier();super::shared::forget(id);PAGES.with_borrow_mut(|p|p.remove(&id));ORIGINS.with_borrow_mut(|o|o.remove(&id));}
        }
        fn on_context_created(&self,browser:Option<&mut Browser>,frame:Option<&mut Frame>,context:Option<&mut V8Context>){
            if let (Some(b),Some(f),Some(c))=(browser,frame,context){install(b.identifier(),f,c);}
        }
        fn on_context_released(&self,browser:Option<&mut Browser>,frame:Option<&mut Frame>,context:Option<&mut V8Context>){
            if let (Some(b),Some(f),Some(c))=(browser,frame,context) {
                let id=b.identifier();
                if let Some(page)=PAGES.with_borrow(|p|p.get(&id).cloned()) && page.context.is_same(Some(c))!=0 {
                    super::shared::forget(id);PAGES.with_borrow_mut(|p|p.remove(&id));
                    if let Some(nonce)=page.nonce {send(f,ProcessId::BROWSER,&nonce,0,"bye",&[]);}
                }
            }
        }
        fn on_process_message_received(&self,browser:Option<&mut Browser>,frame:Option<&mut Frame>,source:ProcessId,message:Option<&mut ProcessMessage>)->i32{
            if let (Some(b),Some(f),Some(m))=(browser,frame,message) && source==ProcessId::BROWSER {return i32::from(dispatch(b.identifier(),f,m).is_some())}
            0
        }
    }
}

fn post(id: i32, key: &str, args: &[Option<V8Value>]) -> Option<()> {
    let page = PAGES.with_borrow(|p| p.get(&id).cloned())?;
    let context = v8_context_get_current_context()?;
    if page.key != key || page.context.is_same(Some(&mut context.clone())) == 0 {
        return None;
    }
    let frame = context.frame()?;
    if !eligible(id, &frame) {
        return None;
    }
    let [Some(sequence), Some(text), Some(bytes)] = args else {
        return None;
    };
    if sequence.is_uint() == 0 || text.is_string() == 0 || bytes.is_array_buffer() == 0 {
        return None;
    }
    let header = super::small_string(text.string_value(), HEADER)?;
    let length = bytes.array_buffer_byte_length();
    if length > PIECE {
        return None;
    }
    let seq = sequence.uint_value();
    let nonce = page.nonce?;
    let data = if length == 0 {
        Vec::new()
    } else {
        let ptr = bytes.array_buffer_data().cast::<u8>();
        if ptr.is_null() {
            return None;
        }
        unsafe { std::slice::from_raw_parts(ptr, length) }.to_vec()
    };
    send(&frame, ProcessId::BROWSER, &nonce, seq, &header, &data)
}
wrap_v8_handler! {
    struct SendFrame {id:i32,key:String}
    impl V8Handler {
        fn execute(&self,_name:Option<&CefString>,_object:Option<&mut V8Value>,args:Option<&[Option<V8Value>]>,retval:Option<&mut Option<V8Value>>,_exception:Option<&mut CefString>)->i32 {
            if let Some(ret)=retval { *ret=v8_value_create_bool(i32::from(args.and_then(|args|post(self.id,&self.key,args)).is_some())); }
            1
        }
    }
}
