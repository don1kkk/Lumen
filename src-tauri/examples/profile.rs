use lumen::live::Disk;
use std::{path::PathBuf, time::Instant};
fn main() -> std::io::Result<()> {
    let root = PathBuf::from(std::env::args_os().nth(1).expect("profile directory"));
    let start = Instant::now();
    let d = Disk::profile(root)?;
    println!(
        "entries={} build={:?} index_bytes={} previous_min_bytes={}",
        d.len(),
        start.elapsed(),
        d.storage(),
        d.len()
            * (std::mem::size_of::<(std::sync::Arc<PathBuf>, std::ffi::OsString)>()
                + std::mem::size_of::<String>()
                + 8)
    );
    for q in ["readme", "pdf", "отч", "rs", "a"] {
        let mut times = vec![];
        for _ in 0..31 {
            let t = Instant::now();
            std::hint::black_box(d.search(q, 100));
            times.push(t.elapsed())
        }
        times.sort();
        println!("{q} median={:?} p95={:?}", times[15], times[29]);
    }
    Ok(())
}
