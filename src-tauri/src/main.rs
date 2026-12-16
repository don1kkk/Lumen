#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod desktop;
mod worker;
use base64::Engine;
use lumen::catalog;
use std::{
    fs,
    io::Read,
    path::PathBuf,
    sync::{Arc, RwLock},
};
use tauri::{Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
enum Snapshot {
    Volume(catalog::Catalog),
    Local(lumen::live::Disk),
}
impl Snapshot {
    fn find(&self, q: &str) -> Vec<PathBuf> {
        match self {
            Self::Volume(c) => c.find(q),
            Self::Local(idx) => idx.search(q, 100),
        }
    }
}
fn root() -> PathBuf {
    std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap()))
}
type Store = Arc<RwLock<Option<Arc<Snapshot>>>>;
#[derive(serde::Serialize)]
struct Item {
    path: PathBuf,
    name: String,
    dir: bool,
    bytes: u64,
    modified: u64,
}
fn item(path: PathBuf) -> Item {
    let meta = path.metadata().ok();
    Item {
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        dir: meta.as_ref().is_some_and(|m| m.is_dir()),
        bytes: meta.as_ref().map_or(0, |m| m.len()),
        modified: meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |t| t.as_secs()),
        path,
    }
}
#[tauri::command]
async fn list(
    path: PathBuf,
    q: Option<String>,
    store: State<'_, Store>,
    link: State<'_, worker::Link>,
) -> Result<Vec<Item>, String> {
    let link = link.inner().clone();
    let snap = store.read().unwrap().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(query) = q.as_deref().filter(|q| !q.is_empty()) {
            if let Some(paths) = worker::ask(&link, query).map_err(|e| e.to_string())? {
                return Ok(paths
                    .split('\0')
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute() && p.exists())
                    .map(item)
                    .collect());
            }
        }
        if let (Some(c), Some(query)) = (snap, q.as_ref()) {
            if !query.is_empty() {
                return Ok(c.find(query).into_iter().map(item).collect());
            }
        }
        let mut rows: Vec<_> = fs::read_dir(path)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| item(e.path()))
            .collect();
        rows.sort_by_cached_key(|r| (!r.dir, r.name.to_lowercase()));
        if let Some(query) = q {
            let idx = lumen::Index::new(rows.iter().map(|r| r.name.clone()).collect());
            return Ok(idx
                .search(&query, 100)
                .into_iter()
                .map(|i| item(rows[i].path.clone()))
                .collect());
        }
        Ok(rows)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn home(store: State<Store>) -> (String, bool) {
    (
        root().to_string_lossy().into_owned(),
        store.read().unwrap().is_some(),
    )
}
#[tauri::command]
async fn preview(path: PathBuf) -> Option<(String, String)> {
    tauri::async_runtime::spawn_blocking(move || {
        if !path.is_file() {
            return None;
        }
        let ext = path.extension()?.to_str()?.to_lowercase();
        if ext == "pdf" {
            let mut bytes = Vec::new();
            fs::File::open(path)
                .ok()?
                .take(12_000_001)
                .read_to_end(&mut bytes)
                .ok()?;
            if bytes.len() > 12_000_000 {
                return None;
            }
            return Some((
                "pdf".into(),
                base64::engine::general_purpose::STANDARD.encode(bytes),
            ));
        }
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
            if path.metadata().ok()?.len() > 24_000_000 {
                return None;
            }
            let reader = image::ImageReader::open(&path).ok()?;
            let (w, h) = image::ImageReader::open(path)
                .ok()?
                .into_dimensions()
                .ok()?;
            if u64::from(w) * u64::from(h) > 24_000_000 {
                return None;
            }
            let img = reader.decode().ok()?.thumbnail(720, 720);
            let mut data = std::io::Cursor::new(Vec::new());
            img.write_to(&mut data, image::ImageFormat::Png).ok()?;
            return Some((
                "image".into(),
                base64::engine::general_purpose::STANDARD.encode(data.into_inner()),
            ));
        }
        let mut b = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(32768)
            .read_to_end(&mut b)
            .ok()?;
        if b.contains(&0) {
            return None;
        }
        Some((
            "text".into(),
            String::from_utf8_lossy(&b)
                .lines()
                .take(50)
                .collect::<Vec<_>>()
                .join("\n"),
        ))
    })
    .await
    .ok()
    .flatten()
}
#[tauri::command]
fn action(path: PathBuf, op: String, name: Option<String>) -> Result<(), String> {
    if op == "open" || op == "show" {
        let mut cmd = std::process::Command::new("explorer.exe");
        if op == "show" {
            cmd.arg("/select,");
        }
        return cmd
            .arg(
                path.canonicalize()
                    .map_err(|e| e.to_string())?
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\"),
            )
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    let name = name.ok_or("Нет имени")?;
    if name.is_empty()
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return Err("Недопустимое имя".into());
    }
    match op.as_str() {
        "mkdir" => fs::create_dir(path.join(name)),
        "rename" => {
            let dest = path.with_file_name(name);
            // MoveFileW refuses replacement even if another process wins the race.
            use std::os::windows::ffi::OsStrExt;
            #[link(name = "kernel32")]
            extern "system" {
                fn MoveFileW(src: *const u16, dst: *const u16) -> i32;
            }
            let wide = |p: &PathBuf| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
            let (src, dst) = (wide(&path), wide(&dest));
            if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } == 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        }
        _ => return Err("Неизвестная операция".into()),
    }
    .map_err(|e| e.to_string())
}
#[tauri::command]
async fn refresh(store: State<'_, Store>, link: State<'_, worker::Link>) -> Result<bool, String> {
    if link.lock().unwrap().is_some() {
        return Ok(true);
    }
    let db_path = std::env::var_os("LUMEN_DB");
    let snapshot = tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = db_path else {
            return lumen::live::Disk::profile(root())
                .map(Snapshot::Local)
                .map_err(|e| e.to_string());
        };
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .and_then(|db| catalog::Catalog::load(&db))
            .map(Snapshot::Volume)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    if link.lock().unwrap().is_some() {
        return Ok(true);
    }
    *store.write().unwrap() = Some(Arc::new(snapshot));
    Ok(std::env::var_os("LUMEN_DB").is_some())
}
#[tauri::command]
async fn transfer(files: Vec<PathBuf>, folder: PathBuf, op: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if op == "trash" {
            return trash::delete_all(files).map_err(|e| e.to_string());
        }
        // Reject predictable batch conflicts before modifying any source.
        // The actual operations must still refuse overwrite after this check.
        let mut targets = std::collections::HashSet::new();
        let parent = folder.canonicalize().map_err(|e| e.to_string())?;
        for source in &files {
            let name = source.file_name().ok_or("Нельзя переносить корень диска")?;
            let dest = folder.join(name);
            if dest.try_exists().map_err(|e| e.to_string())?
                || !targets.insert(name.to_string_lossy().to_lowercase())
            {
                return Err(format!("Имя занято · {}", dest.display()));
            }
            let src = source.canonicalize().map_err(|e| e.to_string())?;
            if parent.starts_with(src) {
                return Err("Нельзя переносить папку в себя".into());
            }
        }
        for source in files {
            let name = source.file_name().ok_or("Нельзя переносить корень диска")?;
            let dest = folder.join(name);
            let result = match op.as_str() {
                "copy" => copy_tree(&source, &dest),
                "move" => {
                    use std::os::windows::ffi::OsStrExt;
                    #[link(name = "kernel32")]
                    extern "system" {
                        fn MoveFileW(a: *const u16, b: *const u16) -> i32;
                    }
                    let wide =
                        |p: &PathBuf| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
                    if unsafe { MoveFileW(wide(&source).as_ptr(), wide(&dest).as_ptr()) } == 0 {
                        Err(std::io::Error::last_os_error())
                    } else {
                        Ok(())
                    }
                }
                _ => return Err("Неизвестная операция".into()),
            };
            result.map_err(|e| format!("{} · {e}", source.display()))?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
fn copy_tree(source: &std::path::Path, dest: &std::path::Path) -> std::io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    let meta = source.symlink_metadata()?;
    if meta.file_attributes() & 0x400 != 0 {
        return Err(std::io::Error::other(
            "Копирование ссылок не поддерживается",
        ));
    }
    if meta.is_dir() {
        let parent = dest
            .parent()
            .ok_or(std::io::ErrorKind::InvalidInput)?
            .canonicalize()?;
        if parent.starts_with(source.canonicalize()?) {
            return Err(std::io::Error::other("Нельзя копировать папку в себя"));
        }
        fs::create_dir(dest)?;
        for child in fs::read_dir(source)? {
            let child = child?;
            copy_tree(&child.path(), &dest.join(child.file_name()))?
        }
    } else {
        let mut from = fs::File::open(source)?;
        let mut to = fs::File::create_new(dest)?;
        std::io::copy(&mut from, &mut to)?;
        to.sync_all()?;
    }
    Ok(())
}
#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0)
}
#[tauri::command]
fn drives() -> Vec<char> {
    worker::drives()
}
#[tauri::command]
async fn volumes(
    start: bool,
    link: State<'_, worker::Link>,
    store: State<'_, Store>,
) -> Result<Option<String>, String> {
    let link = link.inner().clone();
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if start && link.lock().unwrap().is_none() {
            let file = worker::connect().map_err(|e| e.to_string())?;
            *link.lock().unwrap() = Some(file);
            *store.write().unwrap() = None;
        }
        worker::ask(&link, "").map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn hotkey(
    app: tauri::AppHandle,
    current: State<std::sync::Mutex<String>>,
    combo: Option<String>,
) -> Result<String, String> {
    let mut old = current.lock().unwrap();
    if let Some(new) = combo {
        if !matches!(
            new.as_str(),
            "Alt+Space" | "Ctrl+Alt+Space" | "Ctrl+Shift+Space" | "Ctrl+Alt+L"
        ) {
            return Err("Неизвестное сочетание".into());
        }
        if *old != new {
            app.global_shortcut()
                .register(new.as_str())
                .map_err(|_| "Сочетание уже занято")?;
            if !old.is_empty() && app.global_shortcut().unregister(old.as_str()).is_err() {
                let _ = app.global_shortcut().unregister(new.as_str());
                return Err("Не удалось снять предыдущую комбинацию".into());
            }
            *old = new;
        }
    }
    Ok(old.clone())
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--mft-worker") {
        if let Some(pid) = std::env::args().nth(2).and_then(|p| p.parse().ok()) {
            let _ = worker::run(pid);
        }
        return;
    }
    let store: Store = Default::default();
    tauri::Builder::default()
        .manage(store)
        .manage(worker::Link::default())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.emit("launcher", ());
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            desktop::install(app)?;
            desktop::watch(app.handle().clone(), root());
            let combo = std::env::var("LUMEN_HOTKEY").unwrap_or_else(|_| "Alt+Space".into());
            let registered = [combo, "Ctrl+Alt+Space".into()]
                .into_iter()
                .find(|c| app.global_shortcut().register(c.as_str()).is_ok())
                .unwrap_or_default();
            app.manage(std::sync::Mutex::new(registered));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            home, list, preview, action, refresh, transfer, quit, drives, volumes, hotkey
        ])
        .run(tauri::generate_context!())
        .expect("Lumen startup failed")
}

