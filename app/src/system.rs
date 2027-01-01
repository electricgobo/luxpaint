//! What each system does its own way: the menu bar, the windows for choosing a file, and the settings for motion and contrast.
//! The Mac and the browser so far. The small menu inside the window is there everywhere; on Windows and Linux choosing a file still needs a part of its own.
use std::path::PathBuf;

/// Everything the menus can ask for. Scene: which one in the folder.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]      // some are only in the menu bar of the Mac
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order { New, Open, Save, SaveAs, Jpg, Png, Gltf, Undo, Redo, Settings, Help, About, Quit, Edit, Lamps, Contours, Colours, Values, Grid, Lines, Whole, Solve, Brush, Blur, Fill, Gradient, Lighten, Darken, Erase, Larger, Smaller, Scene(u16) }
#[cfg(target_os = "macos")]
pub const ORDERS: [Order; 31] = [Order::New, Order::Open, Order::Save, Order::SaveAs, Order::Jpg, Order::Png, Order::Gltf, Order::Undo, Order::Redo, Order::Settings, Order::Help, Order::About, Order::Quit, Order::Edit, Order::Lamps, Order::Contours, Order::Colours, Order::Values, Order::Grid, Order::Lines, Order::Whole, Order::Solve, Order::Brush, Order::Blur, Order::Fill, Order::Gradient, Order::Lighten, Order::Darken, Order::Erase, Order::Larger, Order::Smaller];
/// What the painting can be exported as. JPG is the usual one (Axel).
pub const EXPORTS: [(&str, &str, Order); 3] = [("JPG\u{2026}", "e", Order::Jpg), ("PNG\u{2026}", "", Order::Png), ("glTF\u{2026}", "", Order::Gltf)];
/// The number a menu item carries.
#[cfg(target_os = "macos")]
fn number(o: Order) -> isize { if let Order::Scene(k) = o { 1000 + k as isize } else { ORDERS.iter().position(|q| *q == o).unwrap_or(0) as isize } }

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use eframe::egui;
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::{AnyObject, NSObject, Sel}, sel};
    use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem, NSModalResponseOK, NSOpenPanel, NSSavePanel, NSWorkspace};
    use objc2_foundation::{NSTimeZone, NSArray, NSString};
    use std::sync::{Mutex, OnceLock};

    static PICKED: Mutex<Vec<Order>> = Mutex::new(vec![]);
    static WAKE: OnceLock<egui::Context> = OnceLock::new();
    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "LuxpaintMenu"]
        struct Target;
        impl Target {
            #[unsafe(method(pick:))]
            fn pick(&self, item: &NSMenuItem) { let n = item.tag(); if let Some(o) = if n >= 1000 { Some(Order::Scene((n - 1000) as u16)) } else { ORDERS.get(n as usize).copied() } { PICKED.lock().unwrap().push(o); } if let Some(c) = WAKE.get() { c.request_repaint(); } }
        }
    );

    pub fn menu(ctx: &egui::Context) {
        let Some(mtm) = MainThreadMarker::new() else { return }; let app = NSApplication::sharedApplication(mtm); let Some(bar) = app.mainMenu() else { return };
        let _ = WAKE.set(ctx.clone()); let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] }; let target: &'static AnyObject = unsafe { &*(Retained::into_raw(target) as *const AnyObject) };      // lives as long as the app
        let item = |name: &str, action: Sel, key: &str| unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(name), Some(action), &NSString::from_str(key)) };
        let ours = |i: &NSMenuItem, o: Order| { unsafe { i.setTarget(Some(target)); i.setAction(Some(sel!(pick:))); } i.setTag(number(o)); };
        let order = |name: &str, key: &str, o: Order| { let i = item(name, sel!(pick:), key); ours(&i, o); i };
        let menu = |name: &str| { let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(name)); let i = NSMenuItem::new(mtm); i.setSubmenu(Some(&m)); bar.addItem(&i); m };
        let line = || NSMenuItem::separatorItem(mtm);

        if let Some(first) = bar.itemArray().iter().next().and_then(|i| i.submenu()) {
            for i in first.itemArray().iter() { let t = i.title().to_string(); if t.contains("luxpaint") { i.setTitle(&NSString::from_str(&t.replace("luxpaint", "Luxpaint"))); } if t.starts_with("About") { ours(&i, Order::About); } if i.keyEquivalent().to_string() == "q" { ours(&i, Order::Quit); } }      // the usual one would close without asking to save
            first.insertItem_atIndex(&line(), 1); first.insertItem_atIndex(&order("Settings\u{2026}", ",", Order::Settings), 2);
        }
        let m = menu("File"); m.addItem(&order("New", "n", Order::New)); m.addItem(&order("Open\u{2026}", "o", Order::Open)); m.addItem(&line()); m.addItem(&item("Close", sel!(performClose:), "w")); m.addItem(&order("Save", "s", Order::Save));
        let more = order("Save As\u{2026}", "s", Order::SaveAs); more.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift); m.addItem(&more); m.addItem(&line()); for (name, key, o) in EXPORTS { m.addItem(&order(&format!("Export {name}"), key, o)); } let later = item("Send to AI (Planned)", sel!(pick:), ""); unsafe { later.setAction(None); } m.addItem(&later);      // without an action the system shows it grey
        let m = menu("Edit"); m.addItem(&order("Undo", "z", Order::Undo)); let again = order("Redo", "z", Order::Redo); again.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift); m.addItem(&again);
        m.addItem(&line()); m.addItem(&order("Find All Lights Again", "", Order::Solve));
        // the keys of the tools are plain letters, which the menu would also take while a rule is being typed: it names them only
        let m = menu("Tools"); for (name, o) in [("Brush", Order::Brush), ("Blur", Order::Blur), ("Gradient", Order::Gradient), ("Fill", Order::Fill), ("Edit", Order::Edit)] { m.addItem(&order(name, "", o)); } m.addItem(&line()); for (name, o) in [("Lighten", Order::Lighten), ("Darken", Order::Darken), ("Erase", Order::Erase)] { m.addItem(&order(name, "", o)); }
        let m = menu("View"); m.addItem(&order("Analysis", "1", Order::Colours)); m.addItem(&line());
        for (name, key, o) in [("Lights", "2", Order::Lamps), ("Grid", "3", Order::Grid), ("Numbers", "4", Order::Values), ("Isolines", "5", Order::Contours), ("Outlines", "6", Order::Lines)] { m.addItem(&order(name, key, o)); } m.addItem(&line()); for (name, key, o) in [("Whole Room", "0", Order::Whole), ("Larger Interface", "+", Order::Larger), ("Smaller Interface", "-", Order::Smaller)] { m.addItem(&order(name, key, o)); }
        menu("Examples");
        let m = menu("Window"); m.addItem(&item("Minimize", sel!(performMiniaturize:), "m")); m.addItem(&item("Zoom", sel!(performZoom:), "")); app.setWindowsMenu(Some(&m));
        let m = menu("Help"); m.addItem(&order("Luxpaint Help", "?", Order::Help));
        if std::env::var_os("LUXPAINT_TEST").is_some() {      // the self-test presses every item of ours once and says what arrived
            for top in bar.itemArray().iter() { let Some(m) = top.submenu() else { continue }; let names: Vec<String> = m.itemArray().iter().map(|i| i.title().to_string()).collect(); println!("menu: {}", names.join(" | "));
                for (k, i) in m.itemArray().iter().enumerate() { if i.action() == Some(sel!(pick:)) { m.performActionForItemAtIndex(k as isize); println!("  {} -> {:?}", i.title(), picked()); } } }
        }
    }
    /// Fills the menu with what lies in the folder of scenes.
    pub fn scenes(names: &[String]) {
        let Some(mtm) = MainThreadMarker::new() else { return }; let Some(bar) = NSApplication::sharedApplication(mtm).mainMenu() else { return }; let all: Vec<_> = bar.itemArray().iter().filter_map(|i| i.submenu()).collect();
        let Some(m) = all.iter().find(|m| m.title().to_string() == "Examples") else { return }; m.removeAllItems(); let target = all.iter().flat_map(|m| m.itemArray().iter().collect::<Vec<_>>()).find(|i| i.action() == Some(sel!(pick:))).and_then(|i| i.target());
        for (k, name) in names.iter().enumerate() { let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(name), Some(sel!(pick:)), &NSString::from_str("")) }; unsafe { i.setTarget(target.as_deref()); } i.setTag(number(Order::Scene(k as u16))); m.addItem(&i); }
    }
    /// Ticks in the menu bar beside what is on. Only touches the menus when something changed.
    pub fn mark(all: &[(Order, bool)]) {
        static LAST: Mutex<u64> = Mutex::new(u64::MAX); let now = all.iter().enumerate().fold(0, |n, (k, a)| n | (a.1 as u64) << k); let mut last = LAST.lock().unwrap(); if *last == now { return; }
        let Some(bar) = MainThreadMarker::new().and_then(|m| NSApplication::sharedApplication(m).mainMenu()) else { return }; *last = now;
        for top in bar.itemArray().iter() { let Some(m) = top.submenu() else { continue }; for i in m.itemArray().iter() { if i.action() == Some(sel!(pick:)) && let Some((_, on)) = all.iter().find(|a| number(a.0) == i.tag()) { let _: () = unsafe { msg_send![&*i, setState: *on as isize] }; } } }
    }
    pub fn picked() -> Vec<Order> { std::mem::take(&mut PICKED.lock().unwrap()) }
    #[allow(deprecated)]      // by ending is simplest, and .lxp isn't registered with the system
    pub fn choose(save: Option<&str>, kinds: &[&str]) -> Option<PathBuf> {
        let mtm = MainThreadMarker::new()?; let kinds = NSArray::from_retained_slice(&kinds.iter().map(|k| NSString::from_str(k)).collect::<Vec<_>>());
        let panel: Retained<NSSavePanel> = if let Some(name) = save { let p = NSSavePanel::savePanel(mtm); p.setNameFieldStringValue(&NSString::from_str(name)); p } else { Retained::into_super(NSOpenPanel::openPanel(mtm)) };
        panel.setAllowedFileTypes(Some(&kinds)); if panel.runModal() != NSModalResponseOK { return None; } panel.URL()?.path().map(|p| PathBuf::from(p.to_string()))
    }
    /// How many seconds the clock here is ahead of the one in Greenwich.
    pub fn ahead() -> i64 { NSTimeZone::localTimeZone().secondsFromGMT() as i64 }
    pub fn choose_folder() -> Option<PathBuf> {
        let panel = NSOpenPanel::openPanel(MainThreadMarker::new()?); panel.setCanChooseDirectories(true); panel.setCanChooseFiles(false);
        if panel.runModal() != NSModalResponseOK { return None; } panel.URL()?.path().map(|p| PathBuf::from(p.to_string()))
    }
    /// Less motion, more contrast, nothing see-through.
    pub fn wishes() -> (bool, bool, bool) { let w = NSWorkspace::sharedWorkspace(); (w.accessibilityDisplayShouldReduceMotion(), w.accessibilityDisplayShouldIncreaseContrast(), w.accessibilityDisplayShouldReduceTransparency()) }
}
#[cfg(target_os = "macos")]
pub use mac::{ahead, choose, choose_folder, mark, menu, picked, scenes, wishes};

