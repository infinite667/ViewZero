// AppKit/WKWebView objects live exclusively on the native main thread.
use crate::browser::{Command::*, *};
use block2::{Block, RcBlock};
use objc2::{
    class, msg_send,
    rc::autoreleasepool,
    runtime::{AnyObject, Bool, ClassBuilder, Sel},
    sel,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::{cell::Cell, ptr::null_mut};
#[link(name = "AppKit", kind = "framework")]
#[link(name = "WebKit", kind = "framework")]
extern "C" {}
type Obj = *mut AnyObject;
const NIL: Obj = null_mut();
// NSTextAlignmentCenter has a different number on each processor.
pub const CENTER: isize = if cfg!(target_arch = "aarch64") { 1 } else { 2 };
thread_local! {
    static WIN:Cell<Obj>=const{Cell::new(NIL)};
    static ROOT:Cell<Obj>=const{Cell::new(NIL)};
    static START:Cell<Obj>=const{Cell::new(NIL)};
    static LABEL:Cell<Obj>=const{Cell::new(NIL)};
    static TARGET:Cell<Obj>=const{Cell::new(NIL)};
    static TABS:Cell<Obj>=const{Cell::new(NIL)};
    static EDIT:Cell<Obj>=const{Cell::new(NIL)};
    static PRIVATE_STORE:Cell<Obj>=const{Cell::new(NIL)};
}
macro_rules! send { ($($t:tt)*)=>{{let _:()=msg_send![$($t)*];}} }
fn frame(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn string(s: Obj) -> String {
    if s.is_null() {
        String::new()
    } else {
        (&*(s as *const NSString)).to_string()
    }
}
unsafe fn release(p: Obj) {
    if !p.is_null() {
        send![p, release];
    }
}
unsafe fn add(parent: Obj, child: Obj, mask: usize) {
    send![child,setAutoresizingMask:mask];
    send![parent,addSubview:child];
}
unsafe fn area() -> NSRect {
    let r: NSRect = msg_send![ROOT.get(), bounds];
    frame(0., 0., r.size.width, r.size.height - 92.)
}
#[path = "mac_extra.rs"]
mod extra;
pub use extra::{popup, Popup};
pub struct View(Obj);
impl View {
    // An error page covers the view without closing it.
    pub fn show(&self, show: bool) {
        self.visible(show);
    }
    // Typed text cannot be seen from here, so tabs are never unloaded without asking.
    pub fn idle(&self) -> bool {
        false
    }
    pub fn visible(&self, show: bool) {
        extra::OPENERS.with_borrow_mut(|o| o.show(self.0 as usize, show));
        unsafe {
            send![self.0,setHidden:Bool::new(!show)];
        }
    }
    pub fn navigate(&self, url: &str) {
        unsafe {
            extra::OPENERS.with_borrow_mut(|o| o.clear(self.0 as usize));
            extra::load(self.0, url);
        }
    }
    pub fn command(&self, cmd: Command) {
        unsafe {
            let _: Obj = match cmd {
                Back => msg_send![self.0, goBack],
                Forward => msg_send![self.0, goForward],
                _ => msg_send![self.0, reload],
            };
        }
    }
}
impl Drop for View {
    fn drop(&mut self) {
        extra::forget(self.0);
        unsafe {
            send![self.0,setUIDelegate:NIL];
            send![self.0,setNavigationDelegate:NIL];
            send![self.0, removeFromSuperview];
            release(self.0);
        }
    }
}
unsafe extern "C-unwind" fn policy(
    _: &AnyObject,
    _: Sel,
    view: Obj,
    action: Obj,
    decision: &Block<dyn Fn(isize)>,
) {
    let req: Obj = msg_send![action, request];
    let u: Obj = msg_send![req, URL];
    let s: Obj = msg_send![u, absoluteString];
    let url = string(s);
    let target: Obj = msg_send![action, targetFrame];
    // No target frame means a new window. WebKit asks for it right after this.
    let ok = allowed(&url) || url == "about:blank";
    let main: Bool = if target.is_null() {
        Bool::NO
    } else {
        msg_send![target, isMainFrame]
    };
    let replaced = ok && main.as_bool() && url != "about:blank" && extra::redirect(view, &url);
    decision.call(((ok && !replaced) as isize,));
}
unsafe extern "C-unwind" fn location(_: &AnyObject, _: Sel, w: Obj, _: Obj) {
    let id = extra::id_of(w);
    let u: Obj = msg_send![w, URL];
    let s: Obj = msg_send![u, absoluteString];
    dispatch(Event::Source(id, string(s)));
    extra::titled(w);
}
unsafe fn make_view(id: u64, list: Obj) {
    if list.is_null() {
        dispatch(Event::Failed(id));
        return;
    }
    // A popup shares its opener's rules and storage.
    if let Some(w) = extra::take_popup(id) {
        attach(id, w);
        return;
    }
    let cfg: Obj = msg_send![class!(WKWebViewConfiguration), new];
    if private() {
        let mut store = PRIVATE_STORE.get();
        if store.is_null() {
            store = msg_send![class!(WKWebsiteDataStore), nonPersistentDataStore];
            if store.is_null() {
                release(cfg);
                dispatch(Event::Failed(id));
                return;
            }
            let _: Obj = msg_send![store, retain];
            PRIVATE_STORE.set(store);
        }
        send![cfg,setWebsiteDataStore:store];
    }
    let manager: Obj = msg_send![cfg, userContentController];
    send![manager,addContentRuleList:list];
    let w = extra::new_page(cfg);
    release(cfg);
    if w.is_null() {
        dispatch(Event::Failed(id));
        return;
    }
    attach(id, w);
}
unsafe fn attach(id: u64, w: Obj) {
    extra::install(w, id);
    send![w,setNavigationDelegate:TARGET.get()];
    send![w,setHidden:Bool::YES];
    add(ROOT.get(), w, 18);
    dispatch(Event::Ready(id, View(w)));
}
pub fn create(id: u64) {
    unsafe {
        let store: Obj = msg_send![class!(WKContentRuleListStore), defaultStore];
        let rules = NSString::from_str(&crate::shield::webkit_rules());
        let done = RcBlock::new(move |list: Obj, _err: Obj| make_view(id, list));
        send![store,compileContentRuleListForIdentifier:&*NSString::from_str("ViewZeroShield"),encodedContentRuleList:&*rules,completionHandler:&*done];
    }
}
pub fn focus() {
    unsafe {
        let _: Bool = msg_send![WIN.get(),makeFirstResponder:EDIT.get()];
        send![EDIT.get(),selectText:NIL];
    }
}
pub fn quit() {
    if extra::finishing() {
        return;
    }
    unsafe {
        let app: Obj = msg_send![class!(NSApplication), sharedApplication];
        send![app,stop:NIL];
    }
}
unsafe fn alert(s: &str, confirm: bool) -> bool {
    let a: Obj = msg_send![class!(NSAlert), new];
    send![a,setMessageText:&*NSString::from_str(s)];
    let _: Obj = msg_send![a,addButtonWithTitle:&*NSString::from_str("OK")];
    if confirm {
        let _: Obj = msg_send![a,addButtonWithTitle:&*NSString::from_str("Cancel")];
    }
    let answer: isize = msg_send![a, runModal];
    release(a);
    answer == 1000
}
pub fn invalid() {
    unsafe {
        alert(
            "Enter a search or a web address without credentials.",
            false,
        );
    }
    focus();
}
pub fn render(b: &Browser, update: bool) {
    unsafe {
        let t = b.current();
        if update {
            send![EDIT.get(),setStringValue:&*NSString::from_str(&t.url)];
        }
        let headline = extra::show(t);
        send![START.get(),setHidden:Bool::new(t.view.is_some() && t.error.is_none())];
        send![TABS.get(), removeAllItems];
        for (idx, tab) in b.tabs.iter().enumerate() {
            send![TABS.get(),addItemWithTitle:&*NSString::from_str(&format!("{}   {}",idx+1,tab.label()))];
        }
        send![TABS.get(),selectItemAtIndex:b.at as isize];
        let title = format!(
            "ViewZero{}{}",
            if private() { " • Private" } else { "" },
            if t.url.starts_with("http://") {
                " • Not secure"
            } else {
                ""
            }
        );
        send![WIN.get(),setTitle:&*NSString::from_str(&title)];
        let label = headline.unwrap_or(if !t.url.is_empty() {
            "Opening page…"
        } else if private() {
            "Private window"
        } else {
            "V⁰   ViewZero"
        });
        send![LABEL.get(),setStringValue:&*NSString::from_str(label)];
    }
}
const ACTIONS: [Command; 18] = [
    Back,
    Forward,
    Reload,
    Home,
    New,
    Close,
    WindowMode(true),
    Release,
    Link(0),
    Link(1),
    Link(2),
    Link(3),
    Link(4),
    Focus,
    Next,
    Previous,
    WindowMode(false),
    WindowMode(true),
];
unsafe extern "C-unwind" fn press(_: &AnyObject, _: Sel, sender: Obj) {
    if sender == EDIT.get() {
        let s: Obj = msg_send![sender, stringValue];
        dispatch(Event::Input(string(s)));
    } else if sender == TABS.get() {
        let n: isize = msg_send![sender, indexOfSelectedItem];
        command(Select(n as usize));
    } else {
        let i: isize = msg_send![sender, tag];
        if extra::tool(i as usize) {
            return;
        }
        let cmd = ACTIONS[i as usize];
        if !matches!(cmd, Release)
            || alert(
                "Unload background pages? Unsaved changes will be lost.",
                true,
            )
        {
            command(cmd)
        }
    }
}
unsafe extern "C-unwind" fn closed(_: &AnyObject, _: Sel, _: Obj) {
    quit();
}
unsafe fn wire(w: Obj) {
    send![w,setTarget:TARGET.get()];
    send![w,setAction:sel!(pressed:)];
}
unsafe fn button(parent: Obj, s: &str, tag: usize, f: NSRect, mask: usize) -> Obj {
    let btn: Obj = msg_send![class!(NSButton),buttonWithTitle:&*NSString::from_str(s),target:TARGET.get(),action:sel!(pressed:)];
    send![btn,setFrame:f];
    send![btn,setTag:tag as isize];
    add(parent, btn, mask);
    btn
}
unsafe fn menus(app: Obj) {
    let menu: Obj = msg_send![class!(NSMenu), new];
    for (name, edit) in [("ViewZero", false), ("Edit", true)] {
        let top: Obj = msg_send![class!(NSMenuItem), new];
        let submenu: Obj = msg_send![class!(NSMenu), alloc];
        let submenu: Obj = msg_send![submenu,initWithTitle:&*NSString::from_str(name)];
        send![menu,addItem:top];
        send![top,setSubmenu:submenu];
        let items = if edit {
            vec![
                ("Cut", "x", 0, sel!(cut:)),
                ("Copy", "c", 0, sel!(copy:)),
                ("Paste", "v", 0, sel!(paste:)),
                ("Select All", "a", 0, sel!(selectAll:)),
            ]
        } else {
            vec![
                ("New Tab", "t", 4, sel!(pressed:)),
                ("New Window", "n", 16, sel!(pressed:)),
                ("New Private Window", "N", 17, sel!(pressed:)),
                ("Address", "l", 13, sel!(pressed:)),
                ("Reload", "r", 2, sel!(pressed:)),
                ("Next Tab", "]", 14, sel!(pressed:)),
                ("Previous Tab", "[", 15, sel!(pressed:)),
                ("Close Tab", "w", 5, sel!(pressed:)),
                ("Quit", "q", extra::QUIT, sel!(pressed:)),
            ]
        };
        for (s, key, tag, action) in items {
            let item: Obj = msg_send![submenu,addItemWithTitle:&*NSString::from_str(s),action:action,keyEquivalent:&*NSString::from_str(key)];
            if tag > 0 {
                send![item,setTarget:TARGET.get()];
                send![item,setTag:tag as isize];
            }
        }
    }
    extra::menus(menu);
    send![app,setMainMenu:menu];
}
pub fn run() {
    autoreleasepool(|_| unsafe {
        let mut builder = ClassBuilder::new(c"ViewZeroController", class!(NSObject)).unwrap();
        builder.add_method(
            sel!(pressed:),
            press as unsafe extern "C-unwind" fn(_, _, _),
        );
        builder.add_method(
            sel!(windowWillClose:),
            closed as unsafe extern "C-unwind" fn(_, _, _),
        );
        builder.add_method(
            sel!(webView:decidePolicyForNavigationAction:decisionHandler:),
            policy as unsafe extern "C-unwind" fn(_, _, _, _, _),
        );
        for selector in [
            sel!(webView:didCommitNavigation:),
            sel!(webView:didFinishNavigation:),
        ] {
            builder.add_method(
                selector,
                location as unsafe extern "C-unwind" fn(_, _, _, _),
            );
        }
        extra::methods(&mut builder);
        let class = builder.register();
        let target: Obj = msg_send![class, new];
        TARGET.set(target);
        extra::ready();
        let app: Obj = msg_send![class!(NSApplication), sharedApplication];
        let _: Bool = msg_send![app,setActivationPolicy:0isize];
        let dark: Obj = msg_send![class!(NSAppearance),appearanceNamed:&*NSString::from_str("NSAppearanceNameDarkAqua")];
        send![app,setAppearance:dark];
        menus(app);
        let win: Obj = msg_send![class!(NSWindow), alloc];
        let win: Obj = msg_send![win,initWithContentRect:frame(0.,0.,1080.,700.),styleMask:15usize,backing:2usize,defer:Bool::NO];
        WIN.set(win);
        send![win,setReleasedWhenClosed:Bool::NO];
        send![win,setDelegate:target];
        send![win,setContentMinSize:NSSize::new(680.,440.)];
        let root: Obj = msg_send![win, contentView];
        ROOT.set(root);
        let tabs: Obj = msg_send![class!(NSPopUpButton), alloc];
        let tabs: Obj = msg_send![tabs,initWithFrame:frame(8.,658.,265.,34.),pullsDown:Bool::NO];
        TABS.set(tabs);
        wire(tabs);
        add(root, tabs, 8);
        for (i, (s, x, w)) in [
            ("+", 275., 42.),
            ("×", 317., 42.),
            ("Private window", 365., 144.),
            ("Free RAM", 512., 108.),
            ("Screenshot", 640., 110.),
            ("Record", 752., 90.),
        ]
        .into_iter()
        .enumerate()
        {
            let tag = match i {
                4 => extra::SHOT,
                5 => extra::RECORD,
                _ => i + 4,
            };
            button(root, s, tag, frame(x, 658., w, 34.), 8);
        }
        for (i, s) in ["←", "→", "↻", "⌂"].iter().enumerate() {
            button(root, s, i, frame(8. + i as f64 * 42., 618., 41., 32.), 8);
        }
        let edit: Obj = msg_send![class!(NSTextField), alloc];
        let edit: Obj = msg_send![edit,initWithFrame:frame(184.,619.,880.,29.)];
        EDIT.set(edit);
        wire(edit);
        send![edit,setPlaceholderString:&*NSString::from_str("Search Google or enter an address")];
        add(root, edit, 10);
        let start: Obj = msg_send![class!(NSView), alloc];
        let start: Obj = msg_send![start,initWithFrame:area()];
        START.set(start);
        add(root, start, 18);
        let bytes = include_bytes!("../assets/dusk.jpg");
        let data: Obj = msg_send![class!(NSData),dataWithBytes:bytes.as_ptr().cast::<std::ffi::c_void>(),length:bytes.len()];
        let image: Obj = msg_send![class!(NSImage), alloc];
        let image: Obj = msg_send![image,initWithData:data];
        let bg: Obj = msg_send![class!(NSImageView),imageViewWithImage:image];
        send![bg,setImageScaling:1usize];
        send![bg,setFrame:area()];
        add(start, bg, 18);
        let label: Obj =
            msg_send![class!(NSTextField),labelWithString:&*NSString::from_str("ViewZero")];
        LABEL.set(label);
        let font: Obj = msg_send![class!(NSFont),boldSystemFontOfSize:32f64];
        send![label,setFont:font];
        send![label,setFrame:frame(40.,440.,1000.,52.)];
        send![label,setAlignment: CENTER];
        add(start, label, 10);
        extra::error_page(start);
        for (i, (s, _)) in LINKS.iter().enumerate() {
            extra::link(button(
                start,
                s,
                i + 8,
                frame(270. + i as f64 * 110., 395., 106., 36.),
                13,
            ));
        }
        send![win, center];
        send![win,makeKeyAndOrderFront:NIL];
        send![app,activateIgnoringOtherApps:Bool::YES];
        dispatch(Event::Start);
        send![app, run];
        shutdown();
    });
}
