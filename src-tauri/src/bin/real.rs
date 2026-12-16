use lumen::live::Disk;
use std::time::Instant;
fn main() -> std::io::Result<()> {
    use std::io::Write;
    let mut report: Box<dyn Write> = if std::env::args().any(|a| a == "--report") {
        Box::new(std::fs::File::create_new("mft-test.log")?)
    } else {
        Box::new(std::io::stdout())
    };
    macro_rules! println { ($($arg:tt)*)=>{writeln!(report,$($arg)*)?} }
    let mut disks = vec![];
    for drive in ['C', 'D'] {
        let t = Instant::now();
        let mut disk = match Disk::build(drive) {
            Ok(d) => d,
            Err(e) => {
                println!("{drive} {e}");
                if std::env::args().any(|a| a == "--walk") {
                    Disk::walk(drive)?
                } else {
                    continue;
                }
            }
        };
        println!(
            "{drive} mft={} entries={} elapsed={:?} approx_bytes={}",
            disk.live(),
            disk.len(),
            t.elapsed(),
            disk.storage()
        );
        for q in ["explorer.exe", "readme", "pdf", "отч", "rs", "a"] {
            let mut ts = vec![];
            let mut n = 0;
            for _ in 0..31 {
                let t = Instant::now();
                n = disk.search(q, 50).len();
                ts.push(t.elapsed())
            }
            ts.sort();
            println!("{q} n={n} p50={:?} p95={:?}", ts[15], ts[29])
        }
        if drive == 'C' && disk.live() {
            let f =
                std::env::current_dir()?.join(format!("lumentest{}alias.txt", std::process::id()));
            let g = f.with_extension("dat");
            let seen = |d: &Disk, p: &std::path::PathBuf| {
                d.search(p.file_name().unwrap().to_str().unwrap(), 10)
                    .contains(p)
            };
            let t = Instant::now();
            std::fs::File::create_new(&f)?;
            disk.update()?;
            let created = seen(&disk, &f);
            if g.exists() {
                return Err(std::io::ErrorKind::AlreadyExists.into());
            }
            std::fs::rename(&f, &g)?;
            disk.update()?;
            let renamed = seen(&disk, &g) && !seen(&disk, &f);
            std::fs::remove_file(&g)?;
            disk.update()?;
            let deleted = !seen(&disk, &g);
            println!(
                "USN create={created} rename={renamed} delete={deleted} {:?}",
                t.elapsed()
            );
        }
        disks.push(disk);
    }
    if disks.len() > 1 {
        println!(
            "Combined entries={} bytes={}",
            disks.iter().map(Disk::len).sum::<usize>(),
            disks.iter().map(Disk::storage).sum::<usize>()
        );
        for q in ["explorer.exe", "readme", "pdf", "отч", "rs", "a"] {
            let mut samples = vec![];
            for _ in 0..51 {
                let now = Instant::now();
                let hits = Disk::combined(&disks.iter().collect::<Vec<_>>(), q, 100);

                std::hint::black_box(hits);
                samples.push(now.elapsed());
            }
            samples.sort();
            println!("{q} p50={:?} p95={:?}", samples[25], samples[48]);
        }
    }
    Ok(())
}
