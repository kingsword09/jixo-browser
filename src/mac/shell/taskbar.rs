//! One nonactivating AppKit panel per Desk session. This owns no web content.
use super::{Action, Shell, Surface};
use crate::mac::DesktopApplication;
use cef::ImplWindow;
use fde2e_browser::{
    modules::{BROWSER, DESK, JMM},
    taskbar::{FOOT, Frame, GRIP, ROW, WIDTH},
};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSData, NSPoint, NSRect, NSSize, NSString};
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

#[derive(Clone, PartialEq)]
struct Item {
    number: isize,
    key: String,
    label: String,
}

struct Entry {
    item: Item,
    button: Retained<NSButton>,
    tile: Retained<NSBox>,
    marker: Retained<NSBox>,
}

pub(super) struct Bar {
    pub window: Retained<NSPanel>,
    list: Retained<NSScrollView>,
    pub home: Retained<NSButton>,
    grip: Retained<NSBox>,
    separator: Retained<NSBox>,
    buttons: RefCell<Vec<Rc<Entry>>>,
    drag: Cell<Option<NSPoint>>,
    folded: Cell<bool>,
    laid_out: Cell<bool>,
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

fn frame(r: NSRect) -> Frame {
    Frame {
        x: r.origin.x,
        y: r.origin.y,
        width: r.size.width,
        height: r.size.height,
    }
}

fn reduced() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

fn rule(mtm: MainThreadMarker) -> Retained<NSBox> {
    let view = NSBox::initWithFrame(NSBox::alloc(mtm), NSRect::ZERO);
    view.setBoxType(NSBoxType::Custom);
    view.setTitlePosition(NSTitlePosition::NoTitle);
    view.setBorderWidth(0.);
    view.setFillColor(&NSColor::separatorColor());
    view
}

fn button(
    mtm: MainThreadMarker,
    name: &str,
    symbol: Option<&str>,
    number: isize,
) -> Retained<NSButton> {
    let target = DesktopApplication::shared_application();
    let text = NSString::from_str(name);
    let asset: Option<&[u8]> = match symbol {
        Some("globe") => Some(include_bytes!(
            "../../../assets/browser-icons/web.browser.dweb.svg"
        )),
        // The JMM artwork uses a mask that traps in Ventura's CoreSVG
        // during panel resizing. Use its native symbol in this control.
        _ => None,
    };
    let image = asset
        .and_then(|bytes| {
            let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(bytes))?;
            image.setSize(NSSize::new(30., 30.));
            Some(image)
        })
        .or_else(|| {
            symbol.and_then(|s| {
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(s),
                    Some(&text),
                )
            })
        });
    // Target is the process's retained application object. Its action takes
    // only the AppKit control that sent it. Module data never becomes a selector.
    let button = unsafe {
        if let Some(image) = image {
            NSButton::buttonWithImage_target_action(
                &image,
                Some(&target),
                Some(sel!(fde2eTask:)),
                mtm,
            )
        } else {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(&name.chars().take(1).collect::<String>()),
                Some(&target),
                Some(sel!(fde2eTask:)),
                mtm,
            )
        }
    };
    button.setTag(number);
    button.setBordered(false);
    button.setFont(Some(&NSFont::boldSystemFontOfSize(20.)));
    button.setSymbolConfiguration(Some(
        &NSImageSymbolConfiguration::configurationWithPointSize_weight(22., 0.23),
    ));
    button.setToolTip(Some(&text));
    button.setAccessibilityLabel(Some(&text));
    if number != 0 {
        let menu = NSMenu::new(mtm);
        // All actions are native controls and resolve the original window number.
        unsafe {
            let close = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(&format!("关闭{name}")),
                Some(sel!(fde2eCloseTask:)),
                &NSString::from_str(""),
            );
            close.setTag(number);
            close.setTarget(Some(&target));
            menu.addItem(&close);
            button.setMenu(Some(&menu));
        }
    }
    button
}

