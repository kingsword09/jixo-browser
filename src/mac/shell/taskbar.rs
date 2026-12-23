//! macOS taskbar host window for the shared NSH taskbar root.

use super::{Action, Shell, Surface, current};
use crate::mac::DesktopApplication;
use fde2e_browser::{
    modules::{BROWSER, DESK, JMM},
    taskbar::{Frame, GRIP, WIDTH, stack_height},
    ui::{
        model::{
            CMD_TASKBAR_ACTION, CMD_TASKBAR_LAYOUT, EVENT_TASKBAR_STATE, RectSnapshot,
            TaskbarCommand, TaskbarItem, TaskbarLayout, TaskbarSnapshot,
        },
        taskbar::taskbar_root,
    },
};
use nsh_platform_macos::{AppOptions, AppView};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSColor, NSEvent, NSEventType, NSFloatingWindowLevel, NSPanel,
    NSScreen, NSWindowCollectionBehavior, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

#[derive(Default)]
pub(super) struct State {
    pub panel: RefCell<Option<Rc<Bar>>>,
    hidden: RefCell<Vec<Weak<Surface>>>,
    quitting: Cell<bool>,
}

pub(super) struct Bar {
    pub window: Retained<NSPanel>,
    app_view: Rc<AppView>,
    items: RefCell<Vec<TaskbarItem>>,
    last_sent: RefCell<Option<TaskbarSnapshot>>,
    /// The controls the shared root last reported, in its own points.
    reported: RefCell<Option<TaskbarLayout>>,
    drag: Cell<Option<NSPoint>>,
    folded: Cell<bool>,
    laid_out: Cell<bool>,
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

impl Bar {
    fn new(mtm: MainThreadMarker, initial: TaskbarSnapshot) -> Option<Rc<Self>> {
        let window = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect(0., 0., WIDTH, stack_height(1)),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::FullSizeContentView
                | NSWindowStyleMask::NonactivatingPanel,
            objc2_app_kit::NSBackingStoreType::Buffered,
            false,
        );
        unsafe {
            window.setReleasedWhenClosed(false);
        }
        window.setFloatingPanel(true);
        window.setLevel(NSFloatingWindowLevel);
        window.setHidesOnDeactivate(true);
        window.setBecomesKeyOnlyIfNeeded(true);
        window.setExcludedFromWindowsMenu(true);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenNone,
        );
        window.setTitle(&NSString::from_str("Dweb 任务栏"));
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setTitlebarAppearsTransparent(true);
        window.setMovable(false);
        window.setHasShadow(true);
        // The shared root draws a behind-window material: it only shows what
        // is behind the panel through a window that is not opaque.
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));

        let app_view = AppView::new(
            mtm,
            AppOptions {
                app_id: "ai.jixo.browser.taskbar".to_owned(),
                title: "Dweb 任务栏".to_owned(),
                size: (WIDTH as i32, stack_height(1) as i32),
                ..AppOptions::default()
            },
        );
        let channel = app_view.host();
        channel.handle(CMD_TASKBAR_ACTION, |call| {
            if let Ok(command) = serde_json::from_value::<TaskbarCommand>(call.data().clone()) {
                Action::Taskbar(command).later();
            }
            call.resolve(serde_json::json!(true));
        });
        channel.handle(CMD_TASKBAR_LAYOUT, |call| {
            if let Ok(layout) = serde_json::from_value::<TaskbarLayout>(call.data().clone()) {
                Action::TaskbarLayout(layout).later();
            }
            call.resolve(serde_json::json!(true));
        });
        app_view.load(taskbar_root(initial.clone(), true));
        let view = app_view.view();
        window.setContentView(Some(&view));

        Some(Rc::new(Self {
            window,
            app_view,
            items: RefCell::new(initial.items.clone()),
            last_sent: RefCell::new(Some(initial)),
            reported: RefCell::new(None),
            drag: Cell::default(),
            folded: Cell::default(),
            laid_out: Cell::default(),
        }))
    }

    fn layout(&self, animate: bool) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let previous = self.laid_out.get().then(|| self.window.frame());
        let Some(screen) = previous
            .and_then(|_| self.window.screen())
            .or_else(|| NSScreen::mainScreen(mtm))
        else {
            return;
        };
        let rows = if self.folded.get() {
            0
        } else {
            self.items.borrow().len()
        };
        let work = screen.visibleFrame();
        let work_frame = Frame {
            x: work.origin.x,
            y: work.origin.y,
            width: work.size.width,
            height: work.size.height,
        };
        let previous_frame = previous.map(|old| Frame {
            x: old.origin.x,
            y: old.origin.y,
            width: old.size.width,
            height: old.size.height,
        });
        let target = work_frame.dock(previous_frame, rows);
        let destination = rect(target.x, target.y, target.width, target.height);
        if animate && self.window.isVisible() {
            self.window.animator().setFrame_display(destination, true);
        } else {
            self.window.setFrame_display(destination, true);
        }
        self.laid_out.set(true);
    }

    fn update(&self, snapshot: TaskbarSnapshot) {
        if self.last_sent.borrow().as_ref() != Some(&snapshot) {
            self.last_sent.replace(Some(snapshot.clone()));
            let _ = self
                .app_view
                .host()
                .send(EVENT_TASKBAR_STATE, serde_json::json!(snapshot));
        }
        self.items.replace(snapshot.items);
        self.layout(true);
        if !self.window.isVisible() {
            self.window.orderFront(None);
        }
    }

    pub(super) fn has_key(&self, key: &str) -> bool {
        self.items.borrow().iter().any(|item| item.key == key)
    }

    fn apply_layout(&self, layout: TaskbarLayout) {
        self.reported.replace(Some(layout));
    }

    /// The centre of a control the root reported, in the panel's coordinates.
    fn centre(&self, rect: RectSnapshot) -> NSPoint {
        let height = self.window.frame().size.height;
        NSPoint::new(
            f64::from(rect.x) + f64::from(rect.width) / 2.,
            height - f64::from(rect.y) - f64::from(rect.height) / 2.,
        )
    }

    /// Where a press selects `key`, once the root has reported its row.
    pub(super) fn row_point(&self, key: &str) -> Option<NSPoint> {
        let reported = self.reported.borrow();
        reported
            .as_ref()?
            .rows
            .iter()
            .find(|row| row.key == key)
            .map(|row| self.centre(row.rect))
    }

    /// Where a press shows the desktop or restores the workspace.
    pub(super) fn desk_point(&self) -> Option<NSPoint> {
        let reported = self.reported.borrow();
        reported.as_ref().map(|layout| self.centre(layout.desk))
    }

    fn pointer(&self, event: &NSEvent) -> bool {
        if event.windowNumber() != self.window.windowNumber() && self.drag.get().is_none() {
            return false;
        }
        match event.r#type() {
            NSEventType::LeftMouseDown
                if event.locationInWindow().y >= self.window.frame().size.height - GRIP =>
            {
                let point = self.window.convertPointToScreen(event.locationInWindow());
                let origin = self.window.frame().origin;
                if event.clickCount() == 2 {
                    self.folded.set(!self.folded.get());
                    self.layout(true);
                } else {
                    self.drag
                        .set(Some(NSPoint::new(point.x - origin.x, point.y - origin.y)));
                }
            }
            NSEventType::LeftMouseDragged => {
                let Some(offset) = self.drag.get() else {
                    return false;
                };
                let point = self.window.convertPointToScreen(event.locationInWindow());
                self.window
                    .setFrameOrigin(NSPoint::new(point.x - offset.x, point.y - offset.y));
            }
            NSEventType::LeftMouseUp if self.drag.take().is_some() => self.layout(true),
            _ => return false,
        }
        true
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        self.app_view.stop();
        self.window.orderOut(None);
        self.window.close();
    }
}

