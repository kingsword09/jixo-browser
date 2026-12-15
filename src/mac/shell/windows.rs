//! Native window ownership stays on the CEF UI thread. Never hold a RefCell
//! borrow while AppKit or CEF may synchronously dispatch another callback.
use super::{Action, Controls, Session, Shell, current};
use cef::*;
use fde2e_browser::{LaunchOptions, modules};
use objc2::{Message, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSView, NSWindow, NSWindowStyleMask};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

pub(super) struct Surface {
    pub key: String,
    pub window: Window,
    pub content: Panel,
    pub controls: Controls,
    pub selected: Cell<Option<i32>>,
    pub mounted: RefCell<Weak<Session>>,
    pub closing: Cell<Option<i32>>,
    pub previous: Cell<Option<i32>>,
    minimizing: Cell<bool>,
    hidden: Cell<bool>,
}

impl Surface {
    pub fn new(key: &str, window: &Window) -> Option<Rc<Self>> {
        let layout = window.set_to_box_layout(Some(&BoxLayoutSettings {
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))?;
        let content = panel_create(None)?;
        content.set_to_fill_layout()?;
        window.add_child_view(Some(&mut View::from(&content)));
        layout.set_flex_for_view(Some(&mut View::from(&content)), 1);
        let controls = Controls::install(window)?;
        if key != modules::BROWSER {
            controls.hide();
        }
        let surface = Rc::new(Self {
            key: key.into(),
            window: window.clone(),
            content,
            controls,
            selected: Cell::default(),
            mounted: RefCell::default(),
            closing: Cell::default(),
            previous: Cell::default(),
            minimizing: Cell::default(),
            hidden: Cell::default(),
        });
        if let Some(window) = surface.native()
            && let Some(button) =
                window.standardWindowButton(objc2_app_kit::NSWindowButton::MiniaturizeButton)
        {
            let app = crate::mac::DesktopApplication::shared_application();
            // DesktopApplication owns this selector for its entire lifetime.
            unsafe {
                button.setTarget(Some(&app));
                button.setAction(Some(objc2::sel!(fde2eMinimize:)));
            }
        }
        Some(surface)
    }

    pub fn native(&self) -> Option<Retained<NSWindow>> {
        objc2::MainThreadMarker::new()?;
        if self.window.is_closed() != 0 {
            return None;
        }
        // The macOS CEF window handle is a borrowed AppKit object. Resolve
        // the owning NSWindow on the UI thread before dispatching any events.
        let object = unsafe { self.window.window_handle().cast::<AnyObject>().as_ref() }?;
        if let Some(view) = object.downcast_ref::<NSView>() {
            return view.window();
        }
        object
            .downcast_ref::<NSWindow>()
            .map(|window| window.retain())
    }

    pub fn minimized(&self) -> bool {
        self.native().map_or_else(
            || self.window.is_minimized() != 0,
            |w| w.isMiniaturized() || (self.hidden.get() && !w.isVisible()),
        )
    }

    pub fn fullscreen(&self) -> bool {
        self.native().map_or_else(
            || self.window.is_fullscreen() != 0,
            |w| w.styleMask().contains(NSWindowStyleMask::FullScreen),
        )
    }

    pub fn minimize(&self) {
        if self.fullscreen() || self.minimized() || self.minimizing.replace(true) {
            return;
        }
        if let Some(window) = self.native() {
            window.miniaturize(None);
        } else {
            self.window.minimize();
        }
        if let Some(id) = self.selected.get() {
            post_delayed_task(
                ThreadId::UI,
                Some(&mut super::Command::new(Action::FinishMinimize(id))),
                800,
            );
        }
    }

    pub fn finish_minimize(&self) {
        // With Stage Manager, AppKit can move the window into a group while
        // leaving it visible and reporting isMiniaturized == false. Ensure
        // this specific window is put away until explicitly reactivated.
        if self.minimizing.replace(false)
            && let Some(window) = self.native()
            && current().is_some_and(|shell| {
                shell.windows.borrow().values().any(|s| {
                    s.key != self.key
                        && s.native()
                            .is_some_and(|w| w.isVisible() && !w.isMiniaturized())
                })
            })
            && !window.isMiniaturized()
            && window.isVisible()
            && !self.fullscreen()
        {
            self.hidden.set(true);
            window.orderOut(None);
        }
    }

    pub fn toggle_fullscreen(&self) {
        if let Some(window) = self.native() {
            window.toggleFullScreen(None);
        } else {
            self.window.set_fullscreen(i32::from(!self.fullscreen()));
        }
    }

    pub fn front(&self) {
        if self.window.is_closed() != 0 {
            return;
        }
        self.minimizing.set(false);
        if self.hidden.replace(false)
            && let Some(window) = self.native()
        {
            window.makeKeyAndOrderFront(None);
        }
        if self.minimized() {
            if let Some(window) = self.native() {
                window.deminiaturize(None);
            } else {
                self.window.restore();
            }
        }
        if self.window.is_visible() == 0 {
            self.window.show();
        }
        self.window.bring_to_top();
        self.window.activate();
    }

    pub fn finish_edit(&self) {
        if self.key == modules::BROWSER {
            self.controls.set_editing(false);
        } else {
            self.controls.hide();
        }
    }
}

impl Shell {
    pub(super) fn surface_for(&self, key: &str) -> Option<Rc<Surface>> {
        self.windows.borrow().get(key).cloned()
    }