/// In the browser: files come through its own window, some time after one asked for them, and what the system wishes is asked of the page.
#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use eframe::egui;
    use std::sync::{Mutex, OnceLock, atomic::{AtomicBool, Ordering::Relaxed}};
    use wasm_bindgen::{JsCast, closure::Closure};
    static ARRIVED: Mutex<Vec<(PathBuf, bool)>> = Mutex::new(vec![]);
    static WAKE: OnceLock<egui::Context> = OnceLock::new();
    static UNSAVED: AtomicBool = AtomicBool::new(false);

    pub fn menu(ctx: &egui::Context) {
        let _ = WAKE.set(ctx.clone()); let Some(w) = web_sys::window() else { return };
        // the browser asks before it closes or reloads a page with an unsaved painting
        let ask = Closure::<dyn Fn(web_sys::BeforeUnloadEvent)>::new(|e: web_sys::BeforeUnloadEvent| if UNSAVED.load(Relaxed) { e.prevent_default(); e.set_return_value("unsaved"); }); w.set_onbeforeunload(Some(ask.as_ref().unchecked_ref())); ask.forget();
    }
    pub fn unsaved(yes: bool) { UNSAVED.store(yes, Relaxed); }
    pub fn mark(_: &[(Order, bool)]) {}
    pub fn scenes(_: &[String]) {}
    pub fn picked() -> Vec<Order> { vec![] }
    /// What was chosen or dropped, once the browser has read it. The second value: it was dropped, so nobody has asked yet whether to save.
    pub fn arrived() -> Vec<(PathBuf, bool)> { std::mem::take(&mut ARRIVED.lock().unwrap()) }
    async fn take(file: web_sys::File, dropped: bool) {
        let Ok(data) = wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await else { return };
        let name = PathBuf::from(file.name()); crate::disk::opened(&name, js_sys::Uint8Array::new(&data).to_vec()); ARRIVED.lock().unwrap().push((name, dropped)); if let Some(c) = WAKE.get() { c.request_repaint(); }
    }
    pub fn dropped(file: &web_sys::File) { wasm_bindgen_futures::spawn_local(take(file.clone(), true)); }
    /// Saving: the name of the download. Opening: nothing yet, the file comes through `arrived`.
    pub fn choose(save: Option<&str>, kinds: &[&str]) -> Option<PathBuf> {
        if let Some(n) = save { return Some(n.into()); }
        let page = web_sys::window()?.document()?; let input: web_sys::HtmlInputElement = page.create_element("input").ok()?.unchecked_into(); input.set_type("file");
        if !on_ipad() { input.set_accept(&kinds.iter().map(|k| format!(".{k}")).collect::<Vec<_>>().join(",")); }      // there an unknown ending would make every file grey
        let same = input.clone(); let done = Closure::once_into_js(move || if let Some(f) = same.files().and_then(|f| f.get(0)) { wasm_bindgen_futures::spawn_local(take(f, false)); });
        input.set_onchange(Some(done.unchecked_ref())); input.click(); None
    }
    pub fn ahead() -> i64 { -60 * js_sys::Date::new_0().get_timezone_offset() as i64 }
    pub fn choose_folder() -> Option<PathBuf> { None }
    pub fn wishes() -> (bool, bool, bool) {
        let is = |q: &str| web_sys::window().and_then(|w| w.match_media(q).ok().flatten()).is_some_and(|m| m.matches());
        (is("(prefers-reduced-motion: reduce)"), is("(prefers-contrast: more)"), is("(prefers-reduced-transparency: reduce)"))
    }
    fn platform() -> String { web_sys::window().map_or(String::new(), |w| { let n = w.navigator(); n.platform().unwrap_or_default() + &n.user_agent().unwrap_or_default() }) }
    fn on_ipad() -> bool { web_sys::window().is_some_and(|w| w.navigator().max_touch_points() > 1) && mac() }
    /// Whether the keys are called Command and Option.
    pub fn mac() -> bool { static IS: OnceLock<bool> = OnceLock::new(); *IS.get_or_init(|| { let p = platform(); p.contains("Mac") || p.contains("iPad") || p.contains("iPhone") }) }
}
#[cfg(target_arch = "wasm32")]
pub use web::{ahead, arrived, choose, choose_folder, dropped, mac, mark, menu, picked, scenes, unsaved, wishes};
#[cfg(not(target_arch = "wasm32"))]
pub fn mac() -> bool { cfg!(target_os = "macos") }

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
mod other {
    use super::*;
    pub fn menu(_: &eframe::egui::Context) {}
    pub fn mark(_: &[(Order, bool)]) {}
    pub fn scenes(_: &[String]) {}
    pub fn picked() -> Vec<Order> { vec![] }
    /// Not built yet: until then a painting is saved in the home folder and opened by dropping it on the window.
    pub fn choose(save: Option<&str>, _: &[&str]) -> Option<PathBuf> { let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?; save.map(|n| PathBuf::from(home).join(n)) }
    pub fn ahead() -> i64 { 0 }
    pub fn choose_folder() -> Option<PathBuf> { None }
    pub fn wishes() -> (bool, bool, bool) { (false, false, false) }
}
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
pub use other::{ahead, choose, choose_folder, mark, menu, picked, scenes, wishes};