#[cfg(test)]
mod operations {
    use super::*;
    fn run(root: &PathBuf, files: &[PathBuf], op: &str) -> Result<(), String> {
        tauri::async_runtime::block_on(transfer(files.to_vec(), root.clone(), op.into()))
    }

    #[test]
    fn file_workflow() {
        let root = std::env::temp_dir().join(format!("lumen-qa-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = root.join("Документы");
        action(root.clone(), "mkdir".into(), Some("Документы".into())).unwrap();
        assert!(action(root.clone(), "mkdir".into(), Some("Документы".into())).is_err());
        let a = root.join("A.txt");
        let b = root.join("B.bin");
        fs::write(&a, "Привет").unwrap();
        fs::write(&b, [0, 255]).unwrap();
        let read = |p| tauri::async_runtime::block_on(preview(p));
        assert_eq!(read(a.clone()), Some(("text".into(), "Привет".into())));
        assert!(read(b.clone()).is_none());
        let png = root.join("sample.png");
        image::RgbImage::new(8, 8).save(&png).unwrap();
        assert_eq!(read(png).unwrap().0, "image");
        let pdf = root.join("sample.pdf");
        fs::write(&pdf, b"%PDF-1.4\n%%EOF").unwrap();
        assert_eq!(read(pdf.clone()).unwrap().0, "pdf");
        fs::File::create(&pdf).unwrap().set_len(12_000_001).unwrap();
        assert!(read(pdf).is_none());
        assert!(action(a.clone(), "rename".into(), Some("B.bin".into())).is_err());
        assert!(action(a.clone(), "rename".into(), Some("../B".into())).is_err());
        run(&dir, &[a.clone(), b.clone()], "copy").unwrap();
        assert!(run(&dir, &[a.clone()], "copy").is_err());
        assert_eq!(fs::read(dir.join("B.bin")).unwrap(), [0, 255]);
        assert_eq!(fs::read_to_string(dir.join("A.txt")).unwrap(), "Привет");
        assert!(run(&dir, &[dir.clone()], "copy").is_err());
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        run(&out, &[dir.clone()], "copy").unwrap();
        assert_eq!(fs::read(out.join("Документы/B.bin")).unwrap(), [0, 255]);
        fs::write(out.join("B.bin"), "existing").unwrap();
        assert!(run(&out, &[a.clone(), b.clone()], "move").is_err());
        assert!(a.exists() && b.exists());
        assert_eq!(fs::read(out.join("B.bin")).unwrap(), b"existing");
        fs::remove_file(out.join("B.bin")).unwrap();
        run(&out, &[a.clone(), b.clone()], "move").unwrap();
        assert!(!a.exists() && !b.exists());
        action(out.join("A.txt"), "rename".into(), Some("Тест.txt".into())).unwrap();
        assert!(out.join("Тест.txt").exists());
        run(
            &root,
            &[out.join("Тест.txt"), out.join("Документы")],
            "trash",
        )
        .unwrap();
        assert!(!out.join("Тест.txt").exists() && !out.join("Документы").exists());
        run(&out, &[dir.clone()], "move").unwrap();
        assert!(!dir.exists());
        let case = action(out.join("B.bin"), "rename".into(), Some("b.bin".into()));
        let invalid = action(root.clone(), "mkdir".into(), Some("trailing.".into()));
        fs::remove_dir_all(&root).unwrap();
        assert!(
            case.is_ok(),
            "case rename {case:?}, trailing dot {invalid:?}"
        );
        assert!(invalid.is_err());
    }
}