    pub(super) fn surface(&self) -> Rc<Surface> {
        self.active()
            .map(|t| t.surface)
            .expect("a selected window for an active command")
    }

    pub(super) fn ensure_surface(&self, key: &str) -> Option<Rc<Surface>> {
        if let Some(existing) = self.surface_for(key) {
            return Some(existing);
        }
        let window = window_create_top_level(Some(&mut DesktopWindow::new(key.to_owned(), None)))?;
        let surface = Surface::new(key, &window)?;
        surface.previous.set(self.tabs.borrow().active());
        let cascade = (self.windows.borrow().len() % 6) as i32;
        if let Some(tab) = self.active() {
            let b = tab.surface.window.bounds();
            let shift = if cascade == 0 { 24 } else { 32 };
            let size = window.size();
            let area = window.display().map(|d| d.work_area());
            let mut pos = Point {
                x: b.x + shift,
                y: b.y + shift,
            };
            if let Some(area) = area {
                pos.x = pos.x.min(area.x + area.width - size.width).max(area.x);
                pos.y = pos.y.min(area.y + area.height - size.height).max(area.y);
            }
            window.set_position(Some(&pos));
        }
        self.windows
            .borrow_mut()
            .insert(key.into(), Rc::clone(&surface));
        Some(surface)
    }

    pub(super) fn focus_surface(&self, key: &str) -> bool {
        let Some(surface) = self.surface_for(key) else {
            return false;
        };
        let Some(id) = surface.selected.get() else {
            return false;
        };
        if !self.tabs.borrow_mut().select(id) {
            return false;
        }
        self.activate();
        true
    }

    pub(super) fn close_all(&self) {
        let windows: Vec<_> = self
            .windows
            .borrow()
            .values()
            .map(|s| s.window.clone())
            .collect();
        for window in windows {
            if window.is_closed() == 0 {
                window.close();
            }
        }
    }

    fn window_gone(&self, key: &str) {
        let surface = self.windows.borrow_mut().remove(key);
        let Some(surface) = surface else {
            return;
        };
        let ids: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &surface))
            .map(|(id, _)| *id)
            .collect();
        let active = self
            .tabs
            .borrow()
            .active()
            .is_some_and(|id| ids.contains(&id));
        for id in ids {
            let removed = self.tabs.borrow_mut().remove(id);
            if let Some(tab) = removed {
                tab.scripts.close();
            }
        }
        if active {
            let target = surface
                .previous
                .get()
                .filter(|id| self.tabs.borrow().get(*id).is_some())
                .or_else(|| self.active().and_then(|t| t.surface.selected.get()));
            if let Some(id) = target {
                self.tabs.borrow_mut().select(id);
            }
        }
        Action::Redraw.later();
        Action::SyncTasks.later();
    }

    fn can_close_in(&self, key: &str) -> i32 {
        let Some(surface) = self.surface_for(key) else {
            return 1;
        };
        let views: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &surface))
            .map(|(_, t)| t.view.clone())
            .collect();
        for view in views {
            if let Some(browser) = view.browser()
                && let Some(host) = browser.host()
                && host.is_ready_to_be_closed() == 0
            {
                surface.closing.set(Some(browser.identifier()));
                if host.try_close_browser() == 0 {
                    return 0;
                }
            }
        }
        1
    }
}

wrap_window_delegate! {
    pub(super) struct DesktopWindow { key:String, options:Option<Rc<LaunchOptions>> }
    impl ViewDelegate {
        fn preferred_size(&self,_view:Option<&mut View>)->Size {
            match self.key.as_str(){
                modules::DESK=>Size{width:1152,height:760},
                modules::BROWSER=>Size{width:1100,height:740},
                modules::JMM=>Size{width:790,height:610},
                _=>Size{width:860,height:620},
            }
        }
        fn minimum_size(&self,_view:Option<&mut View>)->Size { Size{width:430,height:300} }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_created(&self,window:Option<&mut Window>){
            if let Some(options)=&self.options
                && window.and_then(|w|Shell::setup(w,Rc::clone(options))).is_none(){
                super::FAILED.set(true);
                quit_message_loop();
            }
        }
        fn on_window_activation_changed(&self,_window:Option<&mut Window>,active:i32) {
            if active!=0 && let Some(shell)=current() && let Some(surface)=shell.surface_for(&self.key)
                && let Some(id)=surface.selected.get() && shell.tabs.borrow_mut().select(id) {
                surface.minimizing.set(false);
                Action::Redraw.later();
            }
        }
        fn on_window_bounds_changed(&self,_window:Option<&mut Window>,_bounds:Option<&Rect>){Action::Redraw.later();}
        fn with_standard_window_buttons(&self,_window:Option<&mut Window>)->i32 {1}
        fn can_resize(&self,_window:Option<&mut Window>)->i32 {1}
        fn can_maximize(&self,_window:Option<&mut Window>)->i32 {1}
        fn can_minimize(&self,_window:Option<&mut Window>)->i32 {1}
        fn can_close(&self,_window:Option<&mut Window>)->i32 {
            current().map_or(1,|shell|shell.can_close_in(&self.key))
        }
        fn on_window_destroyed(&self,_window:Option<&mut Window>) {
            if let Some(shell)=current(){shell.window_gone(&self.key);}
        }
        fn window_runtime_style(&self)->RuntimeStyle {RuntimeStyle::ALLOY}
    }
}
