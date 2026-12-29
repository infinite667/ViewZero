// What grab.rs needs from Windows, and the way from the page to it and back to the window.
use super::*;
use std::{
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::Arc,
};
use windows::{
    core::{Interface, PCWSTR},
    Win32::Media::MediaFoundation::*,
};
use windows_sys::Win32::{Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE}, System::JobObjects::*};
pub const CHANGED: u32 = WM_APP + 24;
pub const QJS: (&str, &str) = ("qjs-windows-x86_64.exe", "b1315b129faab4fd7fa466946289f33446917476e86cbb5ad523124318e6628c");
// Windows itself reads this one.
pub const SOUND: &str = "ba[ext=m4a][audio_channels<=2]/ba[ext=m4a]";
// The numbers of these downloads begin here in the list of all downloads.
pub const FIRST: usize = 1 << 30;

pub fn ytdlp() -> &'static str {
    "yt-dlp.exe"
}
pub fn home() -> PathBuf {
    profiles::root().join("Tools")
}
pub fn downloads() -> Option<PathBuf> {
    torrent::downloads()
}
pub fn runnable(_: &Path) {}
pub fn program(file: &Path) -> Command {
    Command::new(file)
}
pub fn spawn(c: &mut Command) -> std::io::Result<Child> {
    c.creation_flags(0x0800_0000).spawn()
}
pub fn get(host: &str, route: &str, most: usize) -> Option<Vec<u8>> {
    unsafe { lists::download(host, 443, route, true, most, &|_| {}) }
}
pub fn sha256(data: &[u8]) -> Option<String> {
    let mut hash = [0u8; 32];
    let code = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, data.as_ptr(), data.len() as u32, hash.as_mut_ptr(), 32)
    };
    (code == 0).then(|| hash.iter().map(|b| format!("{b:02x}")).collect())
}
pub fn teller() -> Box<dyn Fn() + Send + Sync> {
    let window = hwnd() as usize;
    Box::new(move || unsafe {
        PostMessageW(window as HWND, CHANGED, 0, 0);
    })
}
// yt-dlp starts more programs. They all end together, also when ViewZero itself ends.
struct Handle(usize);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0 as HANDLE) };
    }
}
#[derive(Clone)]
pub struct Group(Arc<Handle>);
impl Group {
    pub fn of(child: &Child) -> Self {
        unsafe {
            let job = CreateJobObjectW(null(), null());
            let mut rules: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            rules.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of_val(&rules) as u32;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&rules as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size);
            AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
            Self(Arc::new(Handle(job as usize)))
        }
    }
    pub fn end(&self) {
        unsafe { TerminateJobObject(self.0 .0 as HANDLE, 1) };
    }
}
// Windows has an MP3 encoder of its own.
pub fn to_mp3(from: &Path, to: &Path, rate: u32) -> Option<()> {
    // Its reader wants a file without fragments.
    let whole = to.with_extension("whole.m4a");
    crate::mp4::join(&[from], &whole)?;
    let done = unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let done = MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|_| {
            let done = encode(&whole, to, rate);
            let _ = MFShutdown();
            done
        });
        if com.is_ok() {
            CoUninitialize();
        }
        done
    };
    let _ = std::fs::remove_file(whole);
    done.ok()
}
unsafe fn encode(from: &Path, to: &Path, rate: u32) -> WinResult<()> {
    let name = |p: &Path| wide(&p.to_string_lossy());
    let reader = MFCreateSourceReaderFromURL(PCWSTR(name(from).as_ptr()), None)?;
    let sound = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    let pcm = MFCreateMediaType()?;
    pcm.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    pcm.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
    pcm.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    reader.SetCurrentMediaType(sound, None, &pcm)?;
    let pcm = reader.GetCurrentMediaType(sound)?;
    let (hertz, channels) = (pcm.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, pcm.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?);
    let all = MFTranscodeGetAudioOutputAvailableTypes(&MFAudioFormat_MP3, MFT_ENUM_FLAG_ALL.0 as u32, None)?;
    let mut mp3 = None;
    let mut best = u32::MAX;
    for i in 0..all.GetElementCount()? {
        let t: IMFMediaType = all.GetElement(i)?.cast()?;
        let same = t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)? == hertz && t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? == channels;
        let away = t.GetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND)?.abs_diff(rate * 125);
        if same && away < best {
            best = away;
            mp3 = Some(t);
        }
    }
    let mp3 = mp3.ok_or(windows::core::Error::from(MF_E_INVALIDMEDIATYPE))?;
    let writer = MFCreateSinkWriterFromURL(PCWSTR(name(to).as_ptr()), None, None)?;
    let stream = writer.AddStream(&mp3)?;
    writer.SetInputMediaType(stream, &pcm, None)?;
    writer.BeginWriting()?;
    loop {
        let (mut flags, mut sample) = (0, None);
        reader.ReadSample(sound, 0, None, Some(&mut flags), None, Some(&mut sample))?;
        if let Some(s) = sample {
            writer.WriteSample(stream, &s)?;
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
    }
    writer.Finalize()
}

// ---- The page and the window
// The button below a video. YouTube never loads a second page, so once for each document is enough.
pub fn page(web: &ICoreWebView2, url: &str) {
    if crate::grab::here(url) && store::pref("youtube") {
        crate::grab::prepare();
        unsafe {
            let _ = web.ExecuteScript(
                PCWSTR(wide(crate::grab::SCRIPT).as_ptr()),
                &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
            );
        }
    }
}
pub fn order(order: &str, page: &str) {
    if let Some(wish) = crate::grab::wish(order, page).filter(|_| store::pref("youtube")) {
        crate::grab::start(wish);
        site::tell("The download has started. The button with the arrow shows how far it is.");
        redraw();
    }
}
pub fn news() {
    let (files, said) = crate::grab::news();
    for file in files {
        actions::finished(file.to_string_lossy().into_owned());
    }
    for text in said {
        site::tell(&text);
    }
    redraw();
}
#[cfg(test)]
mod tests {
    use super::*;
    // VZ_SOUND holds an .m4a file.
    #[test]
    #[ignore = "needs a file"]
    fn makes_an_mp3() {
        let from = PathBuf::from(std::env::var("VZ_SOUND").unwrap());
        for rate in [128, 320] {
            to_mp3(&from, &from.with_extension(format!("{rate}.mp3")), rate).unwrap();
        }
    }
}
