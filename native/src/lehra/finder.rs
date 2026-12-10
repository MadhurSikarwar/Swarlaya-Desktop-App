//! Raag finder (finder.js): search across the catalogue, favourites and
//! the recently played.

use std::sync::OnceLock;

use serde_json::Value;

use crate::catalogue::{instruments, short_taal};
use crate::store::Store;

pub const FAVOURITES_KEY: &str = "lehra_favourites_v1";
pub const RECENTS_KEY: &str = "lehra_recents_v1";
const MAX_FAVOURITES: usize = 24;
const MAX_RECENTS: usize = 6;
const MAX_RESULTS: usize = 8;

pub fn fold(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut s = String::with_capacity(lower.len());
    let mut space = false;
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            s.push(c);
            space = false;
        } else if !space {
            s.push(' ');
            space = true;
        }
    }
    s.replace("ee", "i").replace("oo", "u").replace("aa", "a").replace('w', "v").trim().to_string()
}

pub fn entry_key(instrument: &str, taal: &str, raag: &str) -> String {
    format!("{instrument}|{taal}|{raag}")
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub key: String,
    pub instrument: String,
    pub taal: String,
    pub taal_short: String,
    pub raag: String,
    pub beats: u32,
    raag_folded: String,
    haystack: String,
}

pub fn entries() -> &'static [Entry] {
    static E: OnceLock<Vec<Entry>> = OnceLock::new();
    E.get_or_init(|| {
        let mut out = Vec::new();
        for inst in instruments() {
            for t in &inst.taals {
                for r in &t.raags {
                    let taal_short = short_taal(&t.name).to_string();
                    let words = fold(&format!("{} {} {} {} beats", r.name, inst.name, taal_short, t.beats));
                    out.push(Entry {
                        key: entry_key(&inst.name, &t.name, &r.name),
                        instrument: inst.name.clone(),
                        taal: t.name.clone(),
                        taal_short,
                        raag: r.name.clone(),
                        beats: t.beats,
                        raag_folded: fold(&r.name),
                        haystack: format!("{words} {}", words.replace(' ', "")),
                    });
                }
            }
        }
        out
    })
}

pub fn by_key(key: &str) -> Option<&'static Entry> {
    entries().iter().find(|e| e.key == key)
}

pub fn search(query: &str) -> Vec<&'static Entry> {
    let folded = fold(query);
    let words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let rank = |e: &Entry| {
        if e.raag_folded.starts_with(words[0]) {
            0
        } else if e.raag_folded.contains(words[0]) {
            1
        } else {
            2
        }
    };
    let mut hits: Vec<&Entry> = entries().iter().filter(|e| words.iter().all(|w| e.haystack.contains(w))).collect();
    hits.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.raag.cmp(&b.raag)).then_with(|| a.instrument.cmp(&b.instrument)));
    hits.truncate(MAX_RESULTS);
    hits
}

pub fn load(store: &Store, key: &str) -> Vec<String> {
    match store.get(key) {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).filter(|k| by_key(k).is_some()).map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

fn save(store: &mut Store, key: &str, list: &[String]) {
    store.set(key, Value::Array(list.iter().cloned().map(Value::String).collect()));
}

pub fn toggle_favourite(store: &mut Store, key: &str) {
    let mut list = load(store, FAVOURITES_KEY);
    if let Some(i) = list.iter().position(|k| k == key) {
        list.remove(i);
    } else {
        list.insert(0, key.to_string());
        list.truncate(MAX_FAVOURITES);
    }
    save(store, FAVOURITES_KEY, &list);
}

pub fn remember_played(store: &mut Store, key: &str) {
    let mut list = load(store, RECENTS_KEY);
    if list.first().map(String::as_str) == Some(key) {
        return;
    }
    list.retain(|k| k != key);
    list.insert(0, key.to_string());
    list.truncate(MAX_RECENTS);
    save(store, RECENTS_KEY, &list);
}

/// (entry, favourite) for the chips row: favourites first, then recents that aren't favourites.
pub fn chips(store: &Store) -> Vec<(&'static Entry, bool)> {
    let favs = load(store, FAVOURITES_KEY);
    let recents: Vec<String> = load(store, RECENTS_KEY).into_iter().filter(|k| !favs.contains(k)).collect();
    favs.iter()
        .filter_map(|k| by_key(k).map(|e| (e, true)))
        .chain(recents.iter().filter_map(|k| by_key(k).map(|e| (e, false))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding() {
        assert_eq!(fold("Teen-Taal  (16)"), "tin tal 16");
        assert_eq!(fold("Bhoopali"), "bhupali");
        assert_eq!(fold("Jhaptaal"), "jhaptal");
    }

    #[test]
    fn search_ranks_prefix_first() {
        let r = search("teen taal");
        assert!(!r.is_empty());
        assert!(r.iter().all(|e| e.taal.starts_with("Teentaal")));
        assert!(search("zzzz").is_empty());
    }

    #[test]
    fn favourites_and_recents() {
        let mut s = Store::memory();
        let e = &entries()[0];
        toggle_favourite(&mut s, &e.key);
        remember_played(&mut s, &e.key);
        remember_played(&mut s, &entries()[1].key);
        let c = chips(&s);
        assert_eq!(c.len(), 2);
        assert!(c[0].1 && !c[1].1);
        toggle_favourite(&mut s, &e.key);
        assert_eq!(chips(&s).len(), 2);
    }
}
