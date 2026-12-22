// Page tools for macOS: permissions, popups, the right-click menu, errors, full screen,
// screenshots and recording. Views and state stay on the main thread.
use super::*;
use crate::rules::{self, Guard, Openers, Step};
use objc2::{runtime::AnyClass};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{c_char, c_int, c_void},
    path::PathBuf,
};

extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}
pub struct Popup {
    pub url: String,
    view: Obj,
}
struct Recorder {
    stream: Obj,
    output: Obj,
    path: PathBuf,
}
thread_local! {
    static GUARD: RefCell<Guard> = RefCell::default();
    pub static OPENERS: RefCell<Openers> = RefCell::default();
    static IDS: RefCell<HashMap<usize, u64>> = RefCell::default();
    static POPUPS: RefCell<Vec<(u64, Obj)>> = const { RefCell::new(vec![]) };
    static ANSWERS: RefCell<HashMap<(String, isize), bool>> = RefCell::default();
    static CURRENT: Cell<Obj> = const { Cell::new(NIL) };
    static CURRENT_ID: Cell<u64> = const { Cell::new(0) };
    static ADDRESS: RefCell<String> = RefCell::default();
    static ERROR: Cell<Option<&'static str>> = const { Cell::new(None) };
    static HINT: Cell<Obj> = const { Cell::new(NIL) };
    static BUTTONS: Cell<[Obj; 3]> = const { Cell::new([NIL; 3]) };
    static LINKBAR: RefCell<Vec<Obj>> = const { RefCell::new(vec![]) };
    static MARKS: Cell<Obj> = const { Cell::new(NIL) };
    static JOB: RefCell<Option<Recorder>> = const { RefCell::new(None) };
    static STARTING: Cell<bool> = const { Cell::new(false) };
    static LEAVING: Cell<bool> = const { Cell::new(false) };
}
fn text(s: &str) -> objc2::rc::Retained<NSString> {
    NSString::from_str(s)
}
fn page() -> Obj {
    CURRENT.get()
}
pub fn id_of(w: Obj) -> u64 {
    IDS.with_borrow(|m| m.get(&(w as usize)).copied().unwrap_or(0))
}
pub fn forget(w: Obj) {
    OPENERS.with_borrow_mut(|o| o.clear(w as usize));
    IDS.with_borrow_mut(|m| m.remove(&(w as usize)));
    if CURRENT.get() == w {
        CURRENT.set(NIL);
    }
}
unsafe fn address_of(url: Obj) -> String {
    if url.is_null() {
        return String::new();
    }
    string(msg_send![url, absoluteString])
}

// ---- Popups
pub fn popup(id: u64, p: Popup) {
    POPUPS.with_borrow_mut(|q| q.push((id, p.view)));
}
pub fn take_popup(id: u64) -> Option<Obj> {
    POPUPS.with_borrow_mut(|q| {
        q.iter()
            .position(|(n, _)| *n == id)
            .map(|i| q.swap_remove(i).1)
    })
}
// WebKit only asks for windows that follow a click. Using the configuration it supplies
// keeps the link to the page that opened the window, which sign-in pages need.
unsafe extern "C-unwind" fn open_popup(
    _: &AnyObject,
    _: Sel,
    opener: Obj,
    cfg: Obj,
    action: Obj,
    _: Obj,
) -> Obj {
    let req: Obj = msg_send![action, request];
    let url = address_of(msg_send![req, URL]);
    if !(allowed(&url) || url.is_empty() || url == "about:blank") {
        return NIL;
    }
    let view = new_page(cfg);
    if !view.is_null() {
        let from = address_of(msg_send![opener, URL]);
        OPENERS.with_borrow_mut(|o| o.opened(opener as usize, from));
        dispatch(Event::Popup(Popup { url, view }));
    }
    view
}
unsafe extern "C-unwind" fn page_closed(_: &AnyObject, _: Sel, w: Obj) {
    dispatch(Event::CloseId(id_of(w)));
}
pub unsafe fn new_page(cfg: Obj) -> Obj {
    let class = AnyClass::get(c"ViewZeroPage").unwrap_or(class!(WKWebView));
    let w: Obj = msg_send![class, alloc];
    msg_send![w, initWithFrame: area(), configuration: cfg]
}

