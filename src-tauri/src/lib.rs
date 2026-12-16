use nucleo_matcher::{Config, Matcher, Utf32Str};
use rayon::prelude::*;
use std::collections::BinaryHeap;
pub mod ntfs;
fn mask(s: &str) -> u64 {
    s.bytes().fold(0, |m, b| m | 1 << (b % 64))
}
pub struct Index {
    names: Vec<String>,
    masks: Vec<u64>,
}
impl Index {
    pub fn new(names: Vec<String>) -> Self {
        let names: Vec<_> = names.into_par_iter().map(|s| s.to_lowercase()).collect();
        let masks = names.iter().map(|s| mask(s)).collect();
        Self { names, masks }
    }
    pub fn search(&self, q: &str, k: usize) -> Vec<usize> {
        if q.is_empty() {
            return (0..self.names.len().min(k)).collect();
        }
        let q = q.to_lowercase();
        let bits = mask(&q);
        let mut qb = vec![];
        let needle = Utf32Str::new(&q, &mut qb);
        // Each worker retains only its own best K. Row id breaks ties.
        let mut hits: Vec<_> = self
            .masks
            .par_chunks(65536)
            .enumerate()
            .flat_map_iter(|(block, chunk)| {
                let mut best = BinaryHeap::new();
                let mut buf = vec![];
                let mut matcher = None;
                for (offset, &m) in chunk.iter().enumerate() {
                    if m & bits != bits {
                        continue;
                    }
                    let id = block * 65536 + offset;
                    let s = &self.names[id];
                    let rank = if s == &q {
                        (0, 0)
                    } else if s.starts_with(&q) {
                        (1, s.len())
                    } else {
                        if best.len() == k
                            && best.peek().is_some_and(|x: &(u8, usize, usize)| x.0 < 2)
                        {
                            continue;
                        }
                        let Some(score) = matcher
                            .get_or_insert_with(|| Matcher::new(Config::DEFAULT))
                            .fuzzy_match(Utf32Str::new(s, &mut buf), needle)
                        else {
                            continue;
                        };
                        (2, usize::MAX - score as usize)
                    };
                    best.push((rank.0, rank.1, id));
                    if best.len() > k {
                        best.pop();
                    }
                }
                best.into_iter()
            })
            .collect();
        hits.sort_unstable();
        hits.into_iter().take(k).map(|x| x.2).collect()
    }
}
#[test]
fn order() {
    let i = Index::new(["файлы", "ФЛ", "флэш", "нет"].map(String::from).into());
    assert_eq!(i.search("фл", 10), [1, 2, 0]);
}

#[cfg(feature = "rusqlite")]
pub mod catalog;
pub mod live;
