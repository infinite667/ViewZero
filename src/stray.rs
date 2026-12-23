// The engine opens some pages in a bare window of its own, such as the page that an extension
// shows after it was removed. No event tells about them, so this watches for the window, asks
// the engine which page is in it, and opens that page in a tab instead.
use super::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::*;
const TICK: usize = 15;
const TRIES: u32 = 12;
thread_local! {
    static HOOK: Cell<(u32, HWINEVENTHOOK)> = const { Cell::new((0, null_mut())) };
    // The windows whose page is not known yet, and how often this looked.
    static WAIT: RefCell<Vec<(HWND, u32)>> = const { RefCell::new(vec![]) };
}
pub fn watch(page: &ICoreWebView2) {
    let mut engine = 0;
    if unsafe { page.BrowserProcessId(&mut engine) }.is_err() || HOOK.get().0 == engine {
        return;
    }
    unsafe {
        let old = HOOK.get().1;
        if !old.is_null() {
            UnhookWinEvent(old);
        }
        let hook = SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            null_mut(),
            Some(event),
            engine,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        HOOK.set((engine, hook));
    }
}
unsafe fn name(win: HWND, class: bool) -> String {
    let mut b = [0u16; 128];
    let n = if class {
        GetClassNameW(win, b.as_mut_ptr(), 128)
    } else {
        GetWindowTextW(win, b.as_mut_ptr(), 128)
    };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
unsafe extern "system" fn event(_: HWINEVENTHOOK, _: u32, win: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != 0 || win.is_null() || GetAncestor(win, GA_ROOT) != win {
        return;
    }
    let style = GetWindowLongPtrW(win, GWL_STYLE) as u32;
    let more = GetWindowLongPtrW(win, GWL_EXSTYLE) as u32;
    // A question belongs to a window, and a video in the corner stays on top.
    if style & WS_CAPTION != WS_CAPTION
        || more & WS_EX_TOPMOST != 0
        || !GetWindow(win, GW_OWNER).is_null()
        || dock::expected()
        || name(win, true) != "Chrome_WidgetWin_1"
        || name(win, false).starts_with("DevTools")
        || WAIT.with_borrow(|w| w.iter().any(|x| x.0 == win))
    {
        return;
    }
    // Several windows of ViewZero share one engine. The first one to see it takes it, and the
    // name stays taken for as long as this one runs.
    let lock = CreateMutexW(null(), 0, wide(&format!("Local\\ViewZeroStray{:x}", win as usize)).as_ptr());
    if lock.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
        if !lock.is_null() {
            CloseHandle(lock);
        }
        return;
    }
    ShowWindowAsync(win, SW_HIDE);
    WAIT.with_borrow_mut(|w| w.push((win, 0)));
    // Kept until it is settled, which takes two seconds at most.
    SetPropW(hwnd(), wide(&format!("stray{:x}", win as usize)).as_ptr(), lock);
    SetTimer(hwnd(), TICK, 160, Some(tick));
}
unsafe extern "system" fn tick(main: HWND, _: u32, id: usize, _: u32) {
    let list = WAIT.with_borrow_mut(|w| {
        w.iter_mut().for_each(|x| x.1 += 1);
        w.clone()
    });
    for (win, tries) in list {
        if IsWindow(win) == 0 {
            settle(win);
        } else if tries > TRIES {
            // Not a page for a tab, so the person gets the window after all.
            settle(win);
            ShowWindowAsync(win, SW_SHOWNOACTIVATE);
        } else if let Some(page) = extension::any_page() {
            look(page, win);
        }
    }
    if WAIT.with_borrow(|w| w.is_empty()) {
        KillTimer(main, id);
    }
}
// True when it was still open.
fn settle(win: HWND) -> bool {
    unsafe {
        let lock = RemovePropW(hwnd(), wide(&format!("stray{:x}", win as usize)).as_ptr());
        if !lock.is_null() {
            CloseHandle(lock);
        }
    }
    WAIT.with_borrow_mut(|w| {
        let n = w.len();
        w.retain(|x| x.0 != win);
        w.len() < n
    })
}
// Signing in for an extension only works in the window that the extension waits for.
fn fits(url: &str) -> bool {
    crate::browser::allowed(url) && !url.contains("chromiumapp.org")
}
fn look(page: ICoreWebView2, win: HWND) {
    let ask = page.clone();
    login::call(&page, "Target.getTargets", serde_json::json!({}), move |all| {
        for t in all["targetInfos"].as_array().into_iter().flatten() {
            let (Some(id), Some(url)) = (t["targetId"].as_str(), t["url"].as_str()) else { continue };
            if t["type"] != "page" || !fits(url) {
                continue;
            }
            let url = url.to_owned();
            let close = ask.clone();
            let target = serde_json::json!({ "targetId": id });
            let same = target.clone();
            login::call(&ask, "Browser.getWindowForTarget", target, move |found| {
                if matches(win, &found["bounds"]) && settle(win) {
                    post(Event::Open(url));
                    login::call(&close, "Target.closeTarget", same, |_| {});
                    unsafe { PostMessageW(win, WM_CLOSE, 0, 0) };
                }
            });
        }
    });
}
fn matches(win: HWND, bounds: &serde_json::Value) -> bool {
    let mut r = RECT::default();
    let dpi = unsafe {
        GetWindowRect(win, &mut r);
        windows_sys::Win32::UI::HiDpi::GetDpiForWindow(win).max(96) as f64
    };
    near(bounds, [r.left, r.top, r.right - r.left, r.bottom - r.top], dpi / 96.)
}
fn near(bounds: &serde_json::Value, real: [i32; 4], scale: f64) -> bool {
    // The place of a window on another screen is counted differently, but its size is not.
    ["left", "top", "width", "height"].iter().zip(real).skip(if scale == 1. { 0 } else { 2 }).all(|(k, n)| {
        bounds[k].as_f64().is_some_and(|b| (b * scale - n as f64).abs() < 20.)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_window_of_a_page() {
        let b = serde_json::json!({"left": 10, "top": 0, "width": 977, "height": 1032});
        assert!(near(&b, [3, 0, 991, 1039], 1.));
        assert!(!near(&b, [60, 126, 1100, 474], 1.));
        assert!(near(&b, [500, 90, 1466, 1548], 1.5));
        assert!(!near(&serde_json::Value::Null, [0; 4], 1.));
        assert!(fits("https://darkreader.org/goodluck/"));
        assert!(!fits("chrome-extension://abc/options.html") && !fits("about:blank"));
        assert!(!fits("https://a.com/auth?redirect_uri=https%3A%2F%2Fabc.chromiumapp.org%2F"));
    }
}
