use lumen::ntfs;
use rusqlite::{params, Connection, OptionalExtension};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let drive = args
        .next()
        .and_then(|s| s.chars().next())
        .ok_or("collect C path.sqlite")?
        .to_ascii_uppercase();
    let volume = drive.to_string();
    let mut db = Connection::open(args.next().ok_or("missing database")?)?;
    db.execute_batch(include_str!("../../../schema.sql"))?;
    loop {
        let tx = db.transaction()?;
        let old = tx
            .query_row(
                "SELECT journal,next_usn FROM volumes WHERE id=?",
                [&volume],
                |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
            )
            .optional()?;
        tx.execute(
            "INSERT OR IGNORE INTO volumes(id,mount) VALUES(?1,?1||':')",
            [&volume],
        )?;
        let mut err = None;
        let (id, next) = {
            let mut put = tx.prepare("INSERT OR REPLACE INTO nodes VALUES(?,?,?,?,?)")?;
            let mut del = tx.prepare("DELETE FROM nodes WHERE volume=? AND frn=?")?;
            ntfs::scan(drive, old, |r| {
                if err.is_some() {
                    return;
                }
                let result = if r.reason & 0x200 != 0 {
                    del.execute(params![volume, r.id as i64])
                } else {
                    put.execute(params![
                        volume,
                        r.id as i64,
                        r.parent as i64,
                        r.name,
                        r.attrs
                    ])
                };
                err = result.err();
            })?
        };
        if let Some(e) = err {
            return Err(e.into());
        }
        tx.execute(
            "UPDATE volumes SET journal=?,next_usn=? WHERE id=?",
            params![id as i64, next as i64, volume],
        )?;
        tx.commit()?;
        if old.is_none() {
            println!("Snapshot ready");
            continue;
        }
        std::thread::sleep(std::time::Duration::from_secs(1))
    }
}