impl Bar {
    fn new(mtm: MainThreadMarker) -> Option<Rc<Self>> {
        let window = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect(0., 0., WIDTH, GRIP + FOOT + ROW),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::FullSizeContentView
                | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // Rc<Bar> owns the retained NSPanel until the Desk session ends.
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
        let background = NSVisualEffectView::initWithFrame(
            NSVisualEffectView::alloc(mtm),
            window.contentView()?.bounds(),
        );
        background.setMaterial(NSVisualEffectMaterial::Sidebar);
        background.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        background.setState(NSVisualEffectState::Active);
        window.setContentView(Some(&background));
        let list = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), NSRect::ZERO);
        list.setDrawsBackground(false);
        list.setHasVerticalScroller(false);
        list.setAutohidesScrollers(true);
        background.addSubview(&list);
        let home = button(mtm, "显示桌面", Some("rectangle.grid.2x2.fill"), 0);
        home.setFrame(rect(6., 4., WIDTH - 12., FOOT - 8.));
        background.addSubview(&home);
        let separator = rule(mtm);
        separator.setFrame(rect(12., FOOT - 1., WIDTH - 24., 1.));
        background.addSubview(&separator);
        let grip = rule(mtm);
        grip.setCornerRadius(2.);
        grip.setFillColor(&NSColor::tertiaryLabelColor());
        grip.setToolTip(Some(&NSString::from_str("拖动贴边，双击折叠或展开")));
        background.addSubview(&grip);
        Some(Rc::new(Self {
            window,
            list,
            home,
            separator,
            grip,
            buttons: RefCell::default(),
            drag: Cell::default(),
            folded: Cell::default(),
            laid_out: Cell::default(),
        }))
    }

    fn motion(&self) {
        self.window.setAnimationBehavior(if reduced() {
            NSWindowAnimationBehavior::None
        } else {
            NSWindowAnimationBehavior::UtilityWindow
        });
    }

    fn layout(&self, animate: bool) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let previous = self.laid_out.get().then(|| frame(self.window.frame()));
        let Some(screen) = previous
            .and_then(|_| self.window.screen())
            .or_else(|| NSScreen::mainScreen(mtm))
        else {
            return;
        };
        let rows = if self.folded.get() {
            0
        } else {
            self.buttons.borrow().len()
        };
        let target = frame(screen.visibleFrame()).dock(previous, rows);
        // Stage Manager can reserve a strip inside visibleFrame. Resolve the
        // final legal frame before animating to avoid a second move by AppKit.
        let destination = self.window.constrainFrameRect_toScreen(
            rect(target.x, target.y, target.width, target.height),
            Some(&screen),
        );
        let slide = animate && self.window.isVisible() && !reduced();
        let list = rect(0., FOOT, WIDTH, (target.height - GRIP - FOOT).max(0.));
        let grip = rect((WIDTH - 24.) / 2., target.height - 14., 24., 4.);
        self.list.setHidden(rows == 0);
        self.list
            .setHasVerticalScroller(list.size.height + 0.5 < rows as f64 * ROW);
        self.separator.setHidden(rows == 0);
        if slide {
            NSAnimationContext::beginGrouping();
            NSAnimationContext::currentContext().setDuration(0.2);
            self.window.animator().setFrame_display(destination, true);
            self.list.animator().setFrame(list);
            self.grip.animator().setFrame(grip);
            NSAnimationContext::endGrouping();
        } else {
            self.window.setFrame_display(destination, true);
            self.list.setFrame(list);
            self.grip.setFrame(grip);
        }
        self.laid_out.set(true);
    }

    fn update(&self, items: Vec<Item>, focused: Option<isize>, restoring: bool) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let changed = !self
            .buttons
            .borrow()
            .iter()
            .map(|entry| &entry.item)
            .eq(&items);
        if changed {
            let height = ROW * items.len() as f64;
            let document = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, height));
            let mut buttons = Vec::new();
            for (index, item) in items.into_iter().enumerate() {
                let symbol = match item.key.as_str() {
                    BROWSER => Some("globe"),
                    JMM => Some("shippingbox.fill"),
                    _ => None,
                };
                let control = button(mtm, &item.label, symbol, item.number);
                if item.key == JMM {
                    control.setContentTintColor(Some(&NSColor::systemBlueColor()));
                }
                let bottom = height - (index + 1) as f64 * ROW;
                let tile = rule(mtm);
                tile.setFrame(rect(12., bottom + 5., 40., 40.));
                tile.setCornerRadius(10.);
                tile.setBorderWidth(0.5);
                tile.setBorderColor(&NSColor::separatorColor());
                let marker = rule(mtm);
                marker.setFrame(rect(4., bottom + 17., 4., 16.));
                marker.setCornerRadius(2.);
                marker.setFillColor(&NSColor::controlAccentColor());
                document.addSubview(&tile);
                document.addSubview(&marker);
                control.setFrame(rect(7., bottom + 2., WIDTH - 14., ROW - 4.));
                document.addSubview(&control);
                buttons.push(Rc::new(Entry {
                    item,
                    button: control,
                    tile,
                    marker,
                }));
            }
            self.buttons.replace(buttons);
            self.list.setDocumentView(Some(&document));
            self.layout(true);
            document.scrollRectToVisible(rect(0., (height - ROW).max(0.), WIDTH, ROW));
        }
        let label = NSString::from_str(if restoring {
            "恢复工作区"
        } else {
            "显示桌面"
        });
        self.home.setToolTip(Some(&label));
        self.home.setAccessibilityLabel(Some(&label));
        let color = if restoring {
            NSColor::controlAccentColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.home.setContentTintColor(Some(&color));
        let buttons = self.buttons.borrow().clone();
        for entry in buttons {
            let active = focused == Some(entry.item.number);
            let color = match entry.item.key.as_str() {
                BROWSER => NSColor::controlBackgroundColor(),
                JMM => NSColor::systemBlueColor().colorWithAlphaComponent(0.15),
                key => match key
                    .bytes()
                    .fold(0u8, |n, b| n.wrapping_mul(31).wrapping_add(b))
                    % 5
                {
                    0 => NSColor::systemOrangeColor(),
                    1 => NSColor::systemIndigoColor(),
                    2 => NSColor::systemTealColor(),
                    3 => NSColor::systemPurpleColor(),
                    _ => NSColor::systemBlueColor(),
                }
                .colorWithAlphaComponent(0.24),
            };
            entry.tile.setFillColor(&color);
            entry.marker.setHidden(!active);
            entry.button.setAlphaValue(if active { 1. } else { 0.90 });
        }
    }

    pub fn control(&self, key: &str) -> Option<Retained<NSButton>> {
        self.buttons
            .borrow()
            .iter()
            .find(|entry| entry.item.key == key)
            .map(|entry| entry.button.clone())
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
    current_bar().is_some_and(|bar| bar.pointer(event))
}

