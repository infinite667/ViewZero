// Saves videos and music from YouTube. The free program yt-dlp finds the files and ViewZero joins or converts
// them itself. yt-dlp and the small QuickJS that it needs are not part of the setup: ViewZero gets them from
// their own pages on GitHub when somebody first opens YouTube, and looks for a newer yt-dlp every few days.
use crate::{mp4, platform::grabber as os};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
pub const SCRIPT: &str = include_str!("youtube.js");
const LARGEST: usize = 90 << 20;
const FRESH: u64 = 3 * 24 * 3600;
// This one stays the same, so its checksum is known here.
const QJS: &str = "/quickjs-ng/quickjs/releases/download/v0.19.0/";
// Nobody saves more than this with one press.
const MOST: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    // How many lines the picture has at most.
    Video(u32),
    // Thousands of bits for each second.
    Sound(u32),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    url: String,
    kind: Kind,
    whole: bool,
}
fn plain(s: &str) -> bool {
    (2..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
pub fn here(page: &str) -> bool {
    page.starts_with("https://www.youtube.com/")
}
// The button only says what and how good. Which video it is comes from the address of the page.
pub fn wish(order: &str, page: &str) -> Option<Wish> {
    let page = url::Url::parse(page).ok().filter(|u| here(u.as_str()) && u.path() == "/watch")?;
    let get = |name: &str| page.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).filter(|v| plain(v));
    let mut parts = order.split('/');
    let (kind, number, scope) = (parts.next()?, parts.next()?.parse().ok()?, parts.next()?);
    let kind = match kind {
        "mp4" if (100..=9000).contains(&number) => Kind::Video(number),
        "mp3" if [128, 192, 256, 320].contains(&number) => Kind::Sound(number),
        _ => return None,
    };
    let (video, whole) = (get("v")?, scope == "all");
    let url = match (whole, get("list")) {
        (false, _) => format!("https://www.youtube.com/watch?v={video}"),
        // A mix is made around one video and has no page of its own.
        (true, Some(list)) => format!("https://www.youtube.com/watch?v={video}&list={list}"),
        (true, None) => return None,
    };
    Some(Wish { url, kind, whole })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Tool,
    Search,
    Getting,
    // Joining or converting.
    Making,
    Paused,
    Failed,
}
#[derive(Clone, Debug)]
pub struct Row {
    pub key: u64,
    pub name: String,
    pub state: State,
    pub done: u64,
    pub total: u64,
    rate: f64,
    // Which one of how many.
    item: usize,
    items: usize,
    error: String,
}
impl Row {
    pub fn percent(&self) -> i32 {
        if self.state == State::Making {
            return 100;
        }
        (self.done.saturating_mul(100) / self.total.max(1)).min(100) as i32
    }
    pub fn stopped(&self) -> bool {
        matches!(self.state, State::Paused | State::Failed)
    }
    pub fn button(&self) -> &'static str {
        match self.state {
            State::Paused => "Resume",
            State::Failed => "Try again",
            _ => "Pause",
        }
    }
    pub fn detail(&self) -> String {
        let part = if self.items > 1 { format!("{} of {}  ·  ", self.item.max(1), self.items) } else { String::new() };
        let mb = |n: u64| n as f64 / 1e6;
        let text = match self.state {
            State::Tool => return "Getting the download tool ready…".into(),
            State::Search => "Asking YouTube for the video…".into(),
            State::Making => "Finishing the file…".into(),
            State::Paused => "Paused".into(),
            State::Failed => return self.error.clone(),
            State::Getting => {
                let left = (self.total.saturating_sub(self.done)) as f64 / self.rate.max(1.);
                let left = if self.rate < 1. || left < 1. {
                    String::new()
                } else if left < 90. {
                    format!("  ·  {left:.0} s left")
                } else {
                    format!("  ·  {:.0} min left", left / 60.)
                };
                format!("{}%  ·  {:.0} of {:.0} MB  ·  {:.1} MB/s{left}", self.percent(), mb(self.done), mb(self.total), self.rate / 1e6)
            }
        };
        part + &text
    }
}
struct Job {
    row: Row,
    wish: Wish,
    folder: PathBuf,
    // The place in the list of the last video that is ready.
    ready: usize,
    saved: usize,
    child: Option<os::Group>,
    // Goes up when a run is stopped, so its thread knows that it no longer counts.
    run: u64,
}
static JOBS: Mutex<Vec<Job>> = Mutex::new(vec![]);
// Finished files, and a sentence once a whole job is through.
static DONE: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
static SAID: Mutex<Vec<String>> = Mutex::new(vec![]);
static NEXT: AtomicU64 = AtomicU64::new(1);
static TOOLS: Mutex<()> = Mutex::new(());
type Tell = Arc<dyn Fn() + Send + Sync>;

