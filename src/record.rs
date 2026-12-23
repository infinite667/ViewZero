// Records the page area to an MP4 with the encoder and sound capture built into Windows.
// Everything runs on its own thread, so a slow disk never holds up browsing.
use super::*;
use std::{
    mem::ManuallyDrop,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicI32, Ordering::Relaxed},
        mpsc, Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::{
    core::{factory, implement, Error, IUnknown, Ref, HRESULT},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{HMODULE, POINT as Spot, RECT as Area},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, IDXGIDevice},
            Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::ClientToScreen as to_screen,
        },
        Media::{Audio::*, MediaFoundation::*},
        System::{
            Com::StructuredStorage::PROPVARIANT,
            Variant::VT_BLOB,
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
    },
};

const RATE: u32 = 48000;
const FPS: u32 = 30;
const SECOND: i64 = 10_000_000;
pub const DONE: u32 = WM_APP + 10;
// Where the page begins inside the window. It is zero in full screen.
pub static PAGE_TOP: AtomicI32 = AtomicI32::new(0);
// What the developer tools take from the right side.
pub static PAGE_LEFT: AtomicI32 = AtomicI32::new(0);
pub static PAGE_SIDE: AtomicI32 = AtomicI32::new(0);

struct Job {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}
thread_local! {
    static JOB: RefCell<Option<Job>> = const { RefCell::new(None) };
}
pub fn active() -> bool {
    JOB.with_borrow(|j| j.is_some())
}
pub fn toggle() {
    if active() {
        JOB.with_borrow(|j| j.as_ref().unwrap().stop.store(true, Relaxed));
        return;
    }
    let Some(page) = actions::page() else {
        actions::alert("Open a page to record it.");
        return;
    };
    // Sound comes from the page engine, which runs as a separate process.
    let mut engine = 0;
    unsafe {
        let _ = page.BrowserProcessId(&mut engine);
    }
    // Some editions of Windows leave out the media features.
    let ready = ["mfplat.dll", "mfreadwrite.dll", "d3d11.dll"].iter().all(|n| unsafe {
        !windows_sys::Win32::System::LibraryLoader::LoadLibraryExW(
            wide(n).as_ptr(),
            null_mut(),
            0x800,
        )
        .is_null()
    });
    if !ready {
        actions::alert("This edition of Windows has no video recorder. Install the Media Feature Pack from Windows optional features, then try again.");
        return;
    }
    let Some(path) = actions::media_file(true) else {
        actions::alert("Could not create the ViewZero folder in Videos.");
        return;
    };
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let win = hwnd() as usize;
    let thread = std::thread::spawn(move || {
        let result = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let r = record(win as HWND, engine, &path, &flag);
            CoUninitialize();
            r
        };
        let code = match result {
            Ok(true) => 1,
            Ok(false) => 2,
            Err(e) => {
                #[cfg(debug_assertions)]
                eprintln!("recording failed: {e:?}");
                let _ = e;
                let _ = std::fs::remove_file(&path);
                0
            }
        };
        unsafe {
            PostMessageW(win as HWND, DONE, code, 0);
        }
    });
    JOB.set(Some(Job { stop, thread }));
    redraw();
}
// Called when the recorder reports back.
pub fn finished(code: usize) {
    if let Some(j) = JOB.take() {
        let _ = j.thread.join();
    }
    redraw();
    match code {
        1 => site::tell("Recording saved in Videos\\ViewZero"),
        2 => site::tell("Recording saved without sound"),
        _ => actions::alert("The recording could not be saved. Check that the disk has free space and that your graphics driver is up to date."),
    }
}
// Closing the window must not leave a broken file behind.
pub fn finish_now() {
    if let Some(j) = JOB.take() {
        j.stop.store(true, Relaxed);
        let _ = j.thread.join();
    }
}

