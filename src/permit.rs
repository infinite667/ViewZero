// What each site may do, what it stores on this PC, and its certificate. Choices are kept in
// ViewZero's own database. Private windows keep theirs in memory.
use super::*;
use windows_sys::Win32::Security::Cryptography::*;
pub const CHANGED: u32 = WM_APP + 18;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choice {
    Default,
    Allow,
    Block,
}
pub struct Kind {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: u16,
    // What happens without a choice.
    pub usual: &'static str,
    // How a question about it is worded. Empty when it is never asked.
    ask: &'static str,
    engine: COREWEBVIEW2_PERMISSION_KIND,
}
const fn kind(
    key: &'static str,
    label: &'static str,
    icon: u16,
    usual: &'static str,
    ask: &'static str,
    engine: COREWEBVIEW2_PERMISSION_KIND,
) -> Kind {
    Kind { key, label, icon, usual, ask, engine }
}
const NONE: COREWEBVIEW2_PERMISSION_KIND = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
// The engine reports these two, but its public list has no names for them yet.
const NEARBY: COREWEBVIEW2_PERMISSION_KIND = COREWEBVIEW2_PERMISSION_KIND(14);
const THIS_PC: COREWEBVIEW2_PERMISSION_KIND = COREWEBVIEW2_PERMISSION_KIND(15);
pub const KINDS: [Kind; 18] = [
    kind("location", "Location", 0xe707, "Ask", "know your location", COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION),
    kind("camera", "Camera", 0xe722, "Ask", "use your camera", COREWEBVIEW2_PERMISSION_KIND_CAMERA),
    kind("microphone", "Microphone", 0xe720, "Ask", "use your microphone", COREWEBVIEW2_PERMISSION_KIND_MICROPHONE),
    kind("clipboard", "Clipboard", 0xe77f, "Ask", "read your clipboard", COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ),
    kind("downloads", "Automatic downloads", 0xe896, "Ask", "download several files", COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS),
    kind("files", "File editing", 0xe70f, "Ask", "open and change files that you choose", COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE),
    kind("windows", "Window management", 0xe78b, "Ask", "manage windows on all your screens", COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT),
    kind("midi", "MIDI devices", 0xe8d6, "Ask", "control your MIDI devices", COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES),
    kind("pc", "Programs on this PC", 0xe977, "Ask", "connect to programs on this PC", THIS_PC),
    kind("network", "Local network", 0xe968, "Ask", "connect to devices on your network, such as your router", NEARBY),
    kind("fonts", "Fonts", 0xe8d2, "Ask", "see the fonts on your PC", COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS),
    kind("notifications", "Notifications", 0xea8f, "Block", "", COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS),
    kind("sensors", "Motion sensors", 0xe957, "Block", "", COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS),
    kind("autoplay", "Autoplay", 0xe768, "Block", "", COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY),
    kind("javascript", "JavaScript", 0xe943, "Allow", "", NONE),
    kind("images", "Images", 0xeb9f, "Allow", "", NONE),
    kind("sound", "Sound", 0xe767, "Allow", "", NONE),
    kind("popups", "Pop-ups", 0xe8a7, "Automatic", "", NONE),
];
#[derive(Clone, Default)]
pub struct Usage {
    pub cookies: Option<u32>,
    pub bytes: Option<u64>,
}
#[derive(Default)]
struct State {
    // The site whose settings are open.
    site: Option<String>,
    usage: Usage,
    certificate: Option<Vec<(&'static str, String)>>,
}
thread_local! {static STATE: RefCell<State> = RefCell::default();}

// The scheme, host and port that a choice belongs to.
pub fn site(url: &str) -> Option<String> {
    if !allowed(url) {
        return None;
    }
    Some(url::Url::parse(url).ok()?.origin().ascii_serialization())
}
pub fn name(site: &str) -> &str {
    site.split_once("://").map_or(site, |s| s.1)
}
pub fn choice(site: &str, key: &str) -> Choice {
    match store::permission(site, key) {
        Some(1) => Choice::Allow,
        Some(_) => Choice::Block,
        None => Choice::Default,
    }
}
pub fn blocked(url: &str, key: &str) -> bool {
    site(url).is_some_and(|s| choice(&s, key) == Choice::Block)
}
pub fn choose(site: &str, key: &str, c: Choice) {
    store::permit(site, key, match c {
        Choice::Default => None,
        Choice::Allow => Some(true),
        Choice::Block => Some(false),
    });
    if key == "sound" {
        crate::browser::sound();
    }
}
// None: ask the person.
pub fn answer(site: &str, engine: COREWEBVIEW2_PERMISSION_KIND) -> Option<bool> {
    let Some(k) = KINDS.iter().find(|k| k.engine == engine && engine != NONE) else {
        return Some(false);
    };
    match choice(site, k.key) {
        Choice::Allow => Some(true),
        Choice::Block => Some(false),
        Choice::Default if k.usual == "Ask" && store::pref("ask") => None,
        Choice::Default => Some(k.usual == "Allow"),
    }
}
pub fn question(engine: COREWEBVIEW2_PERMISSION_KIND) -> Option<(&'static str, &'static str)> {
    KINDS.iter().find(|k| k.engine == engine && !k.ask.is_empty()).map(|k| (k.key, k.ask))
}

// ---- The site that the settings show
pub fn open(site: Option<String>) {
    STATE.with_borrow_mut(|s| {
        s.site = site;
        s.usage = Usage::default();
    });
    measure();
}
pub fn current() -> Option<String> {
    STATE.with_borrow(|s| s.site.clone())
}
pub fn usage() -> Usage {
    STATE.with_borrow(|s| s.usage.clone())
}
fn told() {
    unsafe { PostMessageW(hwnd(), CHANGED, 0, 0) };
}
unsafe fn tools(web: &ICoreWebView2, method: &str, p: serde_json::Value, done: impl FnOnce(serde_json::Value) + 'static) {
    let _ = web.CallDevToolsProtocolMethod(
        PCWSTR(wide(method).as_ptr()),
        PCWSTR(wide(&p.to_string()).as_ptr()),
        &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |ok, text| {
            done(if ok.is_ok() {
                serde_json::from_str(&text).unwrap_or_default()
            } else {
                serde_json::Value::Null
            });
            Ok(())
        })),
    );
}
unsafe fn cookies(
    web: &ICoreWebView2,
    site: &str,
    done: impl FnOnce(&ICoreWebView2CookieManager, Vec<ICoreWebView2Cookie>) + 'static,
) -> WinResult<()> {
    let manager = web.cast::<ICoreWebView2_2>()?.CookieManager()?;
    let keep = manager.clone();
    manager.GetCookies(
        PCWSTR(wide(site).as_ptr()),
        &GetCookiesCompletedHandler::create(Box::new(move |_, list| {
            let mut out = vec![];
            if let Some(list) = list {
                let mut n = 0;
                list.Count(&mut n)?;
                for i in 0..n {
                    out.push(list.GetValueAtIndex(i)?);
                }
            }
            done(&keep, out);
            Ok(())
        })),
    )
}
// Any open page can answer, because all pages of a window share their data.
fn measure() {
    let (Some(site), Some(web)) = (current(), actions::page()) else { return };
    unsafe {
        let target = site.clone();
        let _ = cookies(&web, &site, move |_, list| {
            STATE.with_borrow_mut(|s| {
                if s.site.as_ref() == Some(&target) {
                    s.usage.cookies = Some(list.len() as u32);
                }
            });
            told();
        });
        let target = site.clone();
        tools(&web, "Storage.getUsageAndQuota", serde_json::json!({ "origin": site }), move |v| {
            STATE.with_borrow_mut(|s| {
                if s.site.as_ref() == Some(&target) {
                    s.usage.bytes = v["usage"].as_f64().map(|n| n as u64);
                }
            });
            told();
        });
    }
}
pub fn delete() {
    let (Some(site), Some(web)) = (current(), actions::page()) else { return };
    unsafe {
        let _ = cookies(&web, &site, |manager, list| {
            for c in list {
                let _ = manager.DeleteCookie(&c);
            }
        });
        let p = serde_json::json!({ "origin": site, "storageTypes": "all" });
        tools(&web, "Storage.clearDataForOrigin", p, |_| measure());
    }
}
pub fn size(bytes: u64) -> String {
    match bytes {
        0..=999 => format!("{bytes} bytes"),
        1000..=999_999 => format!("{:.1} KB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

// ---- The certificate
pub fn certificate() -> Option<Vec<(&'static str, String)>> {
    STATE.with_borrow(|s| s.certificate.clone())
}
pub fn read_certificate() {
    STATE.with_borrow_mut(|s| s.certificate = None);
    let Some(web) = actions::page() else { return };
    unsafe {
        // The engine reports the state of the page once when this is switched on.
        let name = windows::core::w!("Security.visibleSecurityStateChanged");
        let Ok(events) = web.GetDevToolsProtocolEventReceiver(name) else { return };
        let mut token = 0;
        let _ = events.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(|_, a| {
                let Some(a) = a else { return Ok(()) };
                let mut text = PWSTR::null();
                a.ParameterObjectAsJson(&mut text)?;
                let v: serde_json::Value = serde_json::from_str(&take_pwstr(text)).unwrap_or_default();
                let rows = describe(&v["visibleSecurityState"]["certificateSecurityState"]);
                STATE.with_borrow_mut(|s| s.certificate = Some(rows));
                Ok(())
            })),
            &mut token,
        );
        let page = web.clone();
        tools(&web, "Security.enable", serde_json::json!({}), move |_| {
            let _ = events.remove_DevToolsProtocolEventReceived(token);
            tools(&page, "Security.disable", serde_json::json!({}), |_| ());
            told();
        });
    }
}
fn decode(text: &str) -> Option<Vec<u8>> {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut size = 0;
    unsafe {
        let run = |out: *mut u8, size: &mut u32| {
            CryptStringToBinaryW(text.as_ptr(), text.len() as u32, CRYPT_STRING_BASE64, out, size, null_mut(), null_mut()) != 0
        };
        if !run(null_mut(), &mut size) {
            return None;
        }
        let mut out = vec![0; size as usize];
        run(out.as_mut_ptr(), &mut size).then_some(out)
    }
}
// Seconds since 1970 as a day.
fn day(seconds: f64) -> String {
    use windows_sys::Win32::{Foundation::FILETIME, System::Time::FileTimeToSystemTime};
    let ticks = (seconds as u64).saturating_add(11_644_473_600).saturating_mul(10_000_000);
    let time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut t = unsafe { std::mem::zeroed() };
    if unsafe { FileTimeToSystemTime(&time, &mut t) } == 0 {
        return "Unknown".into();
    }
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September",
        "October", "November", "December",
    ];
    let month = MONTHS.get((t.wMonth as usize).wrapping_sub(1)).unwrap_or(&"");
    format!("{} {month} {}", t.wDay, t.wYear)
}
fn hash(data: &[u8]) -> String {
    let (mut out, mut n) = ([0u8; 32], 32);
    unsafe {
        CryptHashCertificate(0, 0x800c, 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), &mut n);
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}
fn describe(v: &serde_json::Value) -> Vec<(&'static str, String)> {
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
    let Some(first) = v["certificate"][0].as_str().and_then(decode) else {
        return vec![];
    };
    // Names that contain MLKEM or Kyber resist a quantum computer.
    let group = text("keyExchangeGroup");
    let quantum = ["MLKEM", "KYBER"].iter().any(|n| group.to_uppercase().contains(n));
    vec![
        ("Issued to", text("subjectName")),
        ("Issued by", text("issuer")),
        ("Valid from", day(v["validFrom"].as_f64().unwrap_or_default())),
        ("Valid until", day(v["validTo"].as_f64().unwrap_or_default())),
        ("Connection", format!("{}, {}", text("protocol"), text("cipher").replace('_', "-"))),
        ("Key exchange", if quantum { format!("{group}, post-quantum") } else { group }),
        ("SHA-256", hash(&first)),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choices_win_over_defaults() {
        let s = site("https://Example.com/a?b").unwrap();
        assert_eq!((s.as_str(), name(&s)), ("https://example.com", "example.com"));
        assert_eq!(site("http://example.com:81/").unwrap(), "http://example.com:81");
        assert!(site("about:blank").is_none());
        let camera = COREWEBVIEW2_PERMISSION_KIND_CAMERA;
        assert_eq!(answer(&s, camera), None);
        choose(&s, "camera", Choice::Allow);
        assert_eq!(answer(&s, camera), Some(true));
        assert_eq!(answer("https://other.example", camera), None);
        choose(&s, "camera", Choice::Block);
        assert_eq!(answer(&s, camera), Some(false));
        assert!(blocked("https://example.com/page", "camera"));
        choose(&s, "camera", Choice::Default);
        assert_eq!(answer(&s, camera), None);
        // Never asked, and never given by itself.
        assert_eq!(answer(&s, COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS), Some(false));
        assert_eq!(answer(&s, NONE), Some(false));
        assert_eq!((answer(&s, NEARBY), answer(&s, THIS_PC)), (None, None));
        assert!(question(NONE).is_none() && question(camera).is_some());
    }
    #[test]
    fn reads_base64() {
        assert_eq!(decode("aGVsbG8=").unwrap(), b"hello");
        assert!(hash(b"hello").starts_with("2cf24dba5fb0a30e"));
        assert_eq!(day(1_797_984_000.), "23 December 2026");
        assert_eq!(size(59_400), "59.4 KB");
    }
}
