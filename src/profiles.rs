// The profiles on this PC. Each has a folder with its own lists, passwords, extensions and
// data of the web engine. The first one uses the folder that ViewZero always had, so an update
// moves nothing and loses nothing.
use super::*;
use serde_json::{json, Value};
use std::{path::PathBuf, process::Command as Program, sync::OnceLock};
pub const MOST: usize = 24;
pub const LONGEST: usize = 30;
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    // 0 is the first one. It can get another name, but it always stays.
    pub id: u32,
    pub name: String,
    // One of the accent colours.
    pub color: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct All {
    pub list: Vec<Profile>,
    // Show the start window when there are several.
    pub ask: bool,
    pub last: u32,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Me {
    One(u32),
    Guest,
}
static ME: OnceLock<Me> = OnceLock::new();
pub fn me() -> Me {
    ME.get().copied().unwrap_or(Me::One(0))
}
pub fn guest() -> bool {
    me() == Me::Guest
}
pub fn choose(me: Me) {
    let _ = ME.set(me);
}
// What all profiles share: this list, the filter lists and updates.
pub fn root() -> PathBuf {
    let p = PathBuf::from(
        std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| std::env::temp_dir().into_os_string()),
    )
    .join("ViewZero");
    let _ = std::fs::create_dir_all(&p);
    p
}
fn place(me: Me) -> PathBuf {
    match me {
        Me::One(0) => root(),
        Me::One(id) => root().join("Profiles").join(id.to_string()),
        Me::Guest => root().join("Guest"),
    }
}
pub fn folder() -> PathBuf {
    let p = place(me());
    let _ = std::fs::create_dir_all(&p);
    p
}
fn file() -> PathBuf {
    root().join("profiles.json")
}
pub fn tidy(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(LONGEST)
        .collect::<String>()
        .trim()
        .into()
}
// `folders` are the numbers of the profiles that have data, so that none can get lost.
fn read(text: &str, folders: &[u32]) -> All {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let mut all = All {
        list: vec![],
        ask: v["ask"].as_bool().unwrap_or(true),
        last: v["last"].as_u64().unwrap_or(0) as u32,
    };
    for p in v["list"].as_array().into_iter().flatten() {
        let Some(id) = p["id"].as_u64().and_then(|n| u32::try_from(n).ok()) else { continue };
        if all.list.iter().any(|x| x.id == id) {
            continue;
        }
        let name = tidy(p["name"].as_str().unwrap_or_default());
        let name = if name.is_empty() { format!("Profile {id}") } else { name };
        all.list.push(Profile { id, name, color: p["color"].as_u64().unwrap_or(0).min(11) as usize });
    }
    if !all.list.iter().any(|p| p.id == 0) {
        all.list.insert(0, Profile { id: 0, name: "Default".into(), color: 0 });
    }
    for id in folders {
        if !all.list.iter().any(|p| p.id == *id) {
            all.list.push(Profile { id: *id, name: format!("Profile {id}"), color: *id as usize % 12 });
        }
    }
    if !all.list.iter().any(|p| p.id == all.last) {
        all.last = 0;
    }
    all
}
fn folders() -> Vec<u32> {
    let mut ids: Vec<u32> = std::fs::read_dir(root().join("Profiles"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .filter(|id| *id != 0)
        .collect();
    ids.sort();
    ids
}
pub fn all() -> All {
    read(&std::fs::read_to_string(file()).unwrap_or_default(), &folders())
}
fn write(all: &All) -> bool {
    let list: Vec<Value> = all.list.iter().map(|p| json!({"id": p.id, "name": p.name, "color": p.color})).collect();
    let text = json!({"ask": all.ask, "last": all.last, "list": list}).to_string();
    let new = file().with_extension(format!("{}.new", std::process::id()));
    std::fs::write(&new, text).and_then(|_| std::fs::rename(&new, file())).is_ok() || {
        let _ = std::fs::remove_file(new);
        false
    }
}
fn change<T>(work: impl FnOnce(&mut All) -> T) -> Option<T> {
    // One window at a time.
    let _turn = vault::Turn::take(windows::core::w!("Local\\ViewZeroProfiles"));
    let mut all = all();
    let out = work(&mut all);
    write(&all).then_some(out)
}
pub fn current() -> Option<Profile> {
    let Me::One(id) = me() else { return None };
    all().list.into_iter().find(|p| p.id == id)
}
// A name that is free, for the empty field.
pub fn suggested(all: &All) -> String {
    (1..).map(|n| format!("Profile {n}")).find(|n| all.list.iter().all(|p| p.name != *n)).unwrap()
}
// A colour that no other profile has, while there is one.
pub fn free_color(all: &All) -> usize {
    (0..THEMES.len()).find(|c| all.list.iter().all(|p| p.color != *c)).unwrap_or(all.list.len() % THEMES.len())
}
pub fn create(name: &str, color: usize) -> Option<u32> {
    let id = change(|all| {
        if all.list.len() >= MOST {
            return None;
        }
        let id = all.list.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        std::fs::create_dir_all(place(Me::One(id))).ok()?;
        let name = Some(tidy(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| suggested(all));
        all.list.push(Profile { id, name, color });
        Some(id)
    })
    .flatten();
    refresh();
    id
}
pub fn edit(id: u32, name: &str, color: usize) {
    change(|all| {
        if let Some(p) = all.list.iter_mut().find(|p| p.id == id) {
            let name = tidy(name);
            if !name.is_empty() {
                p.name = name;
            }
            p.color = color;
        }
    });
    refresh();
}
pub fn ask(on: bool) {
    change(|all| all.ask = on);
}
fn used(id: u32) {
    if all().last != id {
        change(|all| all.last = id);
    }
}
#[derive(PartialEq, Debug)]
pub enum Gone {
    Yes,
    Open,
    Busy,
}
pub fn remove(id: u32) -> Gone {
    if id == 0 || opened(id) {
        return Gone::Open;
    }
    let old = place(Me::One(id));
    // Moving it first is one step, so half a profile can never stay behind in the list.
    let away = root().join("Profiles").join(format!("deleted-{id}-{}", std::process::id()));
    if old.exists() && std::fs::rename(&old, &away).is_err() {
        // The web engine of its last window takes a few seconds to end.
        return Gone::Busy;
    }
    change(|all| all.list.retain(|p| p.id != id));
    sweep();
    refresh();
    Gone::Yes
}
// Deletes what is left of deleted profiles and of guests.
pub fn sweep() {
    let root = root();
    std::thread::spawn(move || {
        for e in std::fs::read_dir(root.join("Profiles")).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("deleted-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        if !guest() && !unsafe { windows_with(GUEST) } {
            let _ = std::fs::remove_dir_all(root.join("Guest"));
        }
    });
}

// ---- Which windows are open. Each window says to whom it belongs.
// The name holds the data folder, so that a copy with other data does not count.
fn tag() -> *const u16 {
    static TAG: OnceLock<Vec<u16>> = OnceLock::new();
    TAG.get_or_init(|| {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        root().hash(&mut h);
        wide(&format!("ViewZeroProfile{:x}", h.finish()))
    })
    .as_ptr()
}
const GUEST: usize = 1 << 40;
const PRIVATE: usize = 1 << 41;
fn mark_of(me: Me) -> usize {
    match me {
        Me::One(id) => id as usize + 1,
        Me::Guest => GUEST,
    }
}
pub fn mark(win: HWND) {
    let more = if private() { PRIVATE } else { 0 };
    unsafe {
        SetPropW(win, tag(), (mark_of(me()) | more) as HANDLE);
    }
}
unsafe fn each(mut look: impl FnMut(HWND, usize) -> bool) -> Option<HWND> {
    let mut win = null_mut();
    loop {
        // From the front to the back.
        win = FindWindowExW(null_mut(), win, windows::core::w!("ViewZero").0, null());
        if win.is_null() {
            return None;
        }
        if win != hwnd() && look(win, GetPropW(win, tag()) as usize) {
            return Some(win);
        }
    }
}
unsafe fn windows_with(mark: usize) -> bool {
    each(|_, m| m & !PRIVATE == mark).is_some()
}
// Any window of this profile, private ones too, because they use its folder.
pub fn opened(id: u32) -> bool {
    unsafe { windows_with(mark_of(Me::One(id))) }
}
// Another normal window of the same profile.
pub fn another() -> bool {
    unsafe { each(|_, m| m == mark_of(me())).is_some() }
}
// The window in front that may take a link from another program.
pub fn for_links() -> Option<HWND> {
    unsafe { each(|_, m| m != 0 && m & (PRIVATE | GUEST) == 0) }
}
// The normal place of the ViewZero window that was used last, unless that one is maximized. None
// also stands for no window at all.
pub fn smaller() -> Option<RECT> {
    unsafe {
        let win = each(|w, m| m != 0 && IsWindowVisible(w) != 0)?;
        let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if GetWindowPlacement(win, &mut p) == 0 {
            return None;
        }
        // A minimized window remembers what it was before.
        let large = match p.showCmd as i32 {
            SW_SHOWMINIMIZED => p.flags & WPF_RESTORETOMAXIMIZED != 0,
            cmd => cmd == SW_SHOWMAXIMIZED,
        };
        // In full screen a window has no title bar.
        let full = GetWindowLongPtrW(win, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION;
        (!large && !full).then_some(p.rcNormalPosition)
    }
}

// ---- Start
fn argument(name: &str) -> Option<String> {
    std::env::args().skip(1).find_map(|a| a.strip_prefix(name).map(str::to_owned))
}
fn has(name: &str) -> bool {
    std::env::args_os().skip(1).any(|a| a == name)
}
// Returns false when the person closed the start window.
pub fn begin() -> bool {
    let all = all();
    let wanted = argument("--profile=").and_then(|n| n.parse().ok()).filter(|id| all.list.iter().any(|p| p.id == *id));
    let me = if has("--guest") {
        Some(Me::Guest)
    } else if let Some(id) = wanted {
        Some(Me::One(id))
    } else if all.list.len() < 2 || has("--new") || has("--private") || !all.ask || site::requested().is_some() {
        Some(Me::One(all.last))
    } else {
        picker::run()
    };
    let Some(me) = me else { return false };
    choose(me);
    if let (Me::One(id), false) = (me, private()) {
        used(id);
    }
    sweep();
    true
}
// Whether this window goes on with the tabs of last time.
pub fn first() -> bool {
    static FIRST: OnceLock<bool> = OnceLock::new();
    *FIRST.get_or_init(|| !has("--new") && site::requested().is_none() && !another())
}
// Starts another window of ViewZero.
pub fn open(me: Me, more: &[&str]) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut p = Program::new(exe);
    match me {
        Me::One(id) => p.arg(format!("--profile={id}")).args(more),
        Me::Guest => p.arg("--guest"),
    };
    p.spawn().is_ok()
}

// ---- The label beside the buttons
thread_local! {static CHIP: RefCell<Option<(String, u32)>> = const { RefCell::new(None) };}
pub fn refresh() {
    let label = if guest() {
        Some(("Guest".to_owned(), 0x575266))
    } else if private() {
        Some(("Private".to_owned(), 0x6742c6))
    } else {
        // With only one profile there is nothing to tell apart.
        let all = all();
        let one = all.list.iter().find(|p| Me::One(p.id) == me()).filter(|_| all.list.len() > 1);
        one.map(|p| (p.name.clone(), THEMES[p.color].2))
    };
    CHIP.set(label);
}
pub fn chip() -> Option<(String, u32)> {
    CHIP.with_borrow(|c| c.clone())
}
pub fn initial(name: &str) -> String {
    name.chars().next().map_or(String::new(), |c| c.to_uppercase().collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_loses_a_profile() {
        let one = read("", &[]);
        assert_eq!((one.list.len(), one.list[0].name.as_str(), one.ask, one.last), (1, "Default", true, 0));
        let text = r#"{"ask":false,"last":3,"list":[{"id":3,"name":"Work\n","color":99},{"id":3,"name":"x"},{"id":-1,"name":"bad"},{"id":4,"name":" "}]}"#;
        let all = read(text, &[3, 7]);
        let names: Vec<_> = all.list.iter().map(|p| (p.id, p.name.as_str(), p.color)).collect();
        assert_eq!(names, [(0, "Default", 0), (3, "Work", 11), (4, "Profile 4", 0), (7, "Profile 7", 7)]);
        assert_eq!((all.ask, all.last), (false, 3));
        // A broken file still shows every folder.
        assert_eq!(read("{\"list\":[{\"id\"", &[2]).list.len(), 2);
        assert_eq!(read(r#"{"last":9}"#, &[]).last, 0);
        assert_eq!(suggested(&all), "Profile 1");
        assert_eq!(free_color(&all), 1);
    }
    #[test]
    fn plain_names() {
        assert_eq!(tidy("  Wo\u{202e}rk\t "), "Work");
        assert_eq!(tidy(&"x".repeat(80)).len(), LONGEST);
        assert_eq!((initial("élan").as_str(), initial("")), ("É", String::new()));
    }
}