fn missing() -> Error {
    Error::from_hresult(HRESULT(0x80004005u32 as i32))
}
unsafe fn page_area(win: HWND) -> Option<Area> {
    let h = Window(win);
    let mut frame = Area::default();
    DwmGetWindowAttribute(
        h,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        (&mut frame as *mut Area).cast(),
        std::mem::size_of::<Area>() as u32,
    )
    .ok()?;
    let mut client = RECT::default();
    if IsIconic(win) != 0 || GetClientRect(win, &mut client) == 0 {
        return None;
    }
    let mut at = Spot::default();
    let _ = to_screen(h, &mut at);
    let (x, y) = (at.x - frame.left, at.y - frame.top);
    let top = PAGE_TOP.load(Relaxed);
    // Leave out the thin window border around the page.
    let edge = if top == 0 || IsZoomed(win) != 0 { 0 } else { 2 };
    Some(Area {
        left: (x + PAGE_LEFT.load(Relaxed)).max(0) + edge,
        top: (y + top).max(0),
        right: x + client.right - edge - PAGE_SIDE.load(Relaxed),
        bottom: y + client.bottom - edge,
    })
}
// Keep the page's shape. Bars fill the rest when the window changes size.
fn fit(sw: i32, sh: i32, w: i32, h: i32) -> Area {
    let (sw, sh, wl, hl) = (sw.max(1) as i64, sh.max(1) as i64, w as i64, h as i64);
    let (dw, dh) = if sw * hl > sh * wl {
        (wl, (sh * wl / sw).max(2))
    } else {
        ((sw * hl / sh).max(2), hl)
    };
    let (x, y) = ((wl - dw) / 2, (hl - dh) / 2);
    Area {
        left: x as i32,
        top: y as i32,
        right: (x + dw) as i32,
        bottom: (y + dh) as i32,
    }
}
// H.264 needs even sizes. Very large pages are scaled down to keep files small.
fn output_size(w: i32, h: i32) -> (i32, i32) {
    let (w, h) = (w.max(128), h.max(128));
    let (mut a, mut b) = (w, h);
    if a > 1920 {
        (a, b) = (1920, h * 1920 / w);
    }
    if b > 1200 {
        (a, b) = (w * 1200 / h, 1200);
    }
    (a.max(128) & !1, b.max(128) & !1)
}
fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

struct Media;
impl Media {
    unsafe fn start() -> WinResult<Self> {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        Ok(Self)
    }
}
impl Drop for Media {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}
struct Capture(Direct3D11CaptureFramePool, GraphicsCaptureSession);
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.1.Close();
        let _ = self.0.Close();
    }
}

