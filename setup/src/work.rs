// Everything that touches the PC: files, shortcuts, registry and the WebView2 engine.
// All of it belongs to the current user. Nothing here asks for administrator rights.
use std::{
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::null,
};
#[cfg(not(feature = "remover"))]
use std::ptr::null_mut;
use windows::{
    core::{Interface, GUID, HSTRING},
    Win32::{
        System::Com::{CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER},
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW,
            SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
        },
    },
};
use windows_sys::Win32::{
    Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH},
    System::Registry::*,
    UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ViewZero";
const CLIENT: &str = r"Software\Clients\StartMenuInternet\ViewZero";
const HANDLER: &str = r"Software\Classes\ViewZeroURL";
// Files on this PC, such as a page or a PDF, open with this.
const FILE: &str = r"Software\Classes\ViewZeroFile";
const APP: &str = r"Software\Classes\Applications\ViewZero.exe";
const OFFERS: [&str; 12] = [
    ".html", ".htm", ".xhtml", ".xht", ".shtml", ".mhtml", ".mht", ".pdf", ".svg", ".xml", ".webp", ".json",
];
// The list in src/local.rs is what ViewZero opens. These are the common ones besides.
const ALSO: [&str; 16] = [
    ".txt", ".log", ".md", ".css", ".js", ".png", ".jpg", ".jpeg", ".gif", ".avif", ".bmp", ".mp4", ".webm", ".mp3", ".wav", ".ogg",
];
const ENGINE: &str =
    r"Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const TORRENT: &str = "ViewZero-Torrent.exe";
