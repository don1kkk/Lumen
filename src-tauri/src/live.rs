use crate::ntfs::{self, Record};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use rayon::prelude::*;
use std::collections::BinaryHeap;
use std::{collections::HashMap, io, path::PathBuf};
// High byte is a prefix discriminator, low bits form a no-false-negative character filter.
fn signature(s: &str) -> u64 {
    let mut v = (s.as_bytes().first().copied().unwrap_or_default() as u64) << 56;
    for b in s.bytes() {
        v |= 1u64 << (b % 56)
    }
    v
}

#[derive(Default)]
pub struct Disk {
    drive: char,
    root: Option<PathBuf>,
    cursor: (u64, u64),
    // One UTF-8 arena, no absolute paths or duplicate lowercase strings.
    names: String,
    slots: Vec<(u32, u32)>,
    parents: Vec<u64>,
    masks: Vec<u64>,
    ids: HashMap<u64, u32>,
    // MFT enumeration is normally ordered by record number. Preserve that
    // order and use binary search instead of a hash bucket per base record.
    base: Vec<u64>,
    retired: Vec<bool>,
    free: Vec<usize>,
    waste: usize,
    dense: bool,
}
impl Disk {
    pub fn walk(drive: char) -> io::Result<Self> {
        Self::scan_tree(drive, None)
    }
    pub fn profile(root: PathBuf) -> io::Result<Self> {
        Self::scan_tree('\0', Some(root))
    }
    fn scan_tree(drive: char, base: Option<PathBuf>) -> io::Result<Self> {
        use std::os::windows::fs::MetadataExt;
        let mut d = Self {
            drive,
            dense: true,
            ..Self::default()
        };
        let root = base
            .clone()
            .unwrap_or_else(|| PathBuf::from(format!("{drive}:\\")));
        d.root = base;
        let mut queue = vec![(root, 5u64)];
        let mut next = 16u64;
        while let Some((folder, parent)) = queue.pop() {
            let entries = match std::fs::read_dir(folder) {
                Ok(v) => v,
                Err(e) if parent == 5 => return Err(e),
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else { continue };
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                if d.root.is_some()
                    && (name.starts_with('.')
                        || meta.file_attributes() & 0x1404 != 0
                        || matches!(
                            name.to_ascii_lowercase().as_str(),
                            "appdata"
                                | "node_modules"
                                | "target"
                                | "system volume information"
                                | "$recycle.bin"
                        ))
                {
                    continue;
                }
                if meta.is_dir() && meta.file_attributes() & (0x400 | 0x1000) == 0 {
                    queue.push((entry.path(), next));
                }
                d.slots.push((
                    u32::try_from(d.names.len()).map_err(|_| io::ErrorKind::OutOfMemory)?,
                    name.len() as u32,
                ));
                d.parents.push(parent);
                d.masks.push(signature(&name.to_lowercase()));
                d.names.push_str(&name);
                next += 1;
            }
        }
        d.shrink();
        Ok(d)
    }
    fn shrink(&mut self) {
        self.names.shrink_to_fit();
        self.slots.shrink_to_fit();
        self.parents.shrink_to_fit();
        self.masks.shrink_to_fit();
    }
    pub fn live(&self) -> bool {
        self.cursor != (0, 0)
    }
    pub fn storage(&self) -> usize {
        self.names.capacity()
            + 8 * (self.slots.capacity()
                + self.masks.capacity()
                + self.parents.capacity()
                + self.free.capacity())
            + self.ids.capacity() * 19
            + self.base.capacity() * 8
            + self.retired.capacity()
    }
    pub fn build(drive: char) -> io::Result<Self> {
        let mut d = Self {
            drive,
            ..Self::default()
        };
        d.cursor = ntfs::scan(drive, None, |r| d.apply(r))?;
        d.freeze();
        d.update()?;
        // Leave headroom for the first USN records. shrink_to_fit followed
        // by a single insert otherwise doubles every allocation.
        d.names.shrink_to(d.names.len() + 262144);
        d.slots.shrink_to(d.slots.len() + 4096);
        d.parents.shrink_to(d.parents.len() + 4096);
        d.masks.shrink_to(d.masks.len() + 4096);
        Ok(d)
    }
    fn freeze(&mut self) {
        let mut base = vec![0; self.slots.len()];
        for (&frn, &i) in &self.ids {
            base[i as usize] = frn.rotate_left(16)
        }
        if base.is_sorted() {
            self.ids = HashMap::new();
            self.retired = vec![false; base.len()];
            self.base = base;
        }
    }
    fn lookup(&self, frn: u64) -> Option<u32> {
        if let Some(x) = self.ids.get(&frn) {
            return Some(*x);
        }
        let i = self.base.binary_search(&frn.rotate_left(16)).ok()?;
        (!self.retired[i]).then_some(i as u32)
    }
    fn name(&self, i: usize) -> &str {
        let (a, n) = self.slots[i];
        &self.names[a as usize..a as usize + n as usize]
    }
    fn apply(&mut self, r: Record) {
        if r.reason & 0x200 != 0 {
            if let Some(i) = self.lookup(r.id) {
                let i = i as usize;
                self.ids.remove(&r.id);
                if i < self.retired.len() {
                    self.retired[i] = true
                }
                self.waste += self.slots[i].1 as usize;
                self.slots[i] = (0, 0);
                self.masks[i] = 0;
                self.free.push(i)
            }
            return;
        }
        if r.reason & 0x1000 != 0 && r.reason & 0x2000 == 0 {
            return;
        }
        let i = if let Some(i) = self.lookup(r.id) {
            let i = i as usize;
            if self.parents[i] == r.parent && self.name(i) == r.name {
                return;
            }
            self.waste += self.slots[i].1 as usize;
            i
        } else {
            let i = self.free.pop().unwrap_or_else(|| {
                if self.slots.len() == self.slots.capacity() {
                    self.slots.reserve_exact(8192);
                    self.parents.reserve_exact(8192);
                    self.masks.reserve_exact(8192);
                }
                self.slots.push((0, 0));
                self.parents.push(0);
                self.masks.push(0);
                self.slots.len() - 1
            });
            self.ids.insert(r.id, i as u32);
            i
        };
        self.parents[i] = r.parent;
        self.slots[i] = (
            u32::try_from(self.names.len()).expect("name arena exceeds 4 GiB"),
            r.name.len() as u32,
        );
        self.masks[i] = signature(&r.name.to_lowercase());
        if self.names.capacity() - self.names.len() < r.name.len() {
            self.names.reserve_exact(524288)
        }
        self.names.push_str(&r.name)
    }
    pub fn update(&mut self) -> io::Result<usize> {
        let mut delta = Vec::new();
        let cursor = ntfs::scan(self.drive, Some(self.cursor), |r| {
            if r.reason & 0x3300 != 0 {
                delta.push(r)
            }
        })?;
        let count = delta.len();
        for r in delta {
            self.apply(r)
        }
        self.cursor = cursor;
        if self.waste > 1024 * 1024 && self.waste > self.names.len() / 5 {
            let mut next = String::with_capacity(self.names.len() - self.waste);
            for i in 0..self.slots.len() {
                let pos = next.len();
                next.push_str(self.name(i));
                self.slots[i].0 = pos as u32
            }
            self.names = next;
            self.waste = 0
        }
        Ok(count)
    }
    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }
    pub fn path(&self, mut i: usize) -> Option<PathBuf> {
        let mut parts = Vec::new();
        for _ in 0..512 {
            let name = self.name(i);
            if name.is_empty() {
                return None;
            }
            if name == "." || self.parents[i] & 0xffffffffffff == 5 {
                if name != "." {
                    parts.push(name)
                }
                let mut path = self
                    .root
                    .clone()
                    .unwrap_or_else(|| PathBuf::from(format!("{}:\\", self.drive)));
                for part in parts.into_iter().rev() {
                    path.push(part)
                }
                return Some(path);
            }
            parts.push(name);
            i = if self.dense {
                self.parents[i] as usize - 16
            } else {
                self.lookup(self.parents[i])? as usize
            };
        }
        None
    }
    pub fn search(&self, q: &str, k: usize) -> Vec<PathBuf> {
        self.ranked(q, k).into_iter().map(|r| r.2).collect()
    }
    pub fn ranked(&self, q: &str, k: usize) -> Vec<(u8, usize, PathBuf)> {
        self.matches(q, k, false)
    }
    // Exact and prefix hits outrank every fuzzy match across ALL disks.
    // Don't rescan a sparse volume for fuzzy matches if other volumes
    // already filled the global prefix budget.
    pub fn combined(disks: &[&Disk], q: &str, k: usize) -> Vec<(u8, usize, PathBuf)> {
        let mut found: Vec<_> = disks.iter().flat_map(|d| d.matches(q, k, true)).collect();
        if found.len() < k {
            found = disks.iter().flat_map(|d| d.ranked(q, k)).collect();
        }
        found.sort_unstable();
        found.truncate(k);
        found
    }
    fn matches(&self, q: &str, k: usize, only: bool) -> Vec<(u8, usize, PathBuf)> {
        let q = q.to_lowercase();
        let sig = signature(&q);
        let bits = sig & 0x00ff_ffff_ffff_ffff;
        let mut buf = vec![];
        let needle = Utf32Str::new(&q, &mut buf);
        let pass = |prefix_only: bool| {
            self.masks
                .par_chunks(32768)
                .enumerate()
                .flat_map_iter(|(b, chunk)| {
                    let mut best = BinaryHeap::new();
                    let mut matcher = None;
                    let mut chars = vec![];
                    for (off, &m) in chunk.iter().enumerate() {
                        if (prefix_only && m >> 56 != sig >> 56) || m == 0 || m & bits != bits {
                            continue;
                        }
                        let id = b * 32768 + off;
                        let s = self.name(id);
                        let prefix = if q.is_ascii() {
                            s.get(..q.len()).is_some_and(|p| p.eq_ignore_ascii_case(&q))
                        } else {
                            s.to_lowercase().starts_with(&q)
                        };
                        let rank = if prefix {
                            (if s.len() == q.len() { 0 } else { 1 }, s.len(), id)
                        } else {
                            if prefix_only {
                                continue;
                            }
                            if best.len() == k
                                && best.peek().is_some_and(|x: &(u8, usize, usize)| x.0 < 2)
                            {
                                continue;
                            }
                            let Some(score) = matcher
                                .get_or_insert_with(|| Matcher::new(Config::DEFAULT))
                                .fuzzy_match_greedy(Utf32Str::new(s, &mut chars), needle)
                            else {
                                continue;
                            };
                            (2, usize::MAX - score as usize, id)
                        };
                        if best.len() < k {
                            best.push(rank)
                        } else if let Some(mut worst) = best.peek_mut() {
                            if rank < *worst {
                                *worst = rank
                            }
                        }
                    }
                    best.into_iter()
                })
                .collect::<Vec<_>>()
        };
        let mut hits = pass(true);
        if !only && hits.len() < k {
            hits = pass(false)
        }
        hits.sort_unstable();
        hits.into_iter()
            .filter_map(|x| self.path(x.2).map(|p| (x.0, x.1, p)))
            .take(k)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(id: u64, parent: u64, name: &str, reason: u32) -> Record {
        Record {
            id,
            parent,
            name: name.into(),
            attrs: 0,
            reason,
        }
    }
    #[test]
    fn journal_rename_delete_and_slot_reuse() {
        let mut d = Disk {
            drive: 'C',
            ..Default::default()
        };
        d.apply(event(10, 5, "Проекты", 0));
        d.apply(event(11, 10, "Отчёт.txt", 0));
        d.freeze();
        assert_eq!(d.search("отч", 5), [PathBuf::from(r"C:\Проекты\Отчёт.txt")]);
        d.apply(event(10, 5, "Архив", 0x2000));
        assert_eq!(d.search("отч", 5), [PathBuf::from(r"C:\Архив\Отчёт.txt")]);
        d.apply(event(10, 5, "Архив", 0x200));
        d.apply(event(0x100000000000a, 5, "Другое", 0x100));
        assert!(d.search("отч", 5).is_empty());
        assert_eq!(d.len(), 2);
    }
    #[test]
    fn exact_beats_prefix_across_disks() {
        let mut c = Disk {
            drive: 'C',
            ..Default::default()
        };
        let mut d = Disk {
            drive: 'D',
            ..Default::default()
        };
        c.apply(event(7, 5, "Report.xlsx", 0));
        d.apply(event(8, 5, "report", 0));
        assert_eq!(
            Disk::combined(&[&c, &d], "REPORT", 1)[0].2,
            PathBuf::from(r"D:\report")
        );
        assert_eq!(Disk::combined(&[&c, &d], "rpt", 10).len(), 2);
    }
}