// Ok(true) has sound. Ok(false) is video only.
unsafe fn record(win: HWND, engine: u32, path: &Path, stop: &AtomicBool) -> WinResult<bool> {
    let _media = Media::start()?;
    let (mut device, mut context) = (None, None);
    D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        HMODULE::default(),
        D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        Some(&mut context),
    )?;
    let device: ID3D11Device = device.ok_or_else(missing)?;
    let context: ID3D11DeviceContext = context.ok_or_else(missing)?;
    let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
    let (mut token, mut manager) = (0, None);
    MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
    let manager = manager.ok_or_else(missing)?;
    manager.ResetDevice(&device, token)?;

    let area = page_area(win).ok_or_else(missing)?;
    let (w, h) = output_size(area.right - area.left, area.bottom - area.top);

    // Video processor: crops, scales and converts on the graphics card.
    let video: ID3D11VideoDevice = device.cast()?;
    let blend: ID3D11VideoContext1 = context.cast()?;
    let rate = DXGI_RATIONAL {
        Numerator: FPS,
        Denominator: 1,
    };
    let modes = video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
        InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
        InputFrameRate: rate,
        InputWidth: w as u32,
        InputHeight: h as u32,
        OutputFrameRate: rate,
        OutputWidth: w as u32,
        OutputHeight: h as u32,
        Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
    })?;
    let processor = video.CreateVideoProcessor(&modes, 0)?;
    blend.VideoProcessorSetStreamColorSpace1(
        &processor,
        0,
        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
    );
    blend.VideoProcessorSetOutputColorSpace1(
        &processor,
        DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
    );
    blend.VideoProcessorSetStreamFrameFormat(&processor, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
    blend.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);

    // The MP4 file: H.264 video and AAC sound.
    let mut attributes = None;
    MFCreateAttributes(&mut attributes, 3)?;
    let attributes = attributes.ok_or_else(missing)?;
    attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
    attributes.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
    attributes.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
    let name = wide(&path.to_string_lossy());
    let writer = MFCreateSinkWriterFromURL(PCWSTR(name.as_ptr()), None, &attributes)?;
    let picture = |format| -> WinResult<IMFMediaType> {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, format)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pair(w as u32, h as u32))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pair(FPS, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(t)
    };
    let encoded = picture(&MFVideoFormat_H264)?;
    let bits = (w as u32 * h as u32 * 4).clamp(1_500_000, 8_000_000);
    encoded.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
    encoded.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
    let raw = picture(&MFVideoFormat_NV12)?;
    let video_stream = writer.AddStream(&encoded)?;
    writer.SetInputMediaType(video_stream, &raw, None)?;

    let mut sound = Sound::open(engine).ok();
    if let Some(s) = &mut sound {
        let voice = |format, bytes: u32| -> WinResult<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, format)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
            Ok(t)
        };
        let pcm = voice(&MFAudioFormat_PCM, RATE * 4)?;
        pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        s.stream = writer.AddStream(&voice(&MFAudioFormat_AAC, 20000)?)?;
        writer.SetInputMediaType(s.stream, &pcm, None)?;
    }
    writer.BeginWriting()?;

    // Reuses a small set of textures instead of allocating one for each frame.
    let mut pool = null_mut();
    MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut pool)?;
    let pool = IMFVideoSampleAllocatorEx::from_raw(pool);
    pool.SetDirectXManager(&manager)?;
    let mut options = None;
    MFCreateAttributes(&mut options, 1)?;
    let options = options.ok_or_else(missing)?;
    options.SetUINT32(
        &MF_SA_D3D11_BINDFLAGS,
        (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
    )?;
    pool.InitializeSampleAllocatorEx(4, 24, &options, &raw)?;

    let surface: IDirect3DDevice =
        CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
    let item: GraphicsCaptureItem =
        factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(Window(win))?;
    let mut size = item.Size()?;
    let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
    let frames = Direct3D11CaptureFramePool::CreateFreeThreaded(&surface, format, 2, size)?;
    let session = frames.CreateCaptureSession(&item)?;
    let capture = Capture(frames, session);
    // Windows 11 can leave out its coloured border. Older versions keep it.
    let _ = capture.1.SetIsBorderRequired(false);
    capture.1.StartCapture()?;

    let clock = Instant::now();
    if let Some(s) = &sound {
        s.client.Start()?;
    }
    let mut last: Option<(IMFMediaBuffer, i64)> = None;
    let step = SECOND / FPS as i64;
    let send = |buffer: &IMFMediaBuffer, at: i64| -> WinResult<()> {
        let sample = MFCreateSample()?;
        sample.AddBuffer(buffer)?;
        sample.SetSampleTime(at)?;
        sample.SetSampleDuration(step)?;
        writer.WriteSample(video_stream, &sample)
    };
    let mut next = 0u64;
    // Holding the pool's sample keeps its texture from being reused too early.
    let mut held: Option<IMFSample> = None;
    loop {
        let ending = stop.load(Relaxed) || IsWindow(win) == 0;
        let now = clock.elapsed().as_nanos() as i64 / 100;
        let mut frame = None;
        while let Ok(f) = capture.0.TryGetNextFrame() {
            frame = Some(f);
        }
        if let (Some(f), Some(area)) = (&frame, page_area(win)) {
            let texture: ID3D11Texture2D = f
                .Surface()?
                .cast::<IDirect3DDxgiInterfaceAccess>()?
                .GetInterface()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            let area = Area {
                left: area.left,
                top: area.top,
                right: area.right.min(desc.Width as i32),
                bottom: area.bottom.min(desc.Height as i32),
            };
            if area.right - area.left > 1 && area.bottom - area.top > 1 {
                let sample = pool.AllocateSample()?;
                let buffer = sample.GetBufferByIndex(0)?;
                let part: IMFDXGIBuffer = buffer.cast()?;
                let mut target = null_mut();
                part.GetResource(&ID3D11Texture2D::IID, &mut target)?;
                let target = ID3D11Texture2D::from_raw(target);
                let mut out = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2DARRAY,
                    ..Default::default()
                };
                out.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_VPOV {
                    MipSlice: 0,
                    FirstArraySlice: part.GetSubresourceIndex()?,
                    ArraySize: 1,
                };
                let mut view_out = None;
                video.CreateVideoProcessorOutputView(&target, &modes, &out, Some(&mut view_out))?;
                let mut view_in = None;
                video.CreateVideoProcessorInputView(
                    &texture,
                    &modes,
                    &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                        ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                        ..Default::default()
                    },
                    Some(&mut view_in),
                )?;
                let place = fit(area.right - area.left, area.bottom - area.top, w, h);
                blend.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&area));
                blend.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&place));
                let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                    Enable: true.into(),
                    pInputSurface: ManuallyDrop::new(view_in),
                    ..Default::default()
                };
                let drawn = blend.VideoProcessorBlt(
                    &processor,
                    view_out.as_ref().ok_or_else(missing)?,
                    0,
                    std::slice::from_ref(&stream),
                );
                ManuallyDrop::drop(&mut stream.pInputSurface);
                drawn?;
                let d2: IMF2DBuffer = buffer.cast()?;
                buffer.SetCurrentLength(d2.GetContiguousLength()?)?;
                send(&buffer, now)?;
                last = Some((buffer, now));
                held = Some(sample);
            }
            let fresh = f.ContentSize()?;
            if fresh.Width != size.Width || fresh.Height != size.Height {
                size = fresh;
                drop(frame);
                capture.0.Recreate(&surface, format, 2, size)?;
            }
        } else if let Some((buffer, at)) = &mut last {
            // A still page sends no frames. Repeat the last one now and then.
            if now - *at > SECOND / 4 || ending {
                send(buffer, now)?;
                *at = now;
            }
        }
        if let Some(s) = &mut sound {
            // Losing the sound device should not cost the video.
            if !s.failed && s.pump(&writer, now, ending).is_err() {
                s.failed = true;
            }
            if s.failed {
                s.silence(&writer, now)?;
            }
        }
        if ending {
            break;
        }
        next += 1;
        let due = Duration::from_nanos(next * 1_000_000_000 / FPS as u64);
        match due.checked_sub(clock.elapsed()) {
            Some(wait) => std::thread::sleep(wait),
            None => next = (clock.elapsed().as_nanos() as u64) * FPS as u64 / 1_000_000_000,
        }
    }
    drop(capture);
    if last.is_none() {
        return Err(missing());
    }
    writer.Finalize()?;
    drop(held);
    Ok(sound.is_some_and(|s| !s.failed))
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> WinResult<()> {
        let _ = self.0.send(());
        Ok(())
    }
}
// Sound from this window's pages only, never the microphone or other programs.
struct Sound {
    client: IAudioClient,
    reader: IAudioCaptureClient,
    stream: u32,
    written: i64,
    failed: bool,
}
impl Sound {
    unsafe fn open(process: u32) -> WinResult<Self> {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            ..Default::default()
        };
        params.Anonymous.ProcessLoopbackParams = AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
            TargetProcessId: process,
            ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
        };
        // The value borrows `params`, so Windows must not free it.
        let mut value = ManuallyDrop::new(PROPVARIANT::default());
        let inner = &mut *value.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob.cbSize = std::mem::size_of_val(&params) as u32;
        inner.Anonymous.blob.pBlobData = (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast();
        let (tx, rx) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Activated(tx).into();
        let work = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*value),
            &handler,
        )?;
        rx.recv_timeout(Duration::from_secs(3)).map_err(|_| missing())?;
        let (mut code, mut client) = (HRESULT(0), None::<IUnknown>);
        work.GetActivateResult(&mut code, &mut client)?;
        code.ok()?;
        let client: IAudioClient = client.ok_or_else(missing)?.cast()?;
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            SECOND / 2,
            0,
            &format,
            None,
        )?;
        let reader = client.GetService()?;
        Ok(Self {
            client,
            reader,
            stream: 0,
            written: 0,
            failed: false,
        })
    }
    unsafe fn write(&mut self, writer: &IMFSinkWriter, data: Option<*const u8>, frames: u32) -> WinResult<()> {
        let bytes = frames * 4;
        let buffer = MFCreateMemoryBuffer(bytes)?;
        let mut to = null_mut();
        buffer.Lock(&mut to, None, None)?;
        match data {
            Some(from) => std::ptr::copy_nonoverlapping(from, to, bytes as usize),
            None => std::ptr::write_bytes(to, 0, bytes as usize),
        }
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(self.written * SECOND / RATE as i64)?;
        sample.SetSampleDuration(frames as i64 * SECOND / RATE as i64)?;
        self.written += frames as i64;
        writer.WriteSample(self.stream, &sample)
    }
    // Fill up to `now`, in pieces of at most a second.
    unsafe fn silence(&mut self, writer: &IMFSinkWriter, now: i64) -> WinResult<()> {
        loop {
            let gap = now * RATE as i64 / SECOND - self.written;
            if gap < RATE as i64 / 100 {
                return Ok(());
            }
            self.write(writer, None, gap.min(RATE as i64) as u32)?;
        }
    }
    unsafe fn pump(&mut self, writer: &IMFSinkWriter, now: i64, ending: bool) -> WinResult<()> {
        while self.reader.GetNextPacketSize()? > 0 {
            let (mut data, mut frames, mut flags) = (null_mut(), 0, 0);
            self.reader.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            // Pages that were quiet send nothing. Keep the sound in step with the picture.
            let start = now - frames as i64 * SECOND / RATE as i64;
            let late = start * RATE as i64 / SECOND - self.written;
            let result = (|| {
                if late > RATE as i64 / 10 {
                    self.silence(writer, start)?;
                }
                let quiet = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                if frames == 0 {
                    return Ok(());
                }
                self.write(writer, (!quiet).then_some(data as *const u8), frames)
            })();
            self.reader.ReleaseBuffer(frames)?;
            result?;
        }
        // The file can only be laid out when both tracks advance.
        let behind = now * RATE as i64 / SECOND - self.written;
        if ending || behind > RATE as i64 / 2 {
            self.silence(writer, if ending { now } else { now - SECOND / 5 })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        assert_eq!(output_size(1141, 675), (1140, 674));
        assert_eq!(output_size(3840, 2160), (1920, 1080));
        assert_eq!(output_size(1000, 2400), (500, 1200));
        assert_eq!(output_size(10, 10), (128, 128));
    }
    #[test]
    fn keeps_shape() {
        let r = fit(1000, 500, 1000, 1000);
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 250, 1000, 750));
        let r = fit(500, 1000, 1000, 1000);
        assert_eq!((r.left, r.top, r.right, r.bottom), (250, 0, 750, 1000));
    }
}