const BUSY: &str = "ViewZero is open. Close every ViewZero window, then try again.";

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}
fn folder() -> Result<PathBuf, String> {
    if let Some(dir) = rehearsal() {
        return Ok(dir);
    }
    Ok(known(&FOLDERID_LocalAppData)
        .ok_or("Windows did not report your app folder.")?
        .join(r"Programs\ViewZero"))
}
// Developer builds can install into a test folder and leave the registry alone.
fn rehearsal() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    return std::env::var_os("VZ_TEST_DIR").map(PathBuf::from);
    #[cfg(not(debug_assertions))]
    None
}
// The browser starts an update just before it closes. Give it time to let go of its file.
#[cfg(not(feature = "remover"))]
fn wait(exe: &Path, report: &dyn Fn(&str)) {
    for n in 0..600 {
        let free = match fs::OpenOptions::new().write(true).open(exe) {
            Ok(_) => true,
            Err(e) => !matches!(e.raw_os_error(), Some(5 | 32)),
        };
        if free {
            break;
        }
        if n == 40 {
            report("Close every ViewZero window to finish the update…");
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}
pub fn installed() -> bool {
    folder().is_ok_and(|f| f.join("ViewZero.exe").exists())
}
// The version that is installed before this setup changes it.
#[cfg(not(feature = "remover"))]
fn previous() -> Option<String> {
    let mut buf = [0u16; 32];
    let mut size = 64;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(UNINSTALL).as_ptr(),
            wide("DisplayVersion").as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let n = buf.iter().position(|c| *c == 0)?;
    (code == 0 && n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}
fn set(path: &str, name: &str, value: &str) -> Result<(), String> {
    if rehearsal().is_some() {
        return Ok(());
    }
    let data = wide(value);
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            data.len() as u32 * 2,
        )
    };
    (code == 0)
        .then_some(())
        .ok_or_else(|| format!("Windows refused a registry entry (error {code})."))
}
fn number(path: &str, name: &str, value: u32) {
    if rehearsal().is_some() {
        return;
    }
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            REG_DWORD,
            (&value as *const u32).cast(),
            4,
        );
    }
}
#[cfg(not(feature = "remover"))]
fn engine_present() -> bool {
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER]
        .into_iter()
        .any(|root| {
            let mut buf = [0u16; 64];
            let mut size = 128;
            let code = unsafe {
                RegGetValueW(
                    root,
                    wide(ENGINE).as_ptr(),
                    wide("pv").as_ptr(),
                    RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY,
                    null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut size,
                )
            };
            let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
            let version = String::from_utf16_lossy(&buf[..n]);
            code == 0 && !version.is_empty() && version != "0.0.0.0"
        })
}
#[cfg(feature = "remover")]
fn engine_present() -> bool {
    let _ = (ENGINE, RRF_SUBKEY_WOW6432KEY);
    true
}
pub fn needs_engine() -> bool {
    !engine_present()
}
#[cfg(not(feature = "remover"))]
fn payload() -> Result<Vec<Vec<u8>>, String> {
    use windows_sys::Win32::Storage::Compression::*;
    static DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
    let damaged = || "The setup file is damaged. Download it again.".to_string();
    let mut raw;
    unsafe {
        let mut h = Default::default();
        if CreateDecompressor(COMPRESS_ALGORITHM_LZMS, null(), &mut h) == 0 {
            return Err(damaged());
        }
        let mut size = 0;
        Decompress(
            h,
            DATA.as_ptr().cast(),
            DATA.len(),
            null_mut(),
            0,
            &mut size,
        );
        raw = vec![0u8; size];
        let mut done = 0;
        let ok = Decompress(
            h,
            DATA.as_ptr().cast(),
            DATA.len(),
            raw.as_mut_ptr().cast(),
            size,
            &mut done,
        );
        CloseDecompressor(h);
        if ok == 0 || done != size || size == 0 {
            return Err(damaged());
        }
    }
    let mut files = vec![];
    while !raw.is_empty() {
        let head: [u8; 4] = raw
            .get(..4)
            .and_then(|b| b.try_into().ok())
            .ok_or_else(damaged)?;
        let end = 4 + u32::from_le_bytes(head) as usize;
        files.push(raw.get(4..end).ok_or_else(damaged)?.to_vec());
        raw.drain(..end);
    }
    (files.len() == 4).then_some(files).ok_or_else(damaged)
}
// Write beside the target and swap, so a failed update leaves the old version working.
fn replace(path: &Path, data: &[u8]) -> Result<(), String> {
    let temp = path.with_extension("new");
    let step = || -> io::Result<()> {
        fs::write(&temp, data)?;
        let ok = unsafe {
            MoveFileExW(
                wide(&temp.to_string_lossy()).as_ptr(),
                wide(&path.to_string_lossy()).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    step().map_err(|e| {
        let _ = fs::remove_file(&temp);
        if matches!(e.raw_os_error(), Some(5 | 32)) && path.exists() {
            BUSY.into()
        } else {
            format!("Could not write {}: {e}", path.display())
        }
    })
}
fn shortcut(link: &Path, target: &Path) -> windows::core::Result<()> {
    unsafe {
        let s: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        s.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            s.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        s.SetDescription(&HSTRING::from("ViewZero web browser"))?;
        s.cast::<IPersistFile>()?
            .Save(&HSTRING::from(link.as_os_str()), true)
    }
}
// True only for an unmodified file signed by Microsoft with a trusted certificate.
#[cfg(not(feature = "remover"))]
pub fn microsoft_signed(file: &Path) -> bool {
    use windows_sys::Win32::Security::{Cryptography::*, WinTrust::*};
    let name = wide(&file.to_string_lossy());
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: name.as_ptr(),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    data.Anonymous.pFile = &mut info;
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    unsafe {
        let trusted = WinVerifyTrust(null_mut(), &mut action, (&mut data as *mut WINTRUST_DATA).cast()) == 0;
        let mut signer = [0u16; 128];
        if trusted {
            let state = WTHelperProvDataFromStateData(data.hWVTStateData);
            if !state.is_null() {
                let s = WTHelperGetProvSignerFromChain(state, 0, 0, 0);
                if !s.is_null() && (*s).csCertChain > 0 {
                    CertGetNameStringW(
                        (*(*s).pasCertChain).pCert,
                        CERT_NAME_SIMPLE_DISPLAY_TYPE,
                        0,
                        null(),
                        signer.as_mut_ptr(),
                        signer.len() as u32,
                    );
                }
            }
        }
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(null_mut(), &mut action, (&mut data as *mut WINTRUST_DATA).cast());
        let n = signer.iter().position(|c| *c == 0).unwrap_or(0);
        trusted && String::from_utf16_lossy(&signer[..n]) == "Microsoft Corporation"
    }
}
// Only PCs without WebView2 need this 2 MB file, and they need the internet anyway.
#[cfg(not(feature = "remover"))]
pub fn fetch_engine(exe: &Path) -> bool {
    const SOURCE: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
    let code = unsafe {
        windows_sys::Win32::System::Com::Urlmon::URLDownloadToFileW(
            null_mut(),
            wide(SOURCE).as_ptr(),
            wide(&exe.to_string_lossy()).as_ptr(),
            0,
            null_mut(),
        )
    };
    code == 0 && microsoft_signed(exe)
}
#[cfg(not(feature = "remover"))]
fn engine() -> Result<(), String> {
    const FAILED: &str = "Microsoft WebView2 could not be installed. Check your internet connection, then try again.";
    // A fresh folder with an unpredictable name, so nothing can be planted beside the file.
    let mut tag = GUID::default();
    if let Ok(id) = unsafe { windows::Win32::System::Com::CoCreateGuid() } {
        tag = id;
    }
    let dir = std::env::temp_dir().join(format!("ViewZero-{:032x}", tag.to_u128()));
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let exe = dir.join("WebView2Setup.exe");
    let result = if fetch_engine(&exe) {
        Command::new(&exe).args(["/silent", "/install"]).status()
    } else {
        Err(io::ErrorKind::InvalidData.into())
    };
    let _ = fs::remove_file(&exe);
    let _ = fs::remove_dir(&dir);
    match result {
        Ok(s) if s.success() || engine_present() => Ok(()),
        _ => Err(FAILED.into()),
    }
}
#[cfg(not(feature = "remover"))]
pub fn install(
    desktop: bool,
    menu: bool,
    skip_engine: bool,
    report: &dyn Fn(&str),
) -> Result<(), String> {
    let dir = folder()?;
    report("Unpacking ViewZero…");
    let files = payload()?;
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let exe = dir.join("ViewZero.exe");
    let remover = dir.join("Uninstall.exe");
    if std::env::args().any(|a| a == "--update") {
        wait(&exe, report);
        // It ends a moment after the browser when a torrent was active.
        wait(&dir.join(TORRENT), report);
    }
    replace(&exe, &files[0])?;
    replace(&remover, &files[1])?;
    replace(&dir.join(TORRENT), &files[2])?;
    replace(&dir.join("NOTICE.txt"), &files[3])?;
    if !skip_engine && needs_engine() {
        report("Downloading Microsoft WebView2. This can take a few minutes…");
        engine()?;
    }
    report("Finishing…");
    for (want, place) in [
        (desktop, known(&FOLDERID_Desktop)),
        (menu, known(&FOLDERID_Programs)),
    ] {
        if let (true, Some(place)) = (want, place) {
            shortcut(&place.join("ViewZero.lnk"), &exe)
                .map_err(|e| format!("Could not create a shortcut: {}", e.message()))?;
        }
    }
    // The browser lists what changed since this version when it starts.
    if let Some(old) = previous() {
        set(UNINSTALL, "PreviousVersion", &old)?;
    }
    let exe = exe.to_string_lossy();
    let quoted = format!("\"{}\"", remover.display());
    for (name, value) in [
        ("DisplayName", "ViewZero"),
        ("DisplayVersion", VERSION),
        ("Publisher", "Murat Mehmeti"),
        ("DisplayIcon", &exe),
        ("InstallLocation", &dir.to_string_lossy()),
        ("UninstallString", &quoted),
        ("QuietUninstallString", &format!("{quoted} --silent")),
    ] {
        set(UNINSTALL, name, value)?;
    }
    number(UNINSTALL, "NoModify", 1);
    number(UNINSTALL, "NoRepair", 1);
    let size: usize = files.iter().map(Vec::len).sum();
    number(UNINSTALL, "EstimatedSize", (size / 1024) as u32);
    // Lets Windows Settings offer ViewZero as a default browser. The user decides there.
    let open = format!("\"{exe}\" --open \"%1\"");
    let icon = format!("{exe},0");
    let caps = format!(r"{CLIENT}\Capabilities");
    for (path, name, value) in [
        (HANDLER.to_string(), "", "ViewZero web address"),
        (HANDLER.to_string(), "URL Protocol", ""),
        (format!(r"{HANDLER}\DefaultIcon"), "", &icon),
        (format!(r"{HANDLER}\shell\open\command"), "", &open),
        (CLIENT.to_string(), "", "ViewZero"),
        (format!(r"{CLIENT}\DefaultIcon"), "", &icon),
        (
            format!(r"{CLIENT}\shell\open\command"),
            "",
            &format!("\"{exe}\""),
        ),
        (caps.clone(), "ApplicationName", "ViewZero"),
        (caps.clone(), "ApplicationIcon", &icon),
        (
            caps.clone(),
            "ApplicationDescription",
            "A lightweight browser for Windows",
        ),
        (format!(r"{caps}\URLAssociations"), "http", "ViewZeroURL"),
        (format!(r"{caps}\URLAssociations"), "https", "ViewZeroURL"),
        (
            r"Software\RegisteredApplications".into(),
            "ViewZero",
            &caps,
        ),
    ] {
        set(&path, name, value)?;
    }
    offer(&caps, &open, &icon)?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
    Ok(())
}
// "Open with" in File Explorer lists ViewZero for these. The person chooses what opens them.
fn offer(caps: &str, open: &str, icon: &str) -> Result<(), String> {
    for (path, name, value) in [
        (FILE.to_string(), "", "ViewZero file"),
        (format!(r"{FILE}\DefaultIcon"), "", icon),
        (format!(r"{FILE}\shell\open\command"), "", open),
        (APP.to_string(), "FriendlyAppName", "ViewZero"),
        (format!(r"{APP}\shell\open\command"), "", open),
    ] {
        set(&path, name, value)?;
    }
    for kind in OFFERS {
        set(&format!(r"{caps}\FileAssociations"), kind, "ViewZeroFile")?;
        set(&format!(r"Software\Classes\{kind}\OpenWithProgids"), "ViewZeroFile", "")?;
    }
    for kind in OFFERS.iter().chain(&ALSO) {
        set(&format!(r"{APP}\SupportedTypes"), kind, "")?;
    }
    Ok(())
}
unsafe fn withdraw() {
    for key in [UNINSTALL, CLIENT, HANDLER, FILE, APP] {
        RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr());
    }
    for kind in OFFERS {
        let list = wide(&format!(r"Software\Classes\{kind}\OpenWithProgids"));
        RegDeleteKeyValueW(HKEY_CURRENT_USER, list.as_ptr(), wide("ViewZeroFile").as_ptr());
    }
}
#[cfg(feature = "remover")]
pub fn install(_: bool, _: bool, _: bool, _: &dyn Fn(&str)) -> Result<(), String> {
    let _ = (replace, shortcut, set, number, offer, &FOLDERID_Desktop);
    Err("This file only removes ViewZero.".into())
}
pub fn launch() {
    if let Ok(dir) = folder() {
        let _ = Command::new(dir.join("ViewZero.exe")).spawn();
    }
}
// Removes only files that setup created. Bookmarks and history stay unless `data` is set.
pub fn remove(data: bool, report: &dyn Fn(&str)) -> Result<(), String> {
    report("Removing ViewZero…");
    let dir = folder()?;
    let exe = dir.join("ViewZero.exe");
    if let Err(e) = fs::remove_file(&exe) {
        if e.kind() != io::ErrorKind::NotFound {
            return Err(if matches!(e.raw_os_error(), Some(5 | 32)) {
                BUSY.into()
            } else {
                format!("Could not remove {}: {e}", exe.display())
            });
        }
    }
    let _ = fs::remove_file(dir.join("NOTICE.txt"));
    let _ = fs::remove_file(dir.join(TORRENT));
    for place in [known(&FOLDERID_Desktop), known(&FOLDERID_Programs)]
        .into_iter()
        .flatten()
    {
        let _ = fs::remove_file(place.join("ViewZero.lnk"));
    }
    unsafe {
        withdraw();
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\RegisteredApplications").as_ptr(),
            wide("ViewZero").as_ptr(),
        );
        SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null());
    }
    if data {
        if let Some(local) = known(&FOLDERID_LocalAppData) {
            let profile = local.join("ViewZero");
            if profile.exists() {
                fs::remove_dir_all(&profile).map_err(|e| {
                    format!("ViewZero was removed, but some browsing data was not: {e}")
                })?;
            }
        }
    }
    Ok(())
}
// A running program cannot delete itself. A hidden prompt removes it a moment later.
pub fn tidy() {
    let Ok(dir) = folder() else { return };
    let me = std::env::current_exe().unwrap_or_default();
    let own = dir.join("Uninstall.exe");
    if !me
        .to_string_lossy()
        .eq_ignore_ascii_case(&own.to_string_lossy())
    {
        let _ = fs::remove_file(&own);
        let _ = fs::remove_dir(&dir);
        return;
    }
    const HIDDEN: u32 = 0x0800_0000;
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let _ = Command::new(format!(r"{system}\System32\cmd.exe"))
        .raw_arg(format!(
            "/d /c \"{system}\\System32\\ping.exe -n 3 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"\"",
            own.display(),
            dir.display()
        ))
        .current_dir(&system)
        .creation_flags(HIDDEN)
        .spawn();
}
#[cfg(all(test, not(feature = "remover")))]
mod payload_tests {
    use super::*;
    use std::ptr::null_mut;
    #[test]
    fn payload_is_complete() {
        let files = payload().unwrap();
        assert!(files[..3].iter().all(|f| f.starts_with(b"MZ")));
        assert!(files[3].starts_with(b"ViewZero"));
        let notice = String::from_utf8_lossy(&files[3]);
        assert!(notice.contains("librqbit 9") && notice.contains("Apache License"));
    }
    #[test]
    #[ignore = "downloads Microsoft's bootstrapper without running it"]
    fn bootstrapper_is_verified() {
        let file = std::env::temp_dir().join(format!("vz-boot-{}.exe", std::process::id()));
        assert!(fetch_engine(&file));
        let mut data = fs::read(&file).unwrap();
        let middle = data.len() / 2;
        data[middle] ^= 1;
        fs::write(&file, data).unwrap();
        assert!(!microsoft_signed(&file), "a changed file must be refused");
        fs::remove_file(file).unwrap();
        assert!(!microsoft_signed(&std::env::current_exe().unwrap()));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;
    fn read(path: &str, name: &str) -> Option<String> {
        let (mut buf, mut size) = ([0u16; 300], 600);
        let failed = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, wide(path).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr().cast(), &mut size)
        };
        (failed == 0).then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
    }
    // Works in a key of its own, never in the real settings.
    #[test]
    fn files_are_offered_and_withdrawn() {
        let own = r"Software\ViewZeroSetupTest";
        unsafe {
            let mut key = null_mut();
            assert_eq!(RegCreateKeyW(HKEY_CURRENT_USER, wide(own).as_ptr(), &mut key), 0);
            assert_eq!(RegOverridePredefKey(HKEY_CURRENT_USER, key), 0);
            let done = offer(&format!(r"{CLIENT}\Capabilities"), "\"C:\\V\\ViewZero.exe\" --open \"%1\"", "icon");
            let other = set(r"Software\Classes\.pdf\OpenWithProgids", "Other", "");
            let there = [
                read(&format!(r"{FILE}\shell\open\command"), ""),
                read(&format!(r"{APP}\shell\open\command"), ""),
                read(r"Software\Classes\.html\OpenWithProgids", "ViewZeroFile"),
                read(&format!(r"{CLIENT}\Capabilities\FileAssociations"), ".pdf"),
                read(&format!(r"{APP}\SupportedTypes"), ".png"),
            ];
            withdraw();
            let left = [read(&format!(r"{FILE}\shell\open\command"), ""), read(r"Software\Classes\.pdf\OpenWithProgids", "ViewZeroFile")];
            let kept = read(r"Software\Classes\.pdf\OpenWithProgids", "Other");
            RegOverridePredefKey(HKEY_CURRENT_USER, null_mut());
            RegCloseKey(key);
            RegDeleteTreeW(HKEY_CURRENT_USER, wide(own).as_ptr());
            assert!(done.is_ok() && other.is_ok());
            assert_eq!(there[0].as_deref(), Some("\"C:\\V\\ViewZero.exe\" --open \"%1\""));
            assert_eq!(there[1], there[0]);
            assert_eq!(there[2..], [Some(String::new()), Some("ViewZeroFile".into()), Some(String::new())]);
            assert_eq!(left, [None, None]);
            assert_eq!(kept.as_deref(), Some(""));
        }
    }
}