fn current_bar() -> Option<Rc<Bar>> {
    super::current()?.taskbar.panel.borrow().clone()
}

impl Shell {
    pub(super) fn sync_bar(&self) {
        let windows: Vec<_> = self.windows.borrow().values().cloned().collect();
        if self.taskbar.quitting.get()
            || !windows.iter().any(|s| s.key == DESK)
            || windows.len() < 2
        {
            self.taskbar.panel.take();
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(panel) = current_bar().or_else(|| Bar::new(mtm)) else {
            return;
        };
        if self.taskbar.panel.borrow().is_none() {
            self.taskbar.panel.replace(Some(Rc::clone(&panel)));
        }
        panel.motion();
        if windows.iter().any(|s| {
            s.transitioning() || (s.fullscreen() && s.native().is_some_and(|w| w.isOnActiveSpace()))
        }) {
            panel.window.orderOut(None);
            return;
        }
        let mut items: Vec<_> = windows
            .iter()
            .filter(|s| s.key != DESK)
            .filter_map(|s| {
                let label = match s.key.as_str() {
                    BROWSER => "浏览器".to_owned(),
                    JMM => "安装管理".to_owned(),
                    key => self.apps.borrow().get(key)?.app().short_name.clone(),
                };
                Some(Item {
                    key: s.key.clone(),
                    label,
                    number: s.native()?.windowNumber(),
                })
            })
            .collect();
        items.sort_by_key(|item| item.number);
        let key = self
            .active()
            .and_then(|t| t.surface.native())
            .map(|w| w.windowNumber());
        let restoring = !self.taskbar.hidden.borrow().is_empty();
        panel.update(items, key, restoring);
        if !panel.window.isVisible() && DesktopApplication::shared_application().isActive() {
            panel.window.orderFront(None);
        }
    }

    pub(super) fn task(&self, number: isize, close: bool) {
        if number == 0 {
            self.toggle_workspace();
            return;
        }
        let windows: Vec<_> = self.windows.borrow().values().cloned().collect();
        if let Some(surface) = windows
            .into_iter()
            .find(|s| s.key != DESK && s.native().is_some_and(|w| w.windowNumber() == number))
        {
            if close {
                surface.window.close();
            } else {
                self.focus_surface(&surface.key);
            }
        }
    }

    fn toggle_workspace(&self) {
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
            if let Some(surface) = windows.iter().find(|s| {
                s.key != DESK
                    && s.native()
                        .is_some_and(|w| w.windowNumber() == native.windowNumber())
            }) && native.isVisible()
                && native.isOnActiveSpace()
                && !surface.minimized()
                && !surface.fullscreen()
                && !surface.transitioning()
            {
                visible.push(Rc::clone(surface));
            }
        }
        // orderedWindows can lag the key window during a Stage Manager
        // animation. Preserve its exact identity before focusing Desk.
        if let Some(index) = visible
            .iter()
            .position(|s| s.native().is_some_and(|w| w.isKeyWindow()))
        {
            visible[..=index].rotate_right(1);
        }
        if self.options.windows_test {
            println!(
                "Workspace snapshot {:?}",
                visible.iter().map(|s| s.key.as_str()).collect::<Vec<_>>()
            );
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
                && surface.window.is_closed() == 0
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
                .retain(|w| w.upgrade().is_some_and(|s| s.key != key));
        }
    }

    pub(super) fn selected_task(&self, surface: &Rc<Surface>) {
        if surface.key != DESK {
            self.taskbar
                .hidden
                .borrow_mut()
                .retain(|s| s.upgrade().is_some_and(|item| !Rc::ptr_eq(&item, surface)));
        }
    }

    pub(super) fn quitting(&self) {
        self.taskbar.quitting.set(true);
        self.taskbar.panel.take();
    }
}
