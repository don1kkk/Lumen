use crate::Index;
use rusqlite::Connection;
use std::{collections::HashMap, path::PathBuf};
type Key = (String, i64);
pub struct Catalog {
    index: Index,
    keys: Vec<Key>,
    nodes: HashMap<Key, (i64, String)>,
}
impl Catalog {
    pub fn load(db: &Connection) -> rusqlite::Result<Self> {
        let mut nodes: HashMap<Key, (i64, String)> = HashMap::new();
        let mut stmt =
            db.prepare("SELECT volume,frn,parent,name FROM nodes ORDER BY volume,frn")?;
        let mut rows = stmt.query([])?;
        let mut keys = vec![];
        while let Some(r) = rows.next()? {
            let key: Key = (r.get(0)?, r.get(1)?);
            keys.push(key.clone());
            nodes.insert(key, (r.get(2)?, r.get(3)?));
        }
        let index = Index::new(keys.iter().map(|k| nodes[k].1.clone()).collect());
        Ok(Self { index, keys, nodes })
    }
    fn path(&self, id: usize) -> Option<PathBuf> {
        let mut key = self.keys[id].clone();
        let mut parts = vec![];
        for _ in 0..512 {
            let (parent, name) = self.nodes.get(&key)?;
            if key.1 == *parent {
                let mut p = PathBuf::from(format!("{}:\\", key.0));
                for part in parts.into_iter().rev() {
                    p.push(part)
                }
                return Some(p);
            }
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "node_modules" | ".git" | "$recycle.bin" | "system volume information"
            ) || name.contains(['\\', '/', ':'])
                || name == ".."
            {
                return None;
            }
            parts.push(name);
            key.1 = *parent;
        }
        None
    }
    pub fn find(&self, q: &str) -> Vec<PathBuf> {
        self.index
            .search(q, 300)
            .into_iter()
            .filter_map(|i| self.path(i))
            .take(100)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rebuilds_path_and_skips_excluded_ancestors() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../../schema.sql")).unwrap();
        db.execute_batch("INSERT INTO volumes VALUES('C','C:',1,0);
        INSERT INTO nodes VALUES ('C',5,5,'.',16),('C',6,5,'src',16),('C',7,6,'main.rs',0),('C',8,5,'.git',16),('C',9,8,'main.rs',0);").unwrap();
        assert_eq!(
            Catalog::load(&db).unwrap().find("main"),
            vec![PathBuf::from(r"C:\src\main.rs")]
        );
    }
}
