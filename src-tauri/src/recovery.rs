//! Recover the Windows UI without interrupting the tray or folder watchers.
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Manager, RunEvent, WebviewWindow, WebviewWindowBuilder};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED as BROWSER_EXIT,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED as RENDER_EXIT,
    },
    ProcessFailedEventHandler,
};

#[derive(Default)]
struct Recovery {
    pending: AtomicBool,
    visible: AtomicBool,
    cooling_down: AtomicBool,
}

pub fn setup(app: &tauri::App) -> tauri::Result<()> {
    app.manage(Recovery::default());
    if let Some(window) = app.get_webview_window("main") {
        monitor(&window)?;
    }
    Ok(())
}

fn monitor(window: &WebviewWindow) -> tauri::Result<()> {
    let app = window.app_handle().clone();
    window.with_webview(move |view| {
        // WebView2 COM calls must stay on the controller's UI thread.
        let result = unsafe {
            view.controller().CoreWebView2().and_then(|core| {
                let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut kind = Default::default();
                    args.ProcessFailedKind(&mut kind)?;
                    if matches!(kind, BROWSER_EXIT | RENDER_EXIT) {
                        let handle = app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            recover(&handle, kind == RENDER_EXIT)
                        });
                    }
                    Ok(())
                }));
                core.add_ProcessFailed(&handler, &mut 0)
            })
        };
        if let Err(e) = result {
            eprintln!("WebView2 failure handler: {e}");
        }
    })
}

fn recover(app: &AppHandle, renderer_only: bool) {
    let state = app.state::<Recovery>();
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if state.pending.swap(true, Ordering::SeqCst) {
        return;
    }
    if renderer_only && window.reload().is_ok() {
        state.pending.store(false, Ordering::SeqCst);
        return;
    }
    state.visible.store(
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false),
        Ordering::SeqCst,
    );
    // A failed browser invalidates its controller. Destroy asynchronously and
    // wait for Tauri to release the "main" label before creating a new one.
    if let Err(e) = window.destroy() {
        state.pending.store(false, Ordering::SeqCst);
        eprintln!("Cannot close failed WebView2 window: {e}");
    }
}

pub fn on_event(app: &AppHandle, event: RunEvent) {
    // An explicit tray quit carries an exit code and must always go through.
    let RunEvent::ExitRequested {
        code: None, api, ..
    } = event
    else {
        return;
    };
    let state = app.state::<Recovery>();
    if !state.pending.load(Ordering::SeqCst) {
        return;
    }
    api.prevent_exit();
    // Avoid a tight restart loop if the runtime keeps failing. The tray can
    // still reopen the UI manually while the watcher continues running.
    if state.cooling_down.swap(true, Ordering::SeqCst) {
        state.pending.store(false, Ordering::SeqCst);
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(10)).await;
        handle
            .state::<Recovery>()
            .cooling_down
            .store(false, Ordering::SeqCst);
    });
    rebuild(app.clone());
}

pub fn open_missing(app: &AppHandle) {
    let Some(state) = app.try_state::<Recovery>() else {
        return;
    };
    state.visible.store(true, Ordering::SeqCst);
    if !state.pending.swap(true, Ordering::SeqCst) {
        rebuild(app.clone());
    }
}

fn rebuild(app: AppHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Recovery>();
        let config = &app.config().app.windows[0];
        let result =
            WebviewWindowBuilder::from_config(&app, config).and_then(|builder| builder.build());
        state.pending.store(false, Ordering::SeqCst);
        match result {
            Ok(window) => {
                if let Err(e) = monitor(&window) {
                    eprintln!("Cannot monitor WebView2: {e}");
                }
                if state.visible.swap(false, Ordering::SeqCst) {
                    crate::desktop::show(&app);
                }
            }
            Err(e) => eprintln!("Cannot rebuild WebView2 window: {e}"),
        }
    });
}