// ---- Loading and errors
// Returns true when this navigation must stop because another one replaces it.
pub unsafe fn redirect(w: Obj, url: &str) -> bool {
    let id = id_of(w);
    if OPENERS.with_borrow(|o| o.advert(w as usize, false, url)) {
        return true;
    }
    match GUARD.with_borrow_mut(|g| g.check(id, url)) {
        Step::Load => false,
        Step::Replace(secure) => {
            load(w, &secure);
            true
        }
        Step::Warn => {
            dispatch(Event::Broken(id, Some((rules::INSECURE, url.into()))));
            true
        }
    }
}
pub unsafe fn load(w: Obj, url: &str) {
    let u: Obj = msg_send![class!(NSURL), URLWithString: &*text(url)];
    if !u.is_null() {
        let req: Obj = msg_send![class!(NSURLRequest), requestWithURL: u];
        let _: Obj = msg_send![w, loadRequest: req];
    }
}
unsafe extern "C-unwind" fn started(_: &AnyObject, _: Sel, w: Obj, _: Obj) {
    dispatch(Event::Broken(id_of(w), None));
}
unsafe extern "C-unwind" fn failed(_: &AnyObject, _: Sel, w: Obj, _: Obj, error: Obj) {
    let code: isize = msg_send![error, code];
    let domain = string(msg_send![error, domain]);
    // Stopped on purpose: by the person, a download, or ViewZero itself.
    if code == -999 || domain == "WebKitErrorDomain" && code == 102 {
        return;
    }
    let info: Obj = msg_send![error, userInfo];
    let url: Obj = msg_send![info, objectForKey: &*text("NSErrorFailingURLStringKey")];
    let id = id_of(w);
    let page = match GUARD.with_borrow_mut(|g| g.failed(id)) {
        Some(plain) => (rules::INSECURE, plain),
        None => (
            match code {
                -1003 | -1006 | -1009 => rules::NOT_FOUND,
                -1206..=-1200 => rules::UNTRUSTED,
                _ => rules::FAILED,
            },
            string(url),
        ),
    };
    dispatch(Event::Broken(id, Some(page)));
}
unsafe extern "C-unwind" fn crashed(_: &AnyObject, _: Sel, w: Obj) {
    dispatch(Event::Crashed(id_of(w)));
}
pub unsafe fn titled(w: Obj) {
    dispatch(Event::Title(id_of(w), string(msg_send![w, title])));
    dispatch(Event::Refresh);
}

// ---- Permissions
unsafe extern "C-unwind" fn media(
    _: &AnyObject,
    _: Sel,
    w: Obj,
    origin: Obj,
    _: Obj,
    kind: isize,
    decision: &Block<dyn Fn(isize)>,
) {
    let host = string(msg_send![origin, host]);
    let scheme = string(msg_send![origin, protocol]);
    let safe = scheme == "https" || host == "localhost";
    if !safe || w != page() {
        decision.call((2,));
        return;
    }
    let site = format!("{scheme}://{host}");
    let key = (site.clone(), kind);
    let known = ANSWERS.with_borrow(|a| a.get(&key).copied());
    let yes = known.unwrap_or_else(|| {
        let what = match kind {
            0 => "use your camera",
            1 => "use your microphone",
            _ => "use your camera and microphone",
        };
        let yes = alert(
            &format!("Allow {site} to {what}?\n\nViewZero remembers your answer until this window closes."),
            true,
        );
        ANSWERS.with_borrow_mut(|a| a.insert(key, yes));
        yes
    });
    decision.call((if yes { 1 } else { 2 },));
}

