use std::{os::windows::process::CommandExt, process::Command};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager,
};
fn startup(set: Option<bool>) -> bool {
    let mut cmd = Command::new(
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/reg.exe"),
    );
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    cmd.creation_flags(0x08000000);
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let value = format!("\"{}\" --background", exe.display());
    match set {
        Some(true) => cmd.args([
            "add",
            key,
            "/v",
            "LumenDesktop",
            "/t",
            "REG_SZ",
            "/d",
            &value,
            "/f",
        ]),
        Some(false) => cmd.args(["delete", key, "/v", "LumenDesktop", "/f"]),
        None => cmd.args(["query", key, "/v", "LumenDesktop"]),
    };
    cmd.output().is_ok_and(|out| {
        out.status.success()
            && (set.is_some() || String::from_utf8_lossy(&out.stdout).contains("--background"))
    })
}
fn show(app: &tauri::AppHandle, search: bool) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if search {
            let _ = w.emit("launcher", ());
        }
    }
}
pub fn install(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Открыть Lumen", true, None::<&str>)?;
    let search = MenuItem::with_id(app, "search", "Поиск файлов", true, None::<&str>)?;
    let auto = CheckMenuItem::with_id(
        app,
        "auto",
        "Запускать при входе в Windows",
        true,
        startup(None),
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Выйти", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &search, &auto, &quit])?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Lumen")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, e| match e.id.as_ref() {
            "open" => show(app, false),
            "search" => show(app, true),
            "quit" => app.exit(0),
            "auto" => {
                let desired = auto.is_checked().unwrap_or(false);
                if !startup(Some(desired)) {
                    let _ = auto.set_checked(startup(None));
                    show(app, false);
                    let _ = app.emit("startup-error", ());
                }
            }
            _ => (),
        })
        .on_tray_icon_event(|tray, e| {
            if matches!(
                e,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show(tray.app_handle(), false)
            }
        })
        .build(app)?;
    if std::env::args().nth(1).as_deref() != Some("--background") {
        show(app.handle(), false)
    }
    Ok(())
}

// Watch only changes to names. Ignore churn inside excluded build and app directories.
pub fn watch(app: tauri::AppHandle, root: std::path::PathBuf) {
    use std::ffi::c_void;
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    #[link(name = "kernel32")]
    extern "system" {
        fn ReadDirectoryChangesW(
            dir: *mut c_void,
            data: *mut u32,
            len: u32,
            tree: i32,
            flags: u32,
            used: *mut u32,
            ov: *mut c_void,
            cb: *mut c_void,
        ) -> i32;
    }
    std::thread::spawn(move || {
        let Ok(dir) = std::fs::File::options()
            .access_mode(1)
            .custom_flags(0x02000000)
            .open(root)
        else {
            return;
        };
        let mut buf = vec![0u32; 16384];
        loop {
            let mut n = 0;
            // The handle is synchronous, so the DWORD-aligned buffer stays live for the entire call.
            if unsafe {
                ReadDirectoryChangesW(
                    dir.as_raw_handle(),
                    buf.as_mut_ptr(),
                    65536,
                    1,
                    3,
                    &mut n,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            } == 0
            {
                return;
            }
            let mut pos = 0;
            let mut dirty = n == 0;
            while pos + 3 <= n as usize / 4 {
                let size = buf[pos + 2] as usize;
                if size + pos * 4 + 12 > n as usize {
                    dirty = true;
                    break;
                }
                let name = String::from_utf16_lossy(unsafe {
                    std::slice::from_raw_parts(buf[pos + 3..].as_ptr().cast::<u16>(), size / 2)
                });
                if !name.split('\\').any(|s| {
                    s.starts_with('.')
                        || matches!(
                            s.to_ascii_lowercase().as_str(),
                            "node_modules" | "appdata" | "target"
                        )
                }) {
                    dirty = true;
                    break;
                }
                let offset = buf[pos] as usize;
                if offset < 4 {
                    break;
                }
                pos += offset / 4
            }
            if dirty {
                let _ = app.emit("files-changed", ());
            }
        }
    });
}
