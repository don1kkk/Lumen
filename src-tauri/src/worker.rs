//! A single, local pipe per UI process. The worker only accepts UTF-8 search
//! strings. File operations and previews stay in the unelevated process.
use lumen::live::Disk;
use std::{
    ffi::c_void,
    fs::File,
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    sync::{Arc, Mutex, RwLock},
    time::Duration,
};
type Handle = *mut c_void;
#[link(name = "kernel32")]
extern "system" {
    fn CreateNamedPipeW(
        name: *const u16,
        access: u32,
        mode: u32,
        max: u32,
        out: u32,
        input: u32,
        timeout: u32,
        sa: *const c_void,
    ) -> Handle;
    fn ConnectNamedPipe(pipe: Handle, ov: *mut c_void) -> i32;
    fn SetNamedPipeHandleState(
        pipe: Handle,
        mode: *const u32,
        max: *const u32,
        timeout: *const u32,
    ) -> i32;
    fn GetNamedPipeServerProcessId(pipe: Handle, id: *mut u32) -> i32;
    fn GetDriveTypeW(root: *const u16) -> u32;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        parent: Handle,
        action: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn channel(id: u32) -> String {
    format!(r"\\.\pipe\LumenIndex-{id}")
}
pub fn drives() -> Vec<char> {
    ('A'..='Z')
        .filter(|letter| unsafe { GetDriveTypeW(wide(&format!("{letter}:\\")).as_ptr()) == 3 })
        .collect()
}
fn receive(file: &mut File, max: usize) -> io::Result<String> {
    let mut bytes = [0; 4];
    file.read_exact(&mut bytes)?;
    let n = u32::from_le_bytes(bytes) as usize;
    if n > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut text = vec![0; n];
    file.read_exact(&mut text)?;
    String::from_utf8(text).map_err(|_| io::ErrorKind::InvalidData.into())
}
fn send(file: &mut File, s: &str) -> io::Result<()> {
    file.write_all(&(s.len() as u32).to_le_bytes())?;
    file.write_all(s.as_bytes())
}
pub type Link = Arc<Mutex<Option<File>>>;
pub fn connect() -> io::Result<File> {
    let pid = std::process::id();
    // First instance only. Reject remote clients and close on process exit.
    let h = unsafe {
        CreateNamedPipeW(
            wide(&channel(pid)).as_ptr(),
            0x80003,
            9,
            1,
            65536,
            65536,
            0,
            std::ptr::null(),
        )
    };
    if h as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    let file = unsafe { File::from_raw_handle(h) };
    let exe: Vec<u16> = std::env::current_exe()?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("runas").as_ptr(),
            exe.as_ptr(),
            wide(&format!("--mft-worker {pid}")).as_ptr(),
            std::ptr::null(),
            0,
        )
    };
    if result <= 32 {
        return Err(io::Error::other("Запрос прав отменён или запуск не удался"));
    }
    for _ in 0..200 {
        if unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) } != 0
            || io::Error::last_os_error().raw_os_error() == Some(535)
        {
            if unsafe { SetNamedPipeHandleState(h, &0, std::ptr::null(), std::ptr::null()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            return Ok(file);
        }
        std::thread::sleep(Duration::from_millis(50))
    }
    Err(io::ErrorKind::TimedOut.into())
}
pub fn ask(link: &Link, q: &str) -> io::Result<Option<String>> {
    let mut guard = link.lock().unwrap();
    let Some(f) = guard.as_mut() else {
        return Ok(None);
    };
    if q.len() > 4096 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let result = send(f, q).and_then(|_| receive(f, 16 * 1024 * 1024));
    if result.is_err() {
        *guard = None
    }
    result.map(Some)
}
pub fn run(pid: u32) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static VERSION: AtomicU64 = AtomicU64::new(0);
    // SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION: the server cannot impersonate this worker.
    let mut file = File::options()
        .read(true)
        .write(true)
        .custom_flags(0x110000)
        .open(channel(pid))?;
    let mut owner = 0;
    if unsafe { GetNamedPipeServerProcessId(file.as_raw_handle(), &mut owner) } == 0 || owner != pid
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut disks = vec![];
    for letter in drives() {
        let state = Arc::new(RwLock::new(None::<Disk>));
        let view = state.clone();
        let status = Arc::new(RwLock::new(format!("{letter}: чтение MFT")));
        let label = status.clone();
        disks.push((view, label));
        std::thread::spawn(move || loop {
            let mut disk = match Disk::build(letter) {
                Ok(d) => d,
                Err(e) => {
                    *status.write().unwrap() = format!("{letter}: {e}");
                    return;
                }
            };
            *status.write().unwrap() = format!("{letter}: {} · USN", disk.len());
            *state.write().unwrap() = Some(disk);
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let mut guard = state.write().unwrap();
                disk = guard.take().unwrap();
                match disk.update() {
                    Ok(n) => {
                        if n > 0 {
                            VERSION.fetch_add(1, Ordering::Relaxed);
                            *status.write().unwrap() = format!("{letter}: {} · USN", disk.len())
                        }
                        *guard = Some(disk)
                    }
                    Err(_) => {
                        *status.write().unwrap() = format!("{letter}: пересборка");
                        break;
                    }
                }
            }
        });
    }
    while let Ok(q) = receive(&mut file, 4096) {
        if q.is_empty() {
            send(
                &mut file,
                &format!(
                    "{}|{}",
                    VERSION.load(Ordering::Relaxed),
                    disks
                        .iter()
                        .map(|(_, s)| s.read().unwrap().clone())
                        .collect::<Vec<_>>()
                        .join("   ")
                ),
            )?;
            continue;
        }
        let hits = {
            let locks: Vec<_> = disks.iter().map(|(d, _)| d.read().unwrap()).collect();
            let active: Vec<_> = locks.iter().filter_map(|d| d.as_ref()).collect();
            Disk::combined(&active, &q, 100)
        };
        let paths = hits
            .into_iter()
            .take(100)
            .map(|x| x.2.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        send(&mut file, &paths.join("\0"))?;
    }
    Ok(())
}
