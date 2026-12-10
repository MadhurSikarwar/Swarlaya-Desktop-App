//! The lehra catalogue (instrument → taal → raag) and the taal helpers of
//! theka.js: roles of the matras, vibhag markers and the theka's bols.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct RaagEntry {
    pub name: String,
    pub file: String,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Taal {
    pub name: String,
    pub beats: u32,
    #[serde(default = "one")]
    pub cycles: u32,
    #[serde(default)]
    pub taali: Vec<u32>,
    #[serde(default)]
    pub khali: Vec<u32>,
    pub min: u32,
    pub max: u32,
    #[serde(default)]
    pub theka: Option<String>,
    pub tempos: Vec<u32>,
    pub raags: Vec<RaagEntry>,
}

fn one() -> u32 {
    1
}

#[derive(Deserialize, Debug, Clone)]
pub struct Instrument {
    pub name: String,
    pub tuning: f64,
    pub taals: Vec<Taal>,
}

pub fn instruments() -> &'static [Instrument] {
    static CAT: OnceLock<Vec<Instrument>> = OnceLock::new();
    CAT.get_or_init(|| serde_json::from_str(include_str!("../data/catalogue.json")).expect("catalogue.json"))
}

pub fn instrument(name: &str) -> Option<&'static Instrument> {
    instruments().iter().find(|i| i.name == name)
}

pub fn taal(instrument_name: &str, taal_name: &str) -> Option<&'static Taal> {
    instrument(instrument_name)?.taals.iter().find(|t| t.name == taal_name)
}

pub fn raag(instrument_name: &str, taal_name: &str, raag_name: &str) -> Option<&'static RaagEntry> {
    taal(instrument_name, taal_name)?.raags.iter().find(|r| r.name == raag_name)
}

/// 'Teentaal (16 beats)' → 'Teentaal'
pub fn short_taal(name: &str) -> &str {
    match name.find(" (") {
        Some(i) if name.ends_with(')') => &name[..i],
        _ => name,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Sam,
    Taali,
    Khali,
}

impl Taal {
    pub fn cycle_length(&self) -> u32 {
        self.beats / self.cycles.max(1)
    }

    pub fn matra_in_cycle(&self, matra: i64) -> u32 {
        let len = self.cycle_length() as i64;
        (((matra - 1) % len + len) % len + 1) as u32
    }

    pub fn role(&self, matra: i64) -> Option<Role> {
        let m = self.matra_in_cycle(matra);
        if m == 1 {
            Some(Role::Sam)
        } else if self.taali.contains(&m) {
            Some(Role::Taali)
        } else if self.khali.contains(&m) {
            Some(Role::Khali)
        } else {
            None
        }
    }

    /// matra → marker ('X', '0', '2', '3', …) at the start of each vibhag.
    pub fn vibhag_markers(&self) -> BTreeMap<u32, String> {
        let mut starts: Vec<u32> = std::iter::once(1).chain(self.taali.iter().copied()).chain(self.khali.iter().copied()).collect();
        starts.sort_unstable();
        starts.dedup();
        let sam_is_khali = self.khali.contains(&1);
        let mut n = if sam_is_khali { 1 } else { 2 };
        let mut out = BTreeMap::new();
        for m in starts {
            let marker = if m == 1 {
                if sam_is_khali { "0".to_string() } else { "X".to_string() }
            } else if self.khali.contains(&m) {
                "0".to_string()
            } else {
                let s = n.to_string();
                n += 1;
                s
            };
            out.insert(m, marker);
        }
        out
    }

    pub fn theka_vibhags(&self) -> Option<Vec<Vec<String>>> {
        let t = self.theka.as_ref()?;
        Some(t.split('|').map(|v| v.split_whitespace().map(str::to_string).collect()).collect())
    }

    /// One avartan: (matra, role, marker, bol) for matras 1…cycle length.
    pub fn cycle(&self) -> Vec<CycleMatra> {
        let len = self.cycle_length();
        let markers = self.vibhag_markers();
        let bols: Option<Vec<String>> = self
            .theka_vibhags()
            .map(|v| v.into_iter().flatten().collect::<Vec<_>>())
            .filter(|b| b.len() == len as usize);
        (1..=len)
            .map(|m| CycleMatra {
                matra: m,
                role: self.role(m as i64),
                marker: markers.get(&m).cloned().unwrap_or_default(),
                bol: bols.as_ref().map(|b| b[m as usize - 1].clone()).unwrap_or_default(),
            })
            .collect()
    }

    /// The theka over every cycle of the recording: (matra, bol, marker), or
    /// None when there is no theka or it doesn't match the cycle.
    pub fn theka_matras(&self) -> Option<Vec<(u32, String, String)>> {
        let vibhags = self.theka_vibhags()?;
        let len = self.cycle_length();
        if vibhags.iter().map(Vec::len).sum::<usize>() != len as usize {
            return None;
        }
        let markers = self.vibhag_markers();
        let mut out = Vec::new();
        for c in 0..self.cycles.max(1) {
            let mut m = 1;
            for v in &vibhags {
                for (i, bol) in v.iter().enumerate() {
                    let marker = if i == 0 { markers.get(&m).cloned().unwrap_or_default() } else { String::new() };
                    out.push((c * len + m, bol.clone(), marker));
                    m += 1;
                }
            }
        }
        Some(out)
    }
}

#[derive(Clone, Debug)]
pub struct CycleMatra {
    pub matra: u32,
    pub role: Option<Role>,
    pub marker: String,
    pub bol: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_loads() {
        let cat = instruments();
        assert_eq!(cat.len(), 4);
        assert_eq!(cat[0].name, "Sarangi");
        let teen = cat.iter().flat_map(|i| &i.taals).find(|t| t.name.starts_with("Teentaal")).unwrap();
        assert_eq!(teen.beats, 16);
        let m = teen.vibhag_markers();
        assert_eq!(m.get(&1).map(String::as_str), Some("X"));
        assert_eq!(m.get(&9).map(String::as_str), Some("0"));
        assert_eq!(short_taal("Teentaal (16 beats)"), "Teentaal");
    }

    #[test]
    fn roopak_sam_is_khali() {
        let t = instruments()[0].taals.iter().find(|t| t.name == "Roopak (7 beats)").unwrap();
        let m = t.vibhag_markers();
        assert_eq!(m.get(&1).map(String::as_str), Some("0"));
        assert_eq!(m.get(&4).map(String::as_str), Some("1"));
        assert_eq!(t.cycle()[0].bol, "Tin");
    }
}