pub fn rows() -> Vec<Row> {
    JOBS.lock().unwrap().iter().map(|j| j.row.clone()).collect()
}
pub fn busy() -> bool {
    rows().iter().any(|r| !r.stopped())
}
pub fn news() -> (Vec<PathBuf>, Vec<String>) {
    (std::mem::take(&mut *DONE.lock().unwrap()), std::mem::take(&mut *SAID.lock().unwrap()))
}
fn work(key: u64) -> PathBuf {
    os::home().join("work").join(format!("{}-{key}", std::process::id()))
}
pub fn start(wish: Wish) {
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = if wish.whole { "YouTube playlist" } else { "YouTube video" };
    let row = Row { key, name: name.into(), state: State::Tool, done: 0, total: 0, rate: 0., item: 0, items: 0, error: String::new() };
    let Some(folder) = os::downloads() else { return };
    JOBS.lock().unwrap().push(Job { row, wish, folder, ready: 0, saved: 0, child: None, run: 0 });
    begin(key);
}
fn begin(key: u64) {
    let tell: Tell = Arc::from(os::teller());
    let Some(run) = with(key, |j| {
        j.run += 1;
        j.row.state = State::Tool;
        j.run
    }) else {
        return;
    };
    std::thread::spawn(move || {
        let mut answer = go(key, run, false, &tell);
        // YouTube changes often. A newer yt-dlp may already know how to handle it.
        if matches!(&answer, Err(e) if e.0) && mine(key, run) {
            answer = go(key, run, true, &tell);
        }
        let mut jobs = JOBS.lock().unwrap();
        let Some(at) = jobs.iter().position(|j| j.row.key == key && j.run == run) else { return };
        match answer {
            Ok(missing) => {
                let j = jobs.remove(at);
                SAID.lock().unwrap().push(match (j.wish.whole, missing) {
                    (false, _) => format!("Downloaded {}", short(&j.row.name, 30)),
                    (true, 0) => format!("Downloaded {} files", j.saved),
                    (true, n) => format!("Downloaded {} files, {n} could not be saved", j.saved),
                });
                sweep(work(key));
            }
            Err((_, text)) => {
                let j = &mut jobs[at];
                (j.row.state, j.row.error, j.child) = (State::Failed, text, None);
            }
        }
        drop(jobs);
        tell();
    });
}
fn with<T>(key: u64, f: impl FnOnce(&mut Job) -> T) -> Option<T> {
    JOBS.lock().unwrap().iter_mut().find(|j| j.row.key == key).map(f)
}
// Only while this run still counts. A press on Pause may come at any moment.
fn own<T>(key: u64, run: u64, f: impl FnOnce(&mut Job) -> T) -> Option<T> {
    JOBS.lock().unwrap().iter_mut().find(|j| j.row.key == key && j.run == run).map(f)
}
fn mine(key: u64, run: u64) -> bool {
    with(key, |j| j.run == run) == Some(true)
}
fn stop(key: u64) {
    if let Some(Some(group)) = with(key, |j| {
        j.run += 1;
        j.row.rate = 0.;
        j.child.take()
    }) {
        group.end();
    }
}
// Pause, go on, or try again.
pub fn press(key: u64) {
    let Some(stopped) = with(key, |j| j.row.stopped()) else { return };
    if stopped {
        begin(key);
    } else {
        stop(key);
        with(key, |j| j.row.state = State::Paused);
    }
}
pub fn cancel(key: u64) {
    stop(key);
    JOBS.lock().unwrap().retain(|j| j.row.key != key);
    sweep(work(key));
}
// Windows keeps a file for a moment after its program ended.
fn sweep(folder: PathBuf) {
    std::thread::spawn(move || {
        for _ in 0..20 {
            if std::fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    });
}
pub fn shutdown() {
    let keys: Vec<_> = rows().iter().map(|r| r.key).collect();
    for key in keys {
        stop(key);
        let _ = std::fs::remove_dir_all(work(key));
    }
}

// ---- The tools
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
fn save(name: &str, data: &[u8]) -> Option<()> {
    let (file, part) = (os::home().join(name), os::home().join(format!("{name}.{}.new", std::process::id())));
    std::fs::write(&part, data).ok()?;
    os::runnable(&part);
    // Fails while the old one runs. That one still works.
    let moved = std::fs::rename(&part, &file);
    if moved.is_err() {
        let _ = std::fs::remove_file(part);
    }
    moved.ok()
}
fn asset(text: &str, name: &str) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(text).ok()?;
    let tag = v["tag_name"].as_str()?;
    let good = (8..=20).contains(&tag.len()) && tag.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let file = v["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
    let digest = file["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    (good && digest.len() == 64).then(|| (tag.into(), digest))
}
fn update(name: &str, had: &str) -> Option<String> {
    let text = os::get("api.github.com", "/repos/yt-dlp/yt-dlp/releases/latest", 4 << 20)?;
    let (tag, digest) = asset(&String::from_utf8(text).ok()?, name)?;
    if tag != had || !os::home().join(name).is_file() {
        let data = os::get("github.com", &format!("/yt-dlp/yt-dlp/releases/download/{tag}/{name}"), LARGEST)?;
        if os::sha256(&data)? != digest {
            return None;
        }
        save(name, &data)?;
    }
    Some(tag)
}
// Gives back whether both tools are there. Only one thread at a time looks after them.
fn tools(newer: bool) -> bool {
    let _one = TOOLS.lock().unwrap_or_else(|e| e.into_inner());
    let (home, name) = (os::home(), os::ytdlp());
    if std::fs::create_dir_all(&home).is_err() {
        return false;
    }
    let (qjs, sha) = os::QJS;
    if !home.join(qjs).is_file() {
        let data = os::get("github.com", &format!("{QJS}{qjs}"), LARGEST);
        if !data.is_some_and(|d| os::sha256(&d).as_deref() == Some(sha) && save(qjs, &d).is_some()) {
            return false;
        }
    }
    let note = home.join("yt-dlp.txt");
    let text = std::fs::read_to_string(&note).unwrap_or_default();
    let (had, seen) = text.split_once(' ').unwrap_or_default();
    let age = now().saturating_sub(seen.trim().parse().unwrap_or(0));
    let there = home.join(name).is_file();
    // A second look within a few minutes cannot find anything new.
    if !there || age > if newer { 600 } else { FRESH } {
        if let Some(tag) = update(name, if there { had } else { "" }) {
            let _ = std::fs::write(note, format!("{tag} {}", now()));
        }
    }
    home.join(name).is_file()
}
// Called when a page of YouTube opens, so that a press on the button does not have to wait.
pub fn prepare() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| {
            // The page itself comes first.
            std::thread::sleep(Duration::from_secs(4));
            // Left behind by a ViewZero that did not end by itself.
            for old in std::fs::read_dir(os::home().join("work")).into_iter().flatten().flatten() {
                let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                if age.is_some_and(|a| a.as_secs() > 2 * 24 * 3600) {
                    let _ = std::fs::remove_dir_all(old.path());
                }
            }
            tools(false);
        });
    });
}

