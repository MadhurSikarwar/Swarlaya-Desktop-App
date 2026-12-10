//! Everything the web app kept in localStorage, in one JSON file in the
//! user's data folder. Keys are the web app's own, so the shape of what is
//! stored stays the same; values are JSON values rather than strings.
//!
//! Writes are batched: `set` marks the store dirty and `flush_if_due`
//! (called from the UI tick) writes it at most every half second, through a
//! temporary file so a crash never leaves a torn file behind.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

pub struct Store {
    path: Option<PathBuf>,
    map: Map<String, Value>,
    dirty_since: Option<Instant>,
}

const FLUSH_AFTER: Duration = Duration::from_millis(500);

pub fn data_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("SWARALAYA_DATA_DIR") {
        return Some(PathBuf::from(dir));
    }
    directories::ProjectDirs::from("", "", "Swaralaya").map(|d| d.data_dir().to_path_buf())
}

impl Store {
    pub fn open() -> Store {
        let path = data_dir().map(|d| d.join("store.json"));
        let map = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| match v {
                Value::Object(m) => Some(m),
                _ => None,
            })
            .unwrap_or_default();
        Store { path, map, dirty_since: None }
    }

    /// A store that is never written (tests).
    #[cfg(test)]
    pub fn memory() -> Store {
        Store { path: None, map: Map::new(), dirty_since: None }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.map.get(key)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.map.get(key).and_then(Value::as_str)
    }

    pub fn get_f64(&self, key: &str) -> Option<f64> {
        match self.map.get(key)? {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        let key = key.into();
        if self.map.get(&key) == Some(&value) {
            return;
        }
        self.map.insert(key, value);
        self.touch();
    }

    pub fn remove(&mut self, key: &str) {
        if self.map.remove(key).is_some() {
            self.touch();
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.map.iter()
    }

    fn touch(&mut self) {
        if self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
    }

    pub fn flush_if_due(&mut self) {
        if self.dirty_since.is_some_and(|t| t.elapsed() >= FLUSH_AFTER) {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        if self.dirty_since.take().is_none() {
            return;
        }
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        let bytes = match serde_json::to_vec(&self.map) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("store: {e}");
                return;
            }
        };
        if let Err(e) = std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)) {
            eprintln!("store: couldn't save {}: {e}", path.display());
        }
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.flush();
    }
}