pub(super) fn pointer(event: &NSEvent) -> bool {
    if !matches!(
        event.r#type(),
        NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged | NSEventType::LeftMouseUp
    ) {
        return false;
    }
    current()
        .and_then(|shell| shell.taskbar.panel.borrow().clone())
        .is_some_and(|bar| bar.pointer(event))
}

impl Shell {
    pub(super) fn sync_bar(&self) {
        let windows: Vec<_> = self.windows.borrow().values().cloned().collect();
        if self.taskbar.quitting.get()
            || !windows.iter().any(|surface| surface.key == DESK)
            || windows.len() < 2
        {
            self.taskbar.panel.take();
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let active = self.active().map(|tab| tab.surface.key.clone());
        // Applications keep the order of their windows, oldest first.
        let mut items: Vec<(isize, TaskbarItem)> = windows
            .iter()
            .filter(|surface| surface.key != DESK)
            .filter_map(|surface| {
                let number = surface.native()?.windowNumber();
                let label = match surface.key.as_str() {
                    BROWSER => "浏览器".to_owned(),
                    JMM => "安装管理".to_owned(),
                    key => self.apps.borrow().get(key)?.app().short_name.clone(),
                };
                Some((
                    number,
                    TaskbarItem {
                        key: surface.key.clone(),
                        label,
                        active: active.as_deref() == Some(surface.key.as_str()),
                        minimized: surface.minimized(),
                    },
                ))
            })
            .collect();
        items.sort_by_key(|(number, _)| *number);
        let items = items.into_iter().map(|(_, item)| item).collect();
        let snapshot = TaskbarSnapshot {
            visible: true,
            desk_active: active.as_deref() == Some(DESK),
            workspace_hidden: !self.taskbar.hidden.borrow().is_empty(),
            items,
        };
        let panel = self
            .taskbar
            .panel
            .borrow()
            .clone()
            .or_else(|| Bar::new(mtm, snapshot.clone()));
        let Some(panel) = panel else {
            return;
        };
        if self.taskbar.panel.borrow().is_none() {
            self.taskbar.panel.replace(Some(Rc::clone(&panel)));
        }
        if windows.iter().any(|surface| {
            surface.transitioning()
                || (surface.fullscreen()
                    && surface
                        .native()
                        .is_some_and(|window| window.isOnActiveSpace()))
        }) {
            panel.window.orderOut(None);
            return;
        }
        panel.update(snapshot);
    }

    pub(super) fn apply_taskbar_layout(&self, layout: TaskbarLayout) {
        if let Some(bar) = self.taskbar.panel.borrow().as_ref() {
            bar.apply_layout(layout);
        }
    }

    pub(super) fn toggle_workspace(&self) {
        if self.restore_workspace() {
            return;
        }
        let Some(desk) = self.surface_for(DESK) else {
            return;
        };
        let windows: Vec<_> = self.windows.borrow().values().cloned().collect();
        let mut visible = Vec::new();
        let ordered = DesktopApplication::shared_application().orderedWindows();
        for index in 0..ordered.count() {
            let native = ordered.objectAtIndex(index);
            if let Some(surface) = windows.iter().find(|surface| {
                surface.key != DESK
                    && surface
                        .native()
                        .is_some_and(|window| window.windowNumber() == native.windowNumber())
            }) && native.isVisible()
                && native.isOnActiveSpace()
                && !surface.minimized()
                && !surface.fullscreen()
                && !surface.transitioning()
            {
                visible.push(Rc::clone(surface));
            }
        }
        self.taskbar
            .hidden
            .replace(visible.iter().map(Rc::downgrade).collect());
        self.focus_surface(&desk.key);
        for surface in visible {
            surface.hide_for_desk();
        }
        Action::SyncBar.later();
    }

    pub(super) fn restore_workspace(&self) -> bool {
        let hidden = self.taskbar.hidden.take();
        if hidden.is_empty() {
            return false;
        }
        let mut top = None;
        for weak in hidden.into_iter().rev() {
            if let Some(surface) = weak.upgrade()
                && !surface.is_closed()
                && surface.show_from_desk()
            {
                top = Some(surface);
            }
        }
        if let Some(surface) = top {
            if let Some(native) = surface.native() {
                native.makeKeyAndOrderFront(None);
            }
            self.focus_surface(&surface.key);
        }
        Action::SyncBar.later();
        true
    }

    pub(super) fn workspace_gone(&self, key: &str) {
        if key == DESK && !self.taskbar.quitting.get() {
            self.restore_workspace();
        } else {
            self.taskbar
                .hidden
                .borrow_mut()
                .retain(|weak| weak.upgrade().is_some_and(|surface| surface.key != key));
        }
    }

    pub(super) fn selected_task(&self, surface: &Rc<Surface>) {
        if surface.key != DESK {
            self.taskbar
                .hidden
                .borrow_mut()
                .retain(|weak| weak.upgrade().is_some_and(|item| item.key != surface.key));
        }
    }

    pub(super) fn quitting(&self) {
        self.taskbar.quitting.set(true);
        self.taskbar.panel.take();
    }
}