// ---- One run of yt-dlp
type Problem = (bool, String);
fn command(wish: &Wish, from: usize, work: &Path) -> Command {
    let home = os::home();
    let mut c = os::program(&home.join(os::ytdlp()));
    c.current_dir(work).env("TMP", work).env("TEMP", work).env("TMPDIR", work);
    c.args(["--ignore-config", "--no-cache-dir", "--no-plugin-dirs", "--newline", "--no-quiet", "--progress", "--no-simulate"]);
    c.args(["--progress-delta", "0.3", "--encoding", "utf-8", "--socket-timeout", "20", "--no-mtime"]);
    // Where IPv6 is broken, each connection would wait for seconds.
    c.arg("--force-ipv4");
    c.arg("--js-runtimes").arg(format!("quickjs:{}", home.join(os::QJS.0).display()));
    let sound = match wish.kind {
        Kind::Video(_) => "ba[ext=m4a][audio_channels<=2]/ba[ext=m4a]",
        Kind::Sound(_) => os::SOUND,
    };
    match wish.kind {
        Kind::Video(lines) => c.args(["-f", &format!("bv[ext=mp4],({sound})"), "-S", &format!("res:{lines},fps,proto:https,vcodec:h264")]),
        Kind::Sound(_) => c.args(["-f", sound]),
    };
    if wish.whole {
        c.args(["--yes-playlist", "--playlist-items", &format!("{}-{MOST}", from + 1)]);
    } else {
        c.arg("--no-playlist");
    }
    c.args(["-o", "%(id)s.%(format_id)s.%(ext)s"]);
    const FACTS: &str = "%(.{id,title,uploader,artist,duration,vcodec,filesize,filesize_approx,playlist_index,playlist_title,playlist_count,n_entries,filepath})j";
    c.arg("--print").arg(format!("before_dl:VZB {FACTS}"));
    c.arg("--print").arg(format!("after_move:VZF {FACTS}"));
    c.args(["--progress-template", "download:VZP %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s %(progress.speed)s"]);
    c.args(["--", &wish.url]);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c
}
fn go(key: u64, run: u64, newer: bool, tell: &Tell) -> Result<usize, Problem> {
    own(key, run, |j| j.row.state = State::Tool);
    tell();
    if !tools(newer) {
        return Err((false, "The download tool could not be fetched from GitHub.".into()));
    }
    let Some((wish, from, folder)) = own(key, run, |j| {
        j.row.state = State::Search;
        (j.wish.clone(), j.ready, j.folder.clone())
    }) else {
        return Ok(0);
    };
    let work = work(key);
    if std::fs::create_dir_all(&work).is_err() {
        return Err((false, "There is no room for the download.".into()));
    }
    // What yt-dlp unpacked for a run that was paused.
    for old in std::fs::read_dir(&work).into_iter().flatten().flatten().filter(|f| f.path().is_dir()) {
        let _ = std::fs::remove_dir_all(old.path());
    }
    let broken = |_| (false, "The download tool could not start.".to_string());
    let mut child: Child = os::spawn(&mut command(&wish, from, &work)).map_err(broken)?;
    let group = os::Group::of(&child);
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    // Stopped in the meantime.
    let kept = JOBS.lock().unwrap().iter_mut().find(|j| j.row.key == key && j.run == run).map(|j| j.child = Some(group.clone()));
    if kept.is_none() {
        group.end();
        let _ = child.wait();
        return Ok(0);
    }
    tell();
    let errors = std::thread::spawn(move || {
        let lines = BufReader::new(err).lines().map_while(|l| l.ok());
        let mut found: Vec<String> = lines.filter(|l| l.starts_with("ERROR")).collect();
        found.truncate(MOST);
        found
    });
    let mut parts: Vec<(String, PathBuf, bool)> = vec![];
    let (mut before, mut size, mut sound, mut trouble) = (0u64, 0u64, 0u64, None);
    let mut lines = BufReader::new(out);
    let mut raw = vec![];
    while lines.read_until(b'\n', &mut raw).is_ok_and(|n| n > 0) {
        let line = String::from_utf8_lossy(&std::mem::take(&mut raw)).trim_end().to_string();
        if !mine(key, run) {
            break;
        }
        if let Some(rest) = line.strip_prefix("VZP ") {
            let n: Vec<f64> = rest.split(' ').map(|n| n.parse().unwrap_or(0.)).collect();
            let [done, total, guess, rate] = n[..] else { continue };
            let total = [total, guess, size as f64].into_iter().find(|n| *n > 0.).unwrap_or(0.) as u64;
            own(key, run, |j| {
                j.row.state = State::Getting;
                (j.row.done, j.row.total, j.row.rate) = (before + done as u64, before + total + sound, rate);
            });
            tell();
        } else if let Some(rest) = line.strip_prefix("VZB ") {
            let Ok(v) = serde_json::from_str::<Value>(rest) else { continue };
            let first = v["vcodec"].as_str().is_some_and(|c| c != "none") || matches!(wish.kind, Kind::Sound(_));
            if first {
                before = 0;
            }
            size = v["filesize"].as_u64().or(v["filesize_approx"].as_f64().map(|n| n as u64)).unwrap_or(0);
            // The sound that still comes after the picture, at its usual size.
            sound = if first && matches!(wish.kind, Kind::Video(_)) { (v["duration"].as_f64().unwrap_or(0.) * 16200.) as u64 } else { 0 };
            own(key, run, |j| {
                j.row.name = v["title"].as_str().unwrap_or("YouTube video").chars().filter(|c| !c.is_control()).take(200).collect();
                j.row.item = v["playlist_index"].as_u64().unwrap_or(0) as usize;
                j.row.items = v["n_entries"].as_u64().or(v["playlist_count"].as_u64()).unwrap_or(0).min(MOST as u64) as usize;
                j.row.state = State::Getting;
            });
            tell();
        } else if let Some(rest) = line.strip_prefix("VZF ") {
            let Ok(v) = serde_json::from_str::<Value>(rest) else { continue };
            let (id, file) = (v["id"].as_str().unwrap_or_default().to_string(), work.join(v["filepath"].as_str().unwrap_or_default()));
            let picture = v["vcodec"].as_str().is_some_and(|c| c != "none");
            before += std::fs::metadata(&file).map_or(0, |m| m.len());
            // One of the two files of another video did not come.
            parts.retain(|p| p.0 == id);
            parts.push((id, file, picture));
            let enough = match wish.kind {
                Kind::Sound(_) => true,
                Kind::Video(_) => parts.iter().any(|p| p.2) && parts.iter().any(|p| !p.2),
            };
            if !enough {
                continue;
            }
            parts.sort_by_key(|p| !p.2);
            own(key, run, |j| j.row.state = State::Making);
            tell();
            let files: Vec<PathBuf> = parts.drain(..).map(|p| p.1).collect();
            match finish(&wish, &v, &files, &folder, &work, run) {
                Ok(made) => {
                    let counts = own(key, run, |j| {
                        j.ready = v["playlist_index"].as_u64().unwrap_or(0) as usize;
                        j.saved += 1;
                    });
                    if counts.is_some() {
                        DONE.lock().unwrap().push(made);
                    } else {
                        let _ = std::fs::remove_file(made);
                    }
                }
                Err(e) => trouble = Some(e),
            }
            // After a pause, the next run goes on with these.
            if mine(key, run) {
                for f in files {
                    let _ = std::fs::remove_file(f);
                }
            }
            tell();
        }
    }
    group.end();
    let _ = child.wait();
    let errors = errors.join().unwrap_or_default();
    let saved = own(key, run, |j| j.saved).unwrap_or(0);
    if saved > 0 {
        return Ok(errors.len() + trouble.is_some() as usize);
    }
    Err(match trouble {
        Some(e) => (false, e),
        None => explain(errors.first().map_or("", |e| e)),
    })
}
// What went wrong in plain words, and whether a newer yt-dlp could help.
fn explain(error: &str) -> Problem {
    let e = error.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| e.contains(w));
    let (again, text) = if has(&["confirm your age", "age-restricted", "inappropriate"]) {
        (false, "YouTube only shows this video to people who signed in.")
    } else if has(&["private video", "members-only", "join this channel", "playlist does not exist", "is private"]) {
        (false, "This video or playlist is private.")
    } else if has(&["not a bot", "too many requests", "429"]) {
        (false, "YouTube refuses downloads from here at the moment. Try again later.")
    } else if has(&["live event", "premieres in", "is live"]) {
        (false, "This video is live or has not started yet.")
    } else if has(&["not available", "unavailable", "removed"]) {
        (true, "YouTube says that this video is not available.")
    } else if has(&["no space", "disk"]) {
        (false, "The disk is full.")
    } else if has(&["getaddrinfo", "timed out", "unreachable", "connection"]) {
        (false, "YouTube could not be reached.")
    } else {
        (true, "YouTube changed something. This works again after the next update of the download tool.")
    };
    (again, text.into())
}
fn finish(wish: &Wish, v: &Value, files: &[PathBuf], folder: &Path, work: &Path, run: u64) -> Result<PathBuf, String> {
    let title = v["title"].as_str().unwrap_or("YouTube video");
    let list = v["playlist_title"].as_str().filter(|_| wish.whole);
    let folder = list.map_or(folder.to_path_buf(), |l| folder.join(name(l, "YouTube playlist")));
    const FULL: &str = "The file could not be saved.";
    let full = |_: std::io::Error| FULL.to_string();
    std::fs::create_dir_all(&folder).map_err(full)?;
    let mut called = name(title, "YouTube video");
    if let (Some(n), true) = (v["playlist_index"].as_u64(), wish.whole) {
        called = format!("{n:02} {called}");
    }
    let refs: Vec<&Path> = files.iter().map(|f| f.as_path()).collect();
    let (made, ending) = match wish.kind {
        Kind::Video(_) => {
            let made = work.join(format!("made{run}.mp4"));
            mp4::join(&refs, &made).ok_or("Picture and sound could not be joined.")?;
            (made, "mp4")
        }
        Kind::Sound(rate) => {
            let (made, raw) = (work.join(format!("made{run}.mp3")), work.join(format!("raw{run}.mp3")));
            os::to_mp3(refs[0], &raw, rate).ok_or("The sound could not be turned into an MP3.")?;
            let artist = v["artist"].as_str().or(v["uploader"].as_str()).unwrap_or_default();
            let mut file = std::fs::File::create(&made).map_err(full)?;
            std::io::Write::write_all(&mut file, &mp4::tag(title, artist)).map_err(full)?;
            std::io::copy(&mut std::fs::File::open(&raw).map_err(full)?, &mut file).map_err(full)?;
            let _ = std::fs::remove_file(raw);
            (made, "mp3")
        }
    };
    let mut to = folder.join(format!("{called}.{ending}"));
    let mut n = 1;
    while to.exists() {
        to = folder.join(format!("{called} ({n}).{ending}"));
        n += 1;
    }
    // Another disk needs a copy.
    if std::fs::rename(&made, &to).is_err() {
        let copied = std::fs::copy(&made, &to);
        let _ = std::fs::remove_file(&made);
        if copied.is_err() {
            let _ = std::fs::remove_file(&to);
            return Err(FULL.into());
        }
    }
    Ok(to)
}
fn short(s: &str, most: usize) -> String {
    if s.chars().count() > most {
        s.chars().take(most - 1).chain(Some('…')).collect()
    } else {
        s.into()
    }
}
// A title may hold anything. A name for a file on Windows and Linux may not.
fn name(title: &str, other: &str) -> String {
    let s: String = title
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .map(|c| if "<>:\"/\\|?*".contains(c) { ' ' } else { c })
        .collect();
    let mut out = String::new();
    for word in s.split_whitespace() {
        // Counted in bytes, because Linux does.
        if out.len() + word.len() > 150 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out += word;
    }
    let out = out.trim_matches(['.', ' ']);
    let first = out.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let device = matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || first.len() == 4 && (first.starts_with("COM") || first.starts_with("LPT")) && first.ends_with(|c: char| c.is_ascii_digit());
    match out {
        "" => other.into(),
        _ if device => format!("{other} {out}"),
        _ => out.into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PLabc_1&index=2";
    #[test]
    fn reads_orders() {
        let w = wish("mp4/1080/one", PAGE).unwrap();
        assert_eq!((w.url.as_str(), w.kind, w.whole), ("https://www.youtube.com/watch?v=aqz-KE-bpKQ", Kind::Video(1080), false));
        assert_eq!(wish("mp3/320/all", PAGE).unwrap().url, "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PLabc_1");
        for (order, page) in [
            ("mp3/111/one", PAGE),
            ("mp4/x/one", PAGE),
            ("mp4/1080/one", "https://evil.example/watch?v=aqz-KE-bpKQ"),
            ("mp4/1080/one", "https://www.youtube.com/watch?v=--%20x"),
            ("mp4/1080/one", "https://www.youtube.com/feed"),
            ("mp4/1080/all", "https://www.youtube.com/watch?v=aqz-KE-bpKQ"),
        ] {
            assert_eq!(wish(order, page), None, "{order} {page}");
        }
    }
    #[test]
    fn names_files() {
        assert_eq!(name("AC/DC: \"Live\"?  <2026>", "x"), "AC DC Live 2026");
        assert_eq!(name("..\u{202e}//..", "x"), "x");
        assert_eq!(name("con.test", "x"), "x con.test");
        assert!(name(&"ä".repeat(90).chars().map(|c| format!("{c} ")).collect::<String>(), "x").len() <= 150);
        assert_eq!(name(&"a".repeat(300), "Video"), "Video");
    }
    #[test]
    fn reads_the_release() {
        let hex = "Ab".repeat(32);
        let text = |tag: &str| format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"yt-dlp","digest":"sha256:{hex}"}}]}}"#);
        assert_eq!(asset(&text("2026.12.12"), "yt-dlp"), Some(("2026.12.12".into(), "ab".repeat(32))));
        assert_eq!(asset(&text("2026/../x"), "yt-dlp"), None);
        assert_eq!(asset(&text("2026.12.12"), "other"), None);
    }
    #[test]
    fn explains_problems() {
        assert!(!explain("ERROR: [youtube] x: Private video. Sign in").0);
        assert!(explain("ERROR: nsig extraction failed").0);
    }
    // VZ_GRAB holds an address and an order, for example "https://www.youtube.com/watch?v=x mp3/192/one".
    #[test]
    #[ignore = "downloads from YouTube"]
    fn live_download() {
        let text = std::env::var("VZ_GRAB").unwrap();
        let (page, order) = text.split_once(' ').unwrap();
        start(wish(order, page).unwrap());
        let mut last = String::new();
        while busy() {
            std::thread::sleep(Duration::from_millis(100));
            let now = rows().first().map(|r| format!("{} | {}", r.name, r.detail())).unwrap_or_default();
            if now != last {
                eprintln!("{now}");
                last = now;
            }
        }
        eprintln!("{:?} {:?}", rows(), news());
        assert!(rows().is_empty());
    }
}
