// Offline WebView2 integration. Synthetic responses keep the fixture off the network.
use super::*;
use std::sync::mpsc::channel;
use windows::core::w;
use windows_sys::Win32::UI::Shell::SHCreateMemStream;

unsafe fn page(env: &ICoreWebView2Environment, incognito: bool) -> View {
    let (tx, rx) = channel();
    let cb = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, ctrl| {
        let _ = tx.send(ctrl);
        Ok(())
    }));
    let e = env.cast::<ICoreWebView2Environment10>().unwrap();
    let opts = e.CreateCoreWebView2ControllerOptions().unwrap();
    if incognito {
        opts.SetProfileName(w!("ViewZeroPrivate")).unwrap();
    }
    opts.SetIsInPrivateModeEnabled(incognito).unwrap();
    e.CreateCoreWebView2ControllerWithOptions(Window(hwnd()), &opts, &cb)
        .unwrap();
    let ctrl = wait_with_pump(rx).unwrap().unwrap();
    let web = ctrl.CoreWebView2().unwrap();
    let mut actual = windows::core::BOOL::default();
    web.cast::<ICoreWebView2_13>()
        .unwrap()
        .Profile()
        .unwrap()
        .IsInPrivateModeEnabled(&mut actual)
        .unwrap();
    assert_eq!(actual.as_bool(), incognito);
    ctrl.SetBounds(Bounds {
        left: 0,
        top: 0,
        right: 640,
        bottom: 400,
    })
    .unwrap();
    ctrl.SetIsVisible(true).unwrap();
    let view = View {
        ctrl,
        web,
        id: 1,
        typed: Rc::default(),
        shield: Rc::default(),
    };
    view.shield.install(&view.web, 1).unwrap();
    let env = env.clone();
    let mut token = 0;
    view.web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move|_,args|{
        if let Some(a)=args{
            if a.Response().is_ok(){return Ok(())}
            let html=b"<html><body><img src='https://ads.doubleclick.net/viewzero-test.png'></body></html>";
            let stream=IStream::from_raw(SHCreateMemStream(html.as_ptr(),html.len() as u32));
            a.SetResponse(&env.CreateWebResourceResponse(&stream,200,w!("OK"),w!("Content-Type: text/html\r\nCache-Control: no-store"))?)?;
        }
        Ok(())
    })),&mut token).unwrap();
    let (tx, rx) = channel();
    view.web
        .add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                let _ = tx.send(());
                Ok(())
            })),
            &mut token,
        )
        .unwrap();
    view.navigate("https://viewzero.invalid/");
    wait_with_pump(rx).unwrap();
    assert_eq!(view.shield.count.get(), 1);
    view
}
unsafe fn script(v: &View, s: &str) -> String {
    let (tx, rx) = channel();
    v.web
        .ExecuteScript(
            PCWSTR(wide(s).as_ptr()),
            &ExecuteScriptCompletedHandler::create(Box::new(move |_, result| {
                let _ = tx.send(result);
                Ok(())
            })),
        )
        .unwrap();
    wait_with_pump(rx).unwrap()
}
#[test]
#[ignore = "requires a WebView2 runtime"]
fn private_and_filtering() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let win = CreateWindowExW(
            0,
            w!("STATIC").0,
            null(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            700,
            500,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        HWND_MAIN.set(win);
        ShowWindow(win, SW_SHOWNOACTIVATE);
        UpdateWindow(win);
        let (tx, rx) = channel();
        let path = std::env::temp_dir().join(format!("ViewZero-test-{}", std::process::id()));
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            PCWSTR(wide(&path.to_string_lossy()).as_ptr()),
            None,
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |_, env| {
                let _ = tx.send(env);
                Ok(())
            })),
        )
        .unwrap();
        let env = wait_with_pump(rx).unwrap().unwrap();
        let normal = page(&env, false);
        // What ViewZero does in a page must not look like a click, or the page could open tabs.
        let (tx, rx) = channel();
        login::evaluate(&normal.web, "navigator.userActivation.hasBeenActive", move |v| {
            let _ = tx.send(v);
        });
        assert_eq!(wait_with_pump(rx).unwrap(), false);
        assert_eq!(
            script(&normal, "document.cookie='mode=regular'; document.cookie"),
            "\"mode=regular\""
        );
        // Elsewhere nothing is taken out. On YouTube the adverts are gone before the page can read them.
        let ads = r#"(()=>{const s='{"adPlacements":[1],"videoDetails":{"title":"a"},"playerResponse":{"adSlots":[1],"x":2}}';const list={responseContext:{},a:[{adSlotRenderer:{}},{richItemRenderer:{content:{adSlotRenderer:{}}}},{richItemRenderer:{content:{video:1}}}],masthead:{adSlotRenderer:{}}};window.ytInitialPlayerResponse={playerAds:[1],x:3};return JSON.stringify([JSON.parse(s),window.ytInitialPlayerResponse,JSON.parse(JSON.stringify(list))])})()"#;
        assert!(script(&normal, ads).contains("adSlots"));
        let ((tx, rx), (again, back)) = (channel(), channel());
        normal
            .web
            .add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                    if tx.send(()).is_err() {
                        let _ = again.send(());
                    }
                    Ok(())
                })),
                &mut 0,
            )
            .unwrap();
        normal.navigate("https://www.youtube.com/watch?v=test");
        wait_with_pump(rx).unwrap();
        // The page asks for the video without adverts, and other requests stay as they are.
        let asked = script(&normal, r#"[JSON.stringify({playerRequest:{playbackContext:{contentPlaybackContext:{a:1}}}}),JSON.stringify({x:{contentPlaybackContext:{}}})].join()"#);
        assert_eq!(asked.matches("isInlinePlaybackNoAd").count(), 1);
        let left: String = serde_json::from_str(&script(&normal, ads)).unwrap();
        assert_eq!(left, r#"[{"videoDetails":{"title":"a"},"playerResponse":{"x":2}},{"x":3},{"responseContext":{},"a":[{"richItemRenderer":{"content":{"video":1}}}]}]"#);
        normal.navigate("https://viewzero.invalid/");
        wait_with_pump(back).unwrap();
        let shot = path.with_extension("png");
        assert!(!win.is_null());
        actions::capture(&normal.web, &shot.to_string_lossy()).unwrap();
        let id = SetTimer(win, 55, 8000, None);
        let mut msg = MSG::default();
        let mut saved = false;
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_APP + 3 {
                eprintln!("capture result {}", msg.wParam);
                saved = msg.wParam == 2;
                break;
            }
            if msg.message == WM_TIMER && msg.wParam == id {
                break;
            }
            DispatchMessageW(&msg);
        }
        KillTimer(win, id);
        assert!(saved);
        assert!(std::fs::read(&shot).unwrap().starts_with(b"\x89PNG"));
        std::fs::remove_file(shot).unwrap();
        actions::install(&normal.web.cast().unwrap(), 1).unwrap();
        script(
            &normal,
            r#"(()=>{const a=document.createElement('a');a.download='viewzero-test.txt';a.href=URL.createObjectURL(new Blob(['ViewZero test'],{type:'text/plain'}));a.click();})()"#,
        );
        let timer = SetTimer(win, 56, 10000, None);
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_APP + 2 {
                actions::process();
            }
            if msg.message == WM_APP + 4 {
                actions::trim();
                if !actions::busy() {
                    break;
                }
            }
            if msg.message == WM_TIMER && msg.wParam == timer {
                break;
            }
            DispatchMessageW(&msg);
        }
        KillTimer(win, timer);
        assert_eq!(
            std::fs::read_to_string(actions::test_download()).unwrap(),
            "ViewZero test"
        );
        assert_eq!(store::rows("downloads").len(), 1);
        std::fs::remove_file(actions::test_download()).unwrap();
        let incognito = page(&env, true);
        assert_eq!(script(&incognito, "document.cookie"), "\"\"");
        assert_eq!(
            script(
                &incognito,
                "document.cookie='mode=private'; document.cookie"
            ),
            "\"mode=private\""
        );
        assert_eq!(script(&normal, "document.cookie"), "\"mode=regular\"");
        drop((normal, incognito, env));
        DestroyWindow(win);
        CoUninitialize();
    }
}