// ---- Menus and page tools
pub const BOOKMARK: usize = 100;
pub const SHOT: usize = 101;
pub const RECORD: usize = 102;
pub const SOURCE: usize = 103;
pub const FULL: usize = 104;
pub const REOPEN: usize = 105;
pub const QUIT: usize = 109;
const AGAIN: usize = 106;
const LEAVE: usize = 107;
const ACCEPT: usize = 108;
const OPEN_MARK: usize = 1000;

// Adds ViewZero's items to the menu WebKit shows for the clicked spot. Back, Reload and
// Inspect Element are already in it.
unsafe extern "C-unwind" fn will_open(this: &AnyObject, _: Sel, menu: Obj, event: Obj) {
    let _: () = msg_send![super(this, class!(WKWebView)), willOpenMenu: menu, withEvent: event];
    let line: Obj = msg_send![class!(NSMenuItem), separatorItem];
    send![menu, addItem: line];
    let saved = ADDRESS.with_borrow(|a| rules::bookmarks(&bookmark_file()).contains(a));
    let recording = JOB.with_borrow(|j| j.is_some());
    for (label, tag) in [
        (if saved { "Remove Bookmark" } else { "Bookmark This Page" }, BOOKMARK),
        ("Take Screenshot", SHOT),
        (if recording { "Stop Recording" } else { "Record This Page" }, RECORD),
        ("View Page Source", SOURCE),
    ] {
        if tag == BOOKMARK && private() {
            continue;
        }
        item(menu, label, "", tag);
    }
}
unsafe fn item(menu: Obj, label: &str, key: &str, tag: usize) {
    let i: Obj = msg_send![menu, addItemWithTitle: &*text(label), action: sel!(pressed:), keyEquivalent: &*text(key)];
    send![i, setTarget: TARGET.get()];
    send![i, setTag: tag as isize];
}
unsafe fn submenu(bar: Obj, name: &str) -> Obj {
    let top: Obj = msg_send![class!(NSMenuItem), new];
    let menu: Obj = msg_send![class!(NSMenu), alloc];
    let menu: Obj = msg_send![menu, initWithTitle: &*text(name)];
    send![bar, addItem: top];
    send![top, setSubmenu: menu];
    menu
}
pub unsafe fn menus(bar: Obj) {
    let m = submenu(bar, "Page");
    // Capital letters mean Command and Shift.
    for (label, key, tag) in [
        ("Reopen Closed Tab", "T", REOPEN),
        ("Take Screenshot", "S", SHOT),
        ("Record or Stop Recording", "E", RECORD),
        ("View Page Source", "u", SOURCE),
        ("Full Screen", "F", FULL),
    ] {
        item(m, label, key, tag);
    }
    if !private() {
        item(m, "Bookmark or Remove Bookmark", "d", BOOKMARK);
        MARKS.set(submenu(bar, "Bookmarks"));
        show_bookmarks();
    }
}
fn bookmark_file() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join("Library/Application Support/ViewZero/bookmarks.txt")
}
unsafe fn show_bookmarks() {
    let menu = MARKS.get();
    if menu.is_null() {
        return;
    }
    send![menu, removeAllItems];
    for (i, url) in rules::bookmarks(&bookmark_file()).iter().enumerate() {
        let short: String = url.chars().take(60).collect();
        item(menu, &short, "", OPEN_MARK + i);
    }
}
// Returns false for tags that belong to the main window.
pub unsafe fn tool(tag: usize) -> bool {
    if tag < BOOKMARK {
        return false;
    }
    let w = page();
    let url = ADDRESS.with_borrow(|a| a.clone());
    match tag {
        REOPEN => command(Reopen),
        // Lets a recording finish first.
        QUIT => quit(),
        FULL => send![WIN.get(), toggleFullScreen: NIL],
        AGAIN => command(Reload),
        ACCEPT => {
            if ERROR.get() == Some(rules::INSECURE) && allowed(&url) && !w.is_null() {
                GUARD.with_borrow_mut(|g| g.accept(&url));
                load(w, &url);
            }
        }
        LEAVE => {
            // The page that was open before is still in the view.
            let before = if w.is_null() {
                String::new()
            } else {
                address_of(msg_send![w, URL])
            };
            if allowed(&before) && rules::hostname(&before) != rules::hostname(&url) {
                dispatch(Event::Restore(CURRENT_ID.get(), before));
            } else {
                command(Home);
            }
        }
        _ if tag >= OPEN_MARK => {
            if let Some(url) = rules::bookmarks(&bookmark_file()).get(tag - OPEN_MARK) {
                dispatch(Event::Input(url.clone()));
            }
        }
        _ if w.is_null() => {
            alert("Open a page first.", false);
        }
        BOOKMARK => {
            if !private() && allowed(&url) {
                if rules::bookmark(&bookmark_file(), &url).is_err() {
                    alert("The bookmark could not be saved.", false);
                }
                show_bookmarks();
            }
        }
        SHOT => screenshot(w),
        RECORD => record(),
        SOURCE => {
            let done = RcBlock::new(|html: Obj, _: Obj| show_source(&string(html)));
            send![w, evaluateJavaScript: &*text("document.documentElement.outerHTML"), completionHandler: &*done];
        }
        _ => {}
    }
    true
}
unsafe fn show_source(html: &str) {
    if html.is_empty() {
        alert("The page source is not available.", false);
        return;
    }
    let win: Obj = msg_send![class!(NSWindow), alloc];
    let win: Obj = msg_send![win, initWithContentRect: frame(0., 0., 900., 640.), styleMask: 15usize, backing: 2usize, defer: Bool::NO];
    send![win, setTitle: &*text("Page source")];
    let scroll: Obj = msg_send![class!(NSTextView), scrollableTextView];
    let view: Obj = msg_send![scroll, documentView];
    send![view, setString: &*text(html)];
    send![view, setEditable: Bool::NO];
    let font: Obj = msg_send![class!(NSFont), userFixedPitchFontOfSize: 12f64];
    send![view, setFont: font];
    send![win, setContentView: scroll];
    send![win, center];
    send![win, makeKeyAndOrderFront: NIL];
}

