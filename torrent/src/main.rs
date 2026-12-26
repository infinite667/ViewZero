#![windows_subsystem = "windows"]
// ViewZero's torrent downloader. The browser starts it for the first torrent and talks to it
// over a private pipe, one JSON object per line. It ends when the browser closes the pipe.
// It never listens for incoming connections and never uploads.
use anyhow::{anyhow, bail, Context, Result};
use librqbit::{
    api::TorrentIdOrHash, AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig,
    ListOnlyResponse, ManagedTorrent, Session, SessionOptions,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{BufRead, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

struct Ready {
    handle: Arc<ManagedTorrent>,
    // What the person opens: the only file, or the folder that holds the files.
    path: PathBuf,
    files: Vec<PathBuf>,
    folder: PathBuf,
    // The saved torrent file. A later start continues from it.
    saved: Option<PathBuf>,
    _lock: Option<File>,
}
#[derive(Default)]
struct Item {
    ready: Option<Ready>,
    search: Option<tokio::task::JoinHandle<()>>,
    error: Option<String>,
    paused: bool,
    marked: bool,
}
type Items = Arc<Mutex<BTreeMap<u64, Item>>>;
struct Places {
    downloads: PathBuf,
    state: Option<PathBuf>,
}

fn main() {
    // Libraries of Windows come from Windows only, never from the folder of the program.
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetDefaultDllDirectories(flags: u32) -> i32;
        }
        unsafe { SetDefaultDllDirectories(0x800) };
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(4)
        .enable_all()
        .build()
        .expect("runtime");
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let Some(downloads) = args.next() else { return };
    let places = Arc::new(Places {
        downloads: downloads.clone(),
        state: args.next(),
    });
    let session = match runtime.block_on(Session::new_with_opts(downloads, options())) {
        Ok(s) => s,
        Err(e) => {
            say(&json!({"fatal": format!("{e:#}")}));
            return;
        }
    };
    let items = Items::default();
    let view = items.clone();
    runtime.spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            report(&view);
        }
    });
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if let Ok(order) = serde_json::from_str::<Value>(&line) {
            obey(&runtime, &session, &items, &places, &order);
        }
    }
    runtime.block_on(async {
        let _ = tokio::time::timeout(Duration::from_secs(3), session.stop()).await;
    });
    std::process::exit(0);
}
fn options() -> SessionOptions {
    SessionOptions {
        dht: Some(DhtSessionConfig {
            persistence: None,
            ..Default::default()
        }),
        listen: None,
        disable_local_service_discovery: true,
        disable_upload: true,
        peer_limit: Some(60),
        client_name_and_version: Some(concat!("ViewZero ", env!("CARGO_PKG_VERSION")).into()),
        ..Default::default()
    }
}
fn say(v: &Value) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{v}").and_then(|_| out.flush()).is_err() {
        // The browser is gone.
        std::process::exit(0);
    }
}
fn obey(
    rt: &tokio::runtime::Runtime,
    session: &Arc<Session>,
    items: &Items,
    places: &Arc<Places>,
    order: &Value,
) {
    let Some(key) = order["key"].as_u64() else { return };
    match order["do"].as_str().unwrap_or_default() {
        "add" => {
            let source = order["source"].as_str().unwrap_or_default().to_string();
            let folder = order["folder"].as_str().filter(|f| !f.is_empty()).map(PathBuf::from);
            let (session, list, places) = (session.clone(), items.clone(), places.clone());
            // Held until the task is stored, so the task cannot finish before its item exists.
            let mut all = items.lock().unwrap();
            // A magnet link has no file list yet, so this can take a while.
            let task = rt.spawn(async move {
                let result = add(&session, &places, &source, folder).await;
                let mut late = None;
                match (list.lock().unwrap().get_mut(&key), result) {
                    (Some(item), Ok(r)) => item.ready = Some(r),
                    (Some(item), Err(e)) => item.error = Some(format!("{e:#}")),
                    (None, Ok(r)) => late = Some(r),
                    _ => {}
                }
                // It was cancelled in the last moment.
                if let Some(r) = late {
                    let _ = session.delete(TorrentIdOrHash::Id(r.handle.id()), true).await;
                }
            });
            all.insert(
                key,
                Item {
                    search: Some(task),
                    ..Default::default()
                },
            );
        }
        "pause" | "resume" => {
            let pause = order["do"] == "pause";
            let handle = items.lock().unwrap().get_mut(&key).and_then(|i| {
                i.paused = pause;
                i.ready.as_ref().map(|r| r.handle.clone())
            });
            if let Some(h) = handle {
                let _ = rt.block_on(async {
                    if pause {
                        session.pause(&h).await
                    } else {
                        session.unpause(&h).await
                    }
                });
            }
        }
        "remove" => {
            let Some(item) = items.lock().unwrap().remove(&key) else { return };
            if let Some(task) = item.search {
                task.abort();
            }
            if let Some(r) = item.ready {
                let files = order["files"] == true;
                let _ = rt.block_on(session.delete(TorrentIdOrHash::Id(r.handle.id()), files));
                if files {
                    remove_own(&r.folder, places);
                }
                if let Some(saved) = r.saved.filter(|_| order["keep"] != true) {
                    let _ = std::fs::remove_file(saved);
                }
            }
        }
        "discard" => {
            let source = order["source"].as_str().unwrap_or_default();
            let folder = order["folder"].as_str().unwrap_or_default();
            let _ = rt.block_on(discard(session, places, source, Path::new(folder)));
        }
        _ => {}
    }
}
// File names come from strangers. Accept only plain names that stay inside the folder.
fn plain(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    !name.is_empty()
        && name.len() < 250
        && !device
        && !name.ends_with(['.', ' '])
        && !name.contains(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c))
}
// Every torrent gets a folder of its own, named after the torrent or its only file.
fn own_folder(base: &Path, name: &str, files: &[PathBuf]) -> PathBuf {
    let stem = match files {
        [only] => only.file_stem().map(|s| s.to_string_lossy().into_owned()),
        _ => None,
    };
    let name = stem.as_deref().map_or(name, str::trim_end);
    free(base, if plain(name) { name } else { "Torrent" })
}
fn free(base: &Path, name: &str) -> PathBuf {
    let mut path = base.join(name);
    let mut n = 2;
    while path.exists() {
        path = base.join(format!("{name} ({n})"));
        n += 1;
    }
    path
}
fn names(list: &ListOnlyResponse) -> Result<Vec<PathBuf>> {
    let mut out = vec![];
    for f in list.info.iter_file_details() {
        if f.attrs().padding {
            continue;
        }
        if !f.filename.iter_components().all(|c| plain(&c)) {
            bail!("This torrent has a file name that is not allowed.");
        }
        out.push(f.filename.to_pathbuf());
    }
    if out.is_empty() {
        bail!("This torrent has no files.");
    }
    Ok(out)
}
// Deletes the unfinished files of a torrent from an earlier run.
async fn discard(session: &Arc<Session>, places: &Places, source: &str, folder: &Path) -> Result<()> {
    let look = AddTorrentOptions {
        list_only: true,
        ..Default::default()
    };
    let what = AddTorrent::from_bytes(std::fs::read(source)?);
    let AddTorrentResponse::ListOnly(list) = session.add_torrent(what, Some(look)).await? else {
        return Ok(());
    };
    let files = names(&list)?;
    // A lock means that another window is still downloading it.
    let _lock = lock(places, &list.info_hash.as_string())?;
    for f in &files {
        let _ = std::fs::remove_file(folder.join(f));
        let mut up = f.parent();
        while let Some(dir) = up.filter(|d| !d.as_os_str().is_empty()) {
            // Fails, as it should, while anything else is in there.
            let _ = std::fs::remove_dir(folder.join(dir));
            up = dir.parent();
        }
    }
    remove_own(folder, places);
    let _ = std::fs::remove_file(source);
    Ok(())
}
// Fails, as it should, while anything is left in there.
fn remove_own(folder: &Path, places: &Places) {
    if folder.parent() == Some(&places.downloads) {
        let _ = std::fs::remove_dir(folder);
    }
}
#[cfg(windows)]
fn lock(places: &Places, hash: &str) -> Result<Option<File>> {
    use std::os::windows::fs::OpenOptionsExt;
    let Some(state) = &places.state else { return Ok(None) };
    std::fs::create_dir_all(state)?;
    OpenOptions::new()
        .create(true)
        .write(true)
        .share_mode(0)
        // DELETE and GENERIC_WRITE, so that Windows can remove the file with its last handle.
        .access_mode(0x4001_0000)
        .custom_flags(0x0400_0000)
        .open(state.join(format!("{hash}.lock")))
        .map(Some)
        .map_err(|_| anyhow!("This torrent is already downloading."))
}
// Held until the file is closed, also when the program ends unexpectedly.
#[cfg(unix)]
fn lock(places: &Places, hash: &str) -> Result<Option<File>> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn flock(file: i32, operation: i32) -> i32;
    }
    let Some(state) = &places.state else { return Ok(None) };
    std::fs::create_dir_all(state)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(state.join(format!("{hash}.lock")))?;
    // Exclusive, and do not wait.
    if unsafe { flock(file.as_raw_fd(), 2 | 4) } != 0 {
        return Err(anyhow!("This torrent is already downloading."));
    }
    Ok(Some(file))
}
async fn add(
    session: &Arc<Session>,
    places: &Places,
    source: &str,
    folder: Option<PathBuf>,
) -> Result<Ready> {
    let what = if source.starts_with("magnet:?") {
        AddTorrent::from_url(source)
    } else {
        AddTorrent::from_bytes(std::fs::read(source).context("The torrent file is missing")?)
    };
    let look = AddTorrentOptions {
        list_only: true,
        ..Default::default()
    };
    let AddTorrentResponse::ListOnly(list) = session.add_torrent(what, Some(look)).await? else {
        bail!("This torrent is already in the list.");
    };
    let files = names(&list)?;
    let name = list.info.name().map(|n| n.to_string()).filter(|n| plain(n));
    let again = folder.is_some();
    // A new torrent never shares a name with something that is already there.
    let folder = folder
        .unwrap_or_else(|| own_folder(&places.downloads, name.as_deref().unwrap_or("Torrent"), &files));
    let hash = list.info_hash.as_string();
    let lock = lock(places, &hash)?;
    let mut saved = None;
    if let Some(state) = &places.state {
        let file = state.join(format!("{hash}.torrent"));
        std::fs::write(&file, &list.torrent_bytes)?;
        saved = Some(file);
    }
    let options = AddTorrentOptions {
        output_folder: Some(folder.to_string_lossy().into_owned()),
        // Only true to go on with files from an earlier run. Finished pieces are checked first.
        overwrite: again,
        initial_peers: Some(list.seen_peers.clone()),
        ..Default::default()
    };
    let what = AddTorrent::from_bytes(list.torrent_bytes.clone());
    let handle = session
        .add_torrent(what, Some(options))
        .await?
        .into_handle()
        .ok_or_else(|| anyhow!("This torrent could not be started."))?;
    let path = match &files[..] {
        [only] => folder.join(only),
        _ => folder.clone(),
    };
    Ok(Ready {
        handle,
        path,
        files: files.iter().map(|f| folder.join(f)).collect(),
        folder,
        saved,
        _lock: lock,
    })
}
fn report(items: &Items) {
    let mut out = vec![];
    for (key, item) in items.lock().unwrap().iter_mut() {
        let mut row = json!({"key": key, "state": "search"});
        if let Some(e) = &item.error {
            row["state"] = "error".into();
            row["error"] = e.clone().into();
        } else if let Some(r) = &item.ready {
            let s = r.handle.stats();
            row["name"] = r.handle.name().into();
            row["path"] = r.path.to_string_lossy().into();
            row["folder"] = r.folder.to_string_lossy().into();
            row["saved"] = r.saved.as_ref().map(|p| p.to_string_lossy()).into();
            row["done"] = s.progress_bytes.into();
            row["total"] = s.total_bytes.into();
            row["state"] = match &s.error {
                Some(_) => "error",
                None if s.finished => "finished",
                None => "active",
            }
            .into();
            row["error"] = s.error.into();
            if let Some(live) = s.live {
                row["rate"] = ((live.download_speed.mbps * 1048576.) as u64).into();
                row["peers"] = live.snapshot.peer_stats.live.into();
            }
            if s.finished && !item.marked {
                item.marked = true;
                r.files.iter().for_each(|f| mark(f));
            }
        }
        out.push(row);
    }
    if !out.is_empty() {
        say(&json!({"torrents": out}));
    }
}
// Linux never runs a downloaded file by itself, so there is nothing to mark.
#[cfg(not(windows))]
fn mark(_: &Path) {}
// Windows warns before it runs a file with this mark, as it does for any other download.
#[cfg(windows)]
fn mark(file: &Path) {
    let mut name = file.as_os_str().to_owned();
    name.push(":Zone.Identifier");
    let _ = std::fs::write(name, "[ZoneTransfer]\r\nZoneId=3\r\n");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_plain_names() {
        for good in ["Sintel.mp4", "a b.txt", "Ünï.iso", "console.log"] {
            assert!(plain(good), "{good}");
        }
        for bad in [
            "", "..", ".", "C:", "C:evil", "a/b", r"a\b", "nul", "con.txt", "COM1.exe", "x:Zone",
            "end.", "end ", "a\nb",
        ] {
            assert!(!plain(bad), "{bad:?}");
        }
    }
    #[test]
    fn never_reuses_a_name() {
        let base = std::env::temp_dir().join(format!("viewzero-torrent-{}", std::process::id()));
        std::fs::create_dir_all(base.join("Film")).unwrap();
        assert_eq!(free(&base, "Film"), base.join("Film (2)"));
        assert_eq!(free(&base, "Other"), base.join("Other"));
        let one = [PathBuf::from("Song.mp3")];
        let two = [PathBuf::from("a.txt"), PathBuf::from("b.txt")];
        assert_eq!(own_folder(&base, "Song.mp3", &one), base.join("Song"));
        assert_eq!(own_folder(&base, "Film", &two), base.join("Film (2)"));
        assert_eq!(own_folder(&base, "x", &["CON.mp3".into()]), base.join("Torrent"));
        std::fs::remove_dir_all(base).unwrap();
    }
}
