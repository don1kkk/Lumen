use lumen::live::Disk;
#[test]
fn compact_profile_paths_and_exclusions() -> std::io::Result<()> {
    let dir = std::env::temp_dir().join(format!("lumen-profile-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let sub = dir.join("Проекты");
    std::fs::create_dir(&sub)?;
    let path = sub.join("Отчёт.txt");
    std::fs::write(&path, "sample")?;
    let excluded = dir.join("node_modules");
    std::fs::create_dir(&excluded)?;
    let hidden = excluded.join("Отчёт.txt");
    std::fs::write(&hidden, "ignore")?;
    let index = Disk::profile(dir.clone())?;
    assert_eq!(index.len(), 2);
    assert_eq!(index.search("ОТЧ", 10), [path.clone()]);
    assert_eq!(index.search("проект", 10), [sub.clone()]);
    assert!(index.search("zzz", 10).is_empty());
    std::fs::remove_file(path)?;
    std::fs::remove_file(hidden)?;
    std::fs::remove_dir(excluded)?;
    std::fs::remove_dir(sub)?;
    std::fs::remove_dir(dir)?;
    Ok(())
}
#[test]
fn missing_root_is_not_an_empty_index() {
    assert!(Disk::profile(std::env::temp_dir().join("lumen-absent-2e1712")).is_err())
}