// ---- Screenshots
// Pictures/ViewZero and Movies/ViewZero in this person's home folder.
unsafe fn media_file(video: bool) -> Option<PathBuf> {
    #[link(name = "Foundation", kind = "framework")]
    extern "C-unwind" {
        fn NSSearchPathForDirectoriesInDomains(folder: usize, domain: usize, expand: Bool) -> Obj;
    }
    let list = NSSearchPathForDirectoriesInDomains(if video { 17 } else { 19 }, 1, Bool::YES);
    let first: Obj = msg_send![list, firstObject];
    let folder = string(first);
    if folder.is_empty() {
        return None;
    }
    let folder = PathBuf::from(folder).join("ViewZero");
    std::fs::create_dir_all(&folder).ok()?;
    let f: Obj = msg_send![class!(NSDateFormatter), new];
    let locale: Obj = msg_send![class!(NSLocale), localeWithLocaleIdentifier: &*text("en_US_POSIX")];
    send![f, setLocale: locale];
    send![f, setDateFormat: &*text("yyyy-MM-dd HH-mm-ss")];
    let now: Obj = msg_send![class!(NSDate), date];
    let stamp = string(msg_send![f, stringFromDate: now]);
    release(f);
    Some(rules::unique(folder, &stamp, if video { "mp4" } else { "png" }))
}
unsafe fn screenshot(w: Obj) {
    let done = RcBlock::new(|image: Obj, _: Obj| {
        let saved = (|| {
            if image.is_null() {
                return None;
            }
            let tiff: Obj = msg_send![image, TIFFRepresentation];
            let rep: Obj = msg_send![class!(NSBitmapImageRep), imageRepWithData: tiff];
            if rep.is_null() {
                return None;
            }
            let none: Obj = msg_send![class!(NSDictionary), dictionary];
            let png: Obj = msg_send![rep, representationUsingType: 4usize, properties: none];
            let path = media_file(false)?;
            let ok: Bool = msg_send![png, writeToFile: &*text(&path.to_string_lossy()), atomically: Bool::YES];
            ok.as_bool().then_some(path)
        })();
        match saved {
            Some(p) => alert(&format!("Screenshot saved:\n{}", p.display()), false),
            None => alert("Could not save the screenshot.", false),
        };
    });
    send![w, takeSnapshotWithConfiguration: NIL, completionHandler: &*done];
}

