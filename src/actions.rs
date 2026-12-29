use super::*;
use std::time::Instant;
use windows_sys::Win32::UI::{Controls::Dialogs::*, Shell::SHCreateStreamOnFileEx};

pub fn alert(s: &str) {
    question::tell(s);
}
pub use question::{ask, Kind};
pub fn active() -> Option<ICoreWebView2Controller> {
    SCREEN.with_borrow(|s| s.controller.clone())
}
pub fn page() -> Option<ICoreWebView2> {
    unsafe { active()?.CoreWebView2().ok() }
}
pub fn address() -> String {
    SCREEN.with_borrow(|s| s.url.clone())
}
pub fn zoom(change: i32) -> i32 {
    let mut z = 1.;
    if let Some(c) = active() {
        unsafe {
            let _ = c.ZoomFactor(&mut z);
            if change != 0 {
                z = if change == 1000 {
                    1.
                } else {
                    (z + change as f64 / 100.).clamp(0.3, 4.)
                };
                let _ = c.SetZoomFactor(z);
            }
        }
    }
    (z * 100.).round() as i32
}
pub fn print() {
    let ok = page().is_some_and(|p| unsafe {
        p.cast::<ICoreWebView2_16>()
            .and_then(|web| web.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER))
            .is_ok()
    });
    if !ok {
        alert("Open a web page before printing.")
    }
}
// Screenshots go to Pictures\ViewZero and recordings to Videos\ViewZero. Windows reports where
// this person keeps those folders, so a moved or synced folder works too.
pub fn media_file(video: bool) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::{
        System::{Com::CoTaskMemFree, SystemInformation::GetLocalTime},
        UI::Shell::{FOLDERID_Pictures, FOLDERID_Videos, SHGetKnownFolderPath},
    };
    let id = if video { FOLDERID_Videos } else { FOLDERID_Pictures };
    let (folder, stamp) = unsafe {
        let mut p = null_mut();
        // 0x8000: create the folder if this account has none yet.
        let found = SHGetKnownFolderPath(&id, 0x8000, null_mut(), &mut p) >= 0;
        let folder = found.then(|| PWSTR(p).to_string().ok()).flatten();
        CoTaskMemFree(p.cast());
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        (
            std::path::PathBuf::from(folder?).join("ViewZero"),
            format!(
                "{}-{:02}-{:02} {:02}-{:02}-{:02}",
                t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
            ),
        )
    };
    std::fs::create_dir_all(&folder).ok()?;
    Some(crate::rules::unique(folder, &stamp, if video { "mp4" } else { "png" }))
}
unsafe fn save_as(name: &str, png: bool) -> Option<String> {
    #[cfg(test)]
    if !png {
        return Some(test_download().to_string_lossy().into_owned());
    }
    let mut path = wide(name);
    path.resize(32768, 0);
    let filter = wide(if png {
        "PNG image\0*.png\0"
    } else {
        "All files\0*.*\0"
    });
    let ext = wide("png");
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrDefExt: if png { ext.as_ptr() } else { null() },
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    if GetSaveFileNameW(&mut dialog) == 0 {
        return None;
    }
    let s = String::from_utf16(&path[..path.iter().position(|b| *b == 0)?]).ok()?;
    Some(s)
}
#[cfg(test)]
pub fn test_download() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("viewzero-download-test-{}.txt", std::process::id()))
}
pub unsafe fn capture(web: &ICoreWebView2, path: &str) -> WinResult<()> {
    let mut stream = null_mut();
    windows::core::HRESULT(SHCreateStreamOnFileEx(
        wide(path).as_ptr(),
        0x1011,
        0,
        1,
        null_mut(),
        &mut stream,
    ))
    .ok()?;
    let s = IStream::from_raw(stream);
    let keep = s.clone();
    web.CapturePreview(
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
        &s,
        &CapturePreviewCompletedHandler::create(Box::new(move |ok| {
            drop(keep);
            PostMessageW(hwnd(), WM_APP + 3, if ok.is_ok() { 2 } else { 0 }, 0);
            Ok(())
        })),
    )
}
pub fn screenshot() {
    let Some(web) = page() else {
        alert("Open a page to take a screenshot.");
        return;
    };
    unsafe {
        let Some(path) = media_file(false) else {
            alert("Could not create the ViewZero folder in Pictures.");
            return;
        };
        if capture(&web, &path.to_string_lossy()).is_err() {
            alert("Could not save the screenshot.")
        }
    }
}
struct Transfer {
    tab: u64,
    op: ICoreWebView2DownloadOperation,
    at: Instant,
    bytes: i64,
    rate: f64,
}
pub struct Progress {
    pub index: usize,
    pub file: String,
    pub detail: String,
    pub percent: i32,
    pub button: &'static str,
}
thread_local! {
    static JOBS:RefCell<Vec<Transfer>>=const{RefCell::new(vec![])};
    static DONE:RefCell<Vec<String>>=const{RefCell::new(vec![])};
    // A file finished that the person has not looked at yet.
    pub static FRESH:Cell<bool>=const{Cell::new(false)};
    static SAVE:RefCell<Vec<(ICoreWebView2DownloadStartingEventArgs,ICoreWebView2Deferral,u64)>>=const{RefCell::new(vec![])};
    // Tabs whose download waits for the person to choose a place.
    static ASKING:RefCell<Vec<u64>>=const{RefCell::new(vec![])};
    // Pages of closed tabs that still download something.
    static PARKED:RefCell<Vec<(u64,ICoreWebView2Controller)>>=const{RefCell::new(vec![])};
}
pub unsafe fn install(w: &ICoreWebView2_18, tab: u64) -> WinResult<()> {
    let mut token = 0;
    w.add_DownloadStarting(
        &DownloadStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(a) = args {
                // ViewZero shows downloads itself, so the list of the engine stays away.
                a.SetHandled(true)?;
                let def = a.GetDeferral()?;
                SAVE.with_borrow_mut(|q| q.push((a, def, tab)));
                PostMessageW(hwnd(), WM_APP + 2, 0, 0);
            }
            Ok(())
        })),
        &mut token,
    )?;
    // The engine opens its own empty list when a tab that began a download closes.
    let list = w.cast::<ICoreWebView2_9>()?;
    list.SetDefaultDownloadDialogMargin(windows::Win32::Foundation::POINT { x: 30_000, y: 30_000 })?;
    list.add_IsDefaultDownloadDialogOpenChanged(
        &IsDefaultDownloadDialogOpenChangedEventHandler::create(Box::new(|w, _| {
            if let Some(w) = w {
                let w = w.cast::<ICoreWebView2_9>()?;
                let mut open = windows::core::BOOL::default();
                w.IsDefaultDownloadDialogOpen(&mut open)?;
                if open.as_bool() {
                    w.CloseDefaultDownloadDialog()?;
                }
            }
            Ok(())
        })),
        &mut token,
    )
}
// The engine loses touch with a download when its page is closed: the file arrives, but nobody
// hears of it and the buttons do nothing. Many links open a tab only for the download.
fn holds(tab: u64) -> bool {
    SAVE.with_borrow(|q| q.iter().any(|s| s.2 == tab))
        || ASKING.with_borrow(|q| q.contains(&tab))
        || JOBS.with_borrow(|q| q.iter().any(|j| j.tab == tab))
}
// Closes the page of a tab, or keeps it out of sight and silent until its downloads are done.
pub fn close(tab: u64, page: &ICoreWebView2Controller) {
    unsafe {
        if !holds(tab) {
            let _ = page.Close();
            return;
        }
        let _ = page.SetIsVisible(false);
        if let Ok(w) = page.CoreWebView2() {
            let _ = w.Settings().and_then(|s| s.SetAreDefaultScriptDialogsEnabled(false));
            let _ = w.cast::<ICoreWebView2_8>().and_then(|w| w.SetIsMuted(true));
            let _ = w.Navigate(windows::core::w!("about:blank"));
        }
    }
    PARKED.with_borrow_mut(|p| p.push((tab, page.clone())));
}
fn release(all: bool) {
    let done: Vec<_> = PARKED.with_borrow_mut(|p| p.extract_if(.., |(tab, _)| all || !holds(*tab)).collect());
    for (_, page) in done {
        let _ = unsafe { page.Close() };
    }
}
pub fn shutdown() {
    release(true);
}
unsafe fn path(op: &ICoreWebView2DownloadOperation) -> String {
    let mut p = PWSTR::null();
    let _ = op.ResultFilePath(&mut p);
    take_pwstr(p)
}
unsafe fn start(a: &ICoreWebView2DownloadStartingEventArgs, tab: u64) -> WinResult<bool> {
    let op = a.DownloadOperation()?;
    let mut p = PWSTR::null();
    a.ResultFilePath(&mut p)?;
    let proposed = take_pwstr(p);
    // A torrent file gets its own question when it is here.
    let torrent = proposed.to_ascii_lowercase().ends_with(".torrent");
    if !torrent && (private() || store::pref("confirm")) {
        let name = std::path::Path::new(&proposed)
            .file_name()
            .and_then(|p| p.to_str())
            .unwrap_or("download");
        let Some(dest) = save_as(name, false) else {
            return Ok(false);
        };
        a.SetResultFilePath(PCWSTR(wide(&dest).as_ptr()))?;
    }
    let mut token = 0;
    op.add_StateChanged(
        &StateChangedEventHandler::create(Box::new(|sender, _| {
            if let Some(job) = sender {
                let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                job.State(&mut state)?;
                if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                    PostMessageW(hwnd(), WM_APP + 4, 0, 0);
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    JOBS.with_borrow_mut(|q| {
        q.push(Transfer {
            tab,
            op,
            at: Instant::now(),
            bytes: 0,
            rate: 0.,
        })
    });
    Ok(true)
}
pub unsafe fn process() {
    let new = SAVE.take();
    ASKING.with_borrow_mut(|q| q.extend(new.iter().map(|n| n.2)));
    for (a, d, tab) in new {
        if !start(&a, tab).unwrap_or(false) {
            let _ = a.SetCancel(true);
        }
        let _ = d.Complete();
        ASKING.with_borrow_mut(|q| q.iter().position(|t| *t == tab).map(|i| q.remove(i)));
    }
    SetTimer(hwnd(), TICK, 400, None);
    redraw();
}
pub fn finished(file: String) {
    store::record("downloads", &file);
    FRESH.set(true);
    DONE.with_borrow_mut(|d| {
        d.retain(|f| *f != file);
        d.insert(0, file);
        d.truncate(50);
    });
}
pub const TICK: usize = 73;
// Runs while something downloads. A small file can be complete before anyone listens, for example
// while the person still chooses a folder, so this asks instead of waiting for the news.
pub fn trim() {
    let mut ended = vec![];
    let left = JOBS.with_borrow_mut(|q| {
        q.retain(|j| unsafe {
            let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
            if j.op.State(&mut s).is_err() {
                return false;
            }
            if s == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                ended.push(path(&j.op));
                return false;
            }
            let mut resume = windows::core::BOOL::default();
            let _ = j.op.CanResume(&mut resume);
            s == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS || resume.as_bool()
        });
        q.len()
    });
    if left == 0 {
        unsafe { KillTimer(hwnd(), TICK) };
    }
    release(false);
    for file in ended {
        finished(file.clone());
        if file.to_ascii_lowercase().ends_with(".torrent") {
            torrent::offer(&file);
        }
    }
    redraw()
}
// Finished files, newest first. A private window forgets them when it closes.
pub fn recent() -> Vec<Vec<String>> {
    if private() {
        let row = |f: &String| vec!["0".into(), f.clone(), String::new(), String::new()];
        return DONE.with_borrow(|d| d.iter().map(row).collect());
    }
    let mut rows = store::rows("downloads");
    rows.truncate(50);
    rows
}
pub fn count() -> usize {
    JOBS.with_borrow(|q| q.len()) + crate::grab::rows().len()
}
// How far all downloads are together. Without a known size there is no number.
pub fn share() -> Option<Option<i32>> {
    let mut grabbed = crate::grab::rows();
    grabbed.retain(|r| !r.stopped());
    JOBS.with_borrow(|q| {
        if q.is_empty() && grabbed.is_empty() {
            return None;
        }
        if grabbed.iter().any(|r| r.total == 0) {
            return Some(None);
        }
        let mut done: i64 = grabbed.iter().map(|r| r.done as i64).sum();
        let mut total: i64 = grabbed.iter().map(|r| r.total as i64).sum();
        for j in q {
            let (mut d, mut t) = (0i64, 0i64);
            unsafe {
                let _ = j.op.BytesReceived(&mut d);
                let _ = j.op.TotalBytesToReceive(&mut t);
            }
            if t <= 0 {
                return Some(None);
            }
            done += d;
            total += t;
        }
        Some(Some((100. * done as f64 / total as f64).clamp(0., 100.) as i32))
    })
}
pub fn progress() -> Vec<Progress> {
    let mut all = transfers();
    all.extend(crate::grab::rows().into_iter().map(|r| Progress {
        index: grabber::FIRST + r.key as usize,
        detail: r.detail(),
        percent: r.percent(),
        button: r.button(),
        file: r.name,
    }));
    all
}
fn transfers() -> Vec<Progress> {
    JOBS.with_borrow_mut(|q| {
        q.iter_mut()
            .enumerate()
            .map(|(index, j)| unsafe {
                let op = &j.op;
                let (mut done, mut total) = (0i64, 0i64);
                let _ = op.BytesReceived(&mut done);
                let _ = op.TotalBytesToReceive(&mut total);
                let mut resume = windows::core::BOOL::default();
                let _ = op.CanResume(&mut resume);
                let elapsed = j.at.elapsed().as_secs_f64();
                if elapsed > 0.45 {
                    j.rate = (done - j.bytes).max(0) as f64 / elapsed;
                    j.bytes = done;
                    j.at = Instant::now();
                }
                let percent = if total > 0 {
                    (100. * done as f64 / total as f64).clamp(0., 100.) as i32
                } else {
                    0
                };
                let eta = if j.rate > 0. && total > done {
                    format!("  ·  {:.0} s left", (total - done) as f64 / j.rate)
                } else {
                    String::new()
                };
                let detail = if resume.as_bool() {
                    "Paused".into()
                } else {
                    let part = if total > 0 { format!("{percent}%  ·  ") } else { String::new() };
                    format!(
                        "{part}{:.1} MB  ·  {:.2} MB/s{}",
                        done as f64 / 1e6,
                        j.rate / 1e6,
                        eta
                    )
                };
                let file = path(op)
                    .rsplit('\\')
                    .next()
                    .unwrap_or("Download")
                    .to_owned();
                Progress {
                    index,
                    file,
                    detail,
                    percent,
                    button: if resume.as_bool() { "Resume" } else { "Pause" },
                }
            })
            .collect()
    })
}
pub fn control(i: usize, cancel: bool) {
    if let Some(key) = i.checked_sub(grabber::FIRST) {
        return if cancel { crate::grab::cancel(key as u64) } else { crate::grab::press(key as u64) };
    }
    if let Some(op) = JOBS.with_borrow(|q| q.get(i).map(|j| j.op.clone())) {
        unsafe {
            let mut can = windows::core::BOOL::default();
            let _ = op.CanResume(&mut can);
            if cancel {
                let _ = op.Cancel();
                let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
                // It leaves the list at once, unless it was complete already.
                if op.State(&mut s).is_err() || s != COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                    JOBS.with_borrow_mut(|q| q.retain(|j| j.op != op));
                }
                return trim();
            }
            let _ = if can.as_bool() {
                op.Resume()
            } else {
                op.Pause()
            };
        }
    }
}
pub fn busy() -> bool {
    torrent::active() || crate::grab::busy() || JOBS.with_borrow(|q| !q.is_empty())
}
thread_local! {
    pub static MEMORY:Cell<usize>=const{Cell::new(0)};
    static MINUTE:Cell<u16>=const{Cell::new(90)};
}
pub fn time() -> SYSTEMTIME {
    let mut t = SYSTEMTIME::default();
    unsafe {
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
    }
    t
}
pub unsafe fn metrics() {
    use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};
    unsafe fn memory(h: HANDLE) -> usize {
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        K32GetProcessMemoryInfo(
            h,
            (&mut m as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            std::mem::size_of_val(&m) as u32,
        );
        m.PrivateUsage
    }
    if IsIconic(hwnd()) != 0 {
        return;
    }
    let mut total = memory(GetCurrentProcess());
    if let Some(env) = ENV.with_borrow(Clone::clone) {
        if let Ok(info) = env
            .cast::<ICoreWebView2Environment8>()
            .and_then(|e| e.GetProcessInfos())
        {
            let mut n = 0;
            let _ = info.Count(&mut n);
            for i in 0..n {
                let mut pid = 0;
                if info
                    .GetValueAtIndex(i)
                    .and_then(|p| p.ProcessId(&mut pid))
                    .is_ok()
                {
                    let handle = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                        0,
                        pid as u32,
                    );
                    if !handle.is_null() {
                        total += memory(handle);
                        CloseHandle(handle);
                    }
                }
            }
        }
    }
    let mb = total.div_ceil(1048576);
    let minute = time().wMinute;
    if MEMORY.replace(mb) != mb || MINUTE.replace(minute) != minute {
        redraw();
    }
}
