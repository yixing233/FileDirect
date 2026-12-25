use crate::organize::{message, Outcome};
use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Wry,
};

const BACKGROUND: &str = "--background";

pub fn background(args: impl IntoIterator<Item = String>) -> bool {
    args.into_iter().any(|arg| arg == BACKGROUND)
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    #[cfg(windows)]
    crate::recovery::open_missing(app);
}

struct Startup {
    launcher: AutoLaunch,
    item: CheckMenuItem<Wry>,
}

#[tauri::command]
pub fn autostart(app: AppHandle) -> Outcome<bool> {
    let state = app.state::<Startup>();
    let enabled = state.launcher.is_enabled().map_err(message)?;
    state.item.set_checked(enabled).map_err(message)?;
    Ok(enabled)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Outcome<bool> {
    let state = app.state::<Startup>();
    let result = if enabled {
        state.launcher.enable()
    } else {
        state.launcher.disable()
    };
    // A native check item toggles before its callback, including on failed OS writes.
    let actual = autostart(app.clone())?;
    let _ = app.emit("autostart-changed", actual);
    result.map_err(message)?;
    if actual != enabled {
        return Err("系统未应用自启设置，请检查系统启动项。".into());
    }
    Ok(actual)
}

pub fn setup(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::current_exe()?;
    let mut builder = AutoLaunchBuilder::new();
    builder
        .set_app_name("FileDirect")
        .set_app_path(path.to_str().ok_or("无法读取程序路径")?)
        .set_args(&[BACKGROUND]);
    #[cfg(windows)]
    builder.set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser);
    let launcher = builder.build()?;
    let open = MenuItem::with_id(app, "open", "打开 FileDirect", true, None::<&str>)?;
    let startup = CheckMenuItem::with_id(
        app,
        "startup",
        "开机自启",
        true,
        launcher.is_enabled().unwrap_or(false),
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出 FileDirect", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &startup, &separator, &quit])?;
    app.manage(Startup {
        launcher,
        item: startup,
    });
    TrayIconBuilder::with_id("filedirect")
        .tooltip("FileDirect · 文件自动整理")
        .icon(app.default_window_icon().ok_or("缺少托盘图标")?.clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show(app),
            "startup" => {
                let desired = app.state::<Startup>().item.is_checked().map_err(message);
                if let Err(e) = desired.and_then(|v| set_autostart(app.clone(), v)) {
                    show(app);
                    let _ = app.emit("autostart-error", e);
                }
            }
            "quit" => app.exit(0),
            _ => (),
        })
        .build(app)?;
    Ok(())
}