// ---- Recording, with the recorder built into macOS 15 and later
unsafe fn on_main(action: Sel, value: Obj) {
    // Called from Apple's own threads, where the thread-local controller is not available.
    let target = CONTROLLER.load(std::sync::atomic::Ordering::Acquire);
    send![target, performSelectorOnMainThread: action, withObject: value, waitUntilDone: Bool::NO];
}
static CONTROLLER: std::sync::atomic::AtomicPtr<AnyObject> =
    std::sync::atomic::AtomicPtr::new(null_mut());

unsafe fn record() {
    if STARTING.get() {
        return;
    }
    if JOB.with_borrow(|j| j.is_some()) {
        stop();
        return;
    }
    dlopen(
        c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit".as_ptr(),
        1,
    );
    let (Some(content), Some(_)) = (
        AnyClass::get(c"SCShareableContent"),
        AnyClass::get(c"SCRecordingOutput"),
    ) else {
        alert("Recording needs macOS 15 or later.", false);
        return;
    };
    STARTING.set(true);
    let done = RcBlock::new(|found: Obj, _: Obj| on_main(sel!(recordWindow:), found));
    send![content, getShareableContentExcludingDesktopWindows: Bool::YES, onScreenWindowsOnly: Bool::YES, completionHandler: &*done];
}
unsafe extern "C-unwind" fn record_window(_: &AnyObject, _: Sel, found: Obj) {
    let started = start_recording(found);
    STARTING.set(false);
    if !started {
        alert("Recording could not start. Allow ViewZero under System Settings, Privacy & Security, Screen & System Audio Recording, then try again.", false);
    }
}
unsafe fn start_recording(found: Obj) -> bool {
    let w = page();
    if found.is_null() || w.is_null() {
        return false;
    }
    let number: isize = msg_send![WIN.get(), windowNumber];
    let windows: Obj = msg_send![found, windows];
    let count: usize = msg_send![windows, count];
    let mut target = NIL;
    for i in 0..count {
        let one: Obj = msg_send![windows, objectAtIndex: i];
        let id: u32 = msg_send![one, windowID];
        if id as isize == number {
            target = one;
        }
    }
    let (Some(filter), Some(config), Some(stream), Some(setup), Some(output)) = (
        AnyClass::get(c"SCContentFilter"),
        AnyClass::get(c"SCStreamConfiguration"),
        AnyClass::get(c"SCStream"),
        AnyClass::get(c"SCRecordingOutputConfiguration"),
        AnyClass::get(c"SCRecordingOutput"),
    ) else {
        return false;
    };
    if target.is_null() {
        return false;
    }
    let Some(path) = media_file(true) else {
        return false;
    };
    let filter: Obj = msg_send![filter, alloc];
    let filter: Obj = msg_send![filter, initWithDesktopIndependentWindow: target];
    let config: Obj = msg_send![config, new];
    // Only the page: skip the title bar and toolbar. This rectangle starts at the top left.
    let whole: NSRect = msg_send![WIN.get(), frame];
    let part = area();
    let scale: f64 = msg_send![WIN.get(), backingScaleFactor];
    let scale = scale.min(1920. / part.size.width.max(1.));
    let even = |v: f64| ((v * scale) as usize).max(128) & !1;
    send![config, setSourceRect: frame(0., whole.size.height - part.size.height, part.size.width, part.size.height)];
    send![config, setWidth: even(part.size.width)];
    send![config, setHeight: even(part.size.height)];
    send![config, setCapturesAudio: Bool::YES];
    let stream: Obj = msg_send![stream, alloc];
    let stream: Obj = msg_send![stream, initWithFilter: filter, configuration: config, delegate: NIL];
    let setup: Obj = msg_send![setup, new];
    let file: Obj = msg_send![class!(NSURL), fileURLWithPath: &*text(&path.to_string_lossy())];
    send![setup, setOutputURL: file];
    send![setup, setOutputFileType: &*text("public.mpeg-4")];
    let output: Obj = msg_send![output, alloc];
    let output: Obj = msg_send![output, initWithConfiguration: setup, delegate: TARGET.get()];
    release(filter);
    release(config);
    release(setup);
    let added: Bool = msg_send![stream, addRecordingOutput: output, error: null_mut::<Obj>()];
    if !added.as_bool() {
        release(output);
        release(stream);
        return false;
    }
    JOB.set(Some(Recorder {
        stream,
        output,
        path,
    }));
    let done = RcBlock::new(|error: Obj| {
        if !error.is_null() {
            on_main(sel!(recordEnded:), error);
        }
    });
    send![stream, startCaptureWithCompletionHandler: &*done];
    true
}
unsafe fn stop() {
    let stream = JOB.with_borrow(|j| j.as_ref().map_or(NIL, |r| r.stream));
    if !stream.is_null() {
        let done = RcBlock::new(|error: Obj| {
            if !error.is_null() {
                on_main(sel!(recordEnded:), error);
            }
        });
        send![stream, stopCaptureWithCompletionHandler: &*done];
    }
}
unsafe extern "C-unwind" fn output_done(_: &AnyObject, _: Sel, _: Obj) {
    on_main(sel!(recordEnded:), NIL);
}
unsafe extern "C-unwind" fn output_failed(_: &AnyObject, _: Sel, _: Obj, error: Obj) {
    on_main(sel!(recordEnded:), error);
}
// `error` is empty when the file was finished.
unsafe extern "C-unwind" fn record_ended(_: &AnyObject, _: Sel, error: Obj) {
    let Some(r) = JOB.take() else { return };
    release(r.output);
    release(r.stream);
    let good = error.is_null() && r.path.exists();
    if !good {
        let _ = std::fs::remove_file(&r.path);
    }
    if LEAVING.get() {
        quit();
    } else if good {
        alert(&format!("Recording saved:\n{}", r.path.display()), false);
    } else {
        alert("The recording could not be saved. Check that ViewZero may record the screen in System Settings, Privacy & Security.", false);
    }
}
// Returns true while a recording is still being written. Quitting continues afterwards.
pub fn finishing() -> bool {
    if JOB.with_borrow(|j| j.is_none()) || LEAVING.replace(true) {
        return false;
    }
    unsafe { stop() };
    true
}

// ---- Wiring
pub unsafe fn methods(b: &mut ClassBuilder) {
    b.add_method(
        sel!(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:),
        open_popup as unsafe extern "C-unwind" fn(_, _, _, _, _, _) -> _,
    );
    b.add_method(
        sel!(webViewDidClose:),
        page_closed as unsafe extern "C-unwind" fn(_, _, _),
    );
    b.add_method(
        sel!(webView:didStartProvisionalNavigation:),
        started as unsafe extern "C-unwind" fn(_, _, _, _),
    );
    for s in [
        sel!(webView:didFailProvisionalNavigation:withError:),
        sel!(webView:didFailNavigation:withError:),
    ] {
        b.add_method(s, failed as unsafe extern "C-unwind" fn(_, _, _, _, _));
    }
    b.add_method(
        sel!(webViewWebContentProcessDidTerminate:),
        crashed as unsafe extern "C-unwind" fn(_, _, _),
    );
    b.add_method(
        sel!(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:),
        media as unsafe extern "C-unwind" fn(_, _, _, _, _, _, _),
    );
    b.add_method(
        sel!(recordWindow:),
        record_window as unsafe extern "C-unwind" fn(_, _, _),
    );
    b.add_method(
        sel!(recordEnded:),
        record_ended as unsafe extern "C-unwind" fn(_, _, _),
    );
    b.add_method(
        sel!(recordingOutputDidFinishRecording:),
        output_done as unsafe extern "C-unwind" fn(_, _, _),
    );
    b.add_method(
        sel!(recordingOutput:didFailWithError:),
        output_failed as unsafe extern "C-unwind" fn(_, _, _, _),
    );
}
pub unsafe fn ready() {
    CONTROLLER.store(TARGET.get(), std::sync::atomic::Ordering::Release);
    let mut b = ClassBuilder::new(c"ViewZeroPage", class!(WKWebView)).unwrap();
    b.add_method(
        sel!(willOpenMenu:withEvent:),
        will_open as unsafe extern "C-unwind" fn(_, _, _, _),
    );
    b.register();
}
pub unsafe fn install(w: Obj, id: u64) {
    IDS.with_borrow_mut(|m| m.insert(w as usize, id));
    send![w, setUIDelegate: TARGET.get()];
    let cfg: Obj = msg_send![w, configuration];
    let prefs: Obj = msg_send![cfg, preferences];
    let yes: Obj = msg_send![class!(NSNumber), numberWithBool: Bool::YES];
    // Adds Inspect Element, which includes the console, to the right-click menu.
    send![prefs, setValue: yes, forKey: &*text("developerExtrasEnabled")];
    let can: Bool = msg_send![prefs, respondsToSelector: sel!(setElementFullscreenEnabled:)];
    if can.as_bool() {
        send![prefs, setElementFullscreenEnabled: Bool::YES];
    }
}
// The home screen doubles as the error page.
pub unsafe fn error_page(start: Obj) {
    let hint: Obj = msg_send![class!(NSTextField), wrappingLabelWithString: &*text("")];
    send![hint, setAlignment: CENTER];
    send![hint, setFrame: frame(140., 370., 800., 60.)];
    add(start, hint, 10);
    HINT.set(hint);
    let mut buttons = [NIL; 3];
    for (n, (label, tag, x)) in [
        ("Try again", AGAIN, 470.),
        ("Go back", LEAVE, 390.),
        ("Continue anyway", ACCEPT, 540.),
    ]
    .into_iter()
    .enumerate()
    {
        let b: Obj = msg_send![class!(NSButton), buttonWithTitle: &*text(label), target: TARGET.get(), action: sel!(pressed:)];
        send![b, setFrame: frame(x, 320., 140., 36.)];
        send![b, setTag: tag as isize];
        add(start, b, 13);
        buttons[n] = b;
    }
    BUTTONS.set(buttons);
}
pub fn link(b: Obj) {
    LINKBAR.with_borrow_mut(|l| l.push(b));
}
// Returns the headline to show.
pub unsafe fn show(t: &Tab) -> Option<&'static str> {
    CURRENT.set(t.view.as_ref().map_or(NIL, |v| v.0));
    CURRENT_ID.set(t.generation);
    ADDRESS.with_borrow_mut(|a| a.clone_from(&t.url));
    ERROR.set(t.error);
    let (title, hint) = match t.error {
        Some(e) => {
            let (title, hint) = e.split_once('\n').unwrap_or((e, ""));
            (Some(title), hint)
        }
        None => (None, ""),
    };
    send![HINT.get(), setStringValue: &*text(hint)];
    let warn = t.error == Some(rules::INSECURE);
    let [again, back, go] = BUTTONS.get();
    send![again, setHidden: Bool::new(t.error.is_none() || warn)];
    send![back, setHidden: Bool::new(!warn)];
    send![go, setHidden: Bool::new(!warn)];
    LINKBAR.with_borrow(|l| {
        for b in l {
            send![*b, setHidden: Bool::new(t.error.is_some())];
        }
    });
    title
}
