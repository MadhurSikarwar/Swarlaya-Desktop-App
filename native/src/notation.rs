//! The notation studio (notation/notation.js, library.js): a grid of matras
//! per line in Bhatkhande or Paluskar style, tabla bols or swaras, English or
//! Hindi, with templates, undo/redo, playback, a library, JSON files, share
//! codes and PDF export.

use std::time::Instant;

use iced::Task;
use serde_json::{json, Value};

use crate::app::Message;
use crate::audio::graph::AudioCmd;
use crate::ctx::{blocking, Ctx, ToastKind};
use crate::dsp::voice::Bus;
use crate::synth::{play_bol, play_swar};

pub const LIBRARY_KEY: &str = "notation_library_v1";
const DOC_VERSION: u64 = 1;
const MAX_CELL: usize = 200;
const HISTORY_MAX: usize = 50;
const SCHEDULE_AHEAD: f64 = 0.1;
pub const CELL_INPUT: &str = "ns-cell";

pub struct TaalConfig {
    pub id: &'static str,
    pub name: &'static str,
    pub matras: usize,
    pub vibhags: &'static [usize],
    pub tali_khali: &'static [&'static str],
}

pub const TAALS: [TaalConfig; 8] = [
    TaalConfig { id: "16", name: "Teentaal", matras: 16, vibhags: &[4, 4, 4, 4], tali_khali: &["X", "2", "0", "3"] },
    TaalConfig { id: "12", name: "Ektaal", matras: 12, vibhags: &[2, 2, 2, 2, 2, 2], tali_khali: &["X", "0", "2", "0", "3", "4"] },
    TaalConfig { id: "10", name: "Jhaptaal", matras: 10, vibhags: &[2, 3, 2, 3], tali_khali: &["X", "2", "0", "3"] },
    TaalConfig { id: "8", name: "Keharwa", matras: 8, vibhags: &[4, 4], tali_khali: &["X", "0"] },
    TaalConfig { id: "7", name: "Rupak", matras: 7, vibhags: &[3, 2, 2], tali_khali: &["0", "1", "2"] },
    TaalConfig { id: "6", name: "Dadra", matras: 6, vibhags: &[3, 3], tali_khali: &["X", "0"] },
    TaalConfig { id: "14", name: "Dhamar", matras: 14, vibhags: &[5, 2, 3, 4], tali_khali: &["X", "2", "0", "3"] },
    TaalConfig { id: "14_deep", name: "Deepchandi", matras: 14, vibhags: &[3, 4, 3, 4], tali_khali: &["X", "2", "0", "3"] },
];

pub fn taal_config(id: &str) -> &'static TaalConfig {
    TAALS.iter().find(|t| t.id == id).unwrap_or(&TAALS[0])
}

pub fn palette(mode: Mode, lang: Lang) -> &'static [&'static str] {
    match (mode, lang) {
        (Mode::Tabla, Lang::En) => &[
            "Dha", "Dhin", "Dhun", "Tin", "Ta", "Na", "Ge", "Ke", "Kat", "Tit", "Tirakita", "Tete", "Dhage", "Dhere Dhere", "Trkt", "Tun", "Ti", "Ra", "Ki", "Ta", "-",
        ],
        (Mode::Tabla, Lang::Hi) => &[
            "धा", "धिन", "धुन", "तिन", "ता", "ना", "गे", "के", "कत", "टिट", "तिरकिट", "टेटे", "धागे", "धेरे धेरे", "त्रक्ट", "तुन", "ती", "र", "की", "टा", "-", "ऽ",
        ],
        (Mode::Vocal, Lang::En) => &["Sa", "Re", "Ga", "Ma", "Pa", "Dha", "Ni", "S", "R", "G", "M", "P", "D", "N", "-"],
        (Mode::Vocal, Lang::Hi) => &["सा", "रे", "ग", "म", "प", "ध", "नि", "-", "ऽ"],
    }
}

fn en_to_hi(t: &str) -> Option<&'static str> {
    Some(match t {
        "s" | "sa" | "ṡ" => "सा",
        "r" | "re" | "ṙ" => "रे",
        "g" | "ga" | "ġ" => "ग",
        "m" | "ma" => "म",
        "p" | "pa" => "प",
        "d" => "ध",
        "n" | "ni" | "ṇ" => "नि",
        "dha" => "धा",
        "dhin" => "धिन",
        "dhun" => "धुन",
        "tin" => "तिन",
        "ta" => "ता",
        "na" => "ना",
        "ge" => "गे",
        "ke" => "के",
        "kat" => "कत",
        "tit" => "टिट",
        "tirakita" => "तिरकिट",
        "tete" => "टेटे",
        "dhage" => "धागे",
        "dhere" => "धेरे",
        "trkt" => "त्रक्ट",
        "tun" => "तुन",
        "ti" => "ती",
        "ra" => "र",
        "ki" => "की",
        "-" => "-",
        "ऽ" => "ऽ",
        _ => return None,
    })
}

fn hi_to_en(t: &str) -> Option<&'static str> {
    Some(match t {
        "सा" => "Sa",
        "रे" => "Re",
        "ग" => "Ga",
        "म" => "Ma",
        "प" => "Pa",
        "ध" => "Dha",
        "नि" => "Ni",
        "धा" => "Dha",
        "धिन" => "Dhin",
        "धुन" => "Dhun",
        "तिन" => "Tin",
        "ता" => "Ta",
        "ना" => "Na",
        "गे" => "Ge",
        "के" => "Ke",
        "कत" => "Kat",
        "टिट" => "Tit",
        "तिरकिट" => "Tirakita",
        "टेटे" => "Tete",
        "धागे" => "Dhage",
        "धेरे" => "Dhere",
        "त्रक्ट" => "Trkt",
        "तुन" => "Tun",
        "ती" => "Ti",
        "र" => "Ra",
        "की" => "Ki",
        "टा" => "Ta",
        "-" => "-",
        "ऽ" => "-",
        _ => return None,
    })
}

pub fn translate_token(token: &str, to: Lang, mode: Mode) -> String {
    let clean = token.trim();
    if clean.is_empty() {
        return String::new();
    }
    match to {
        Lang::Hi => {
            let stripped: String = clean.chars().filter(|c| !matches!(c, '\u{0323}' | '\u{0331}' | '\u{0307}' | '\u{0951}')).collect::<String>().to_lowercase();
            if stripped == "dha" && mode == Mode::Vocal {
                return "ध".into();
            }
            en_to_hi(&stripped).map_or_else(|| clean.to_string(), str::to_string)
        }
        Lang::En => hi_to_en(clean).map_or_else(|| clean.to_string(), str::to_string),
    }
}

pub fn translate_content(content: &str, to: Lang, mode: Mode) -> String {
    if content.is_empty() || content == "-" || content == "ऽ" {
        return content.to_string();
    }
    content.split(' ').map(|t| translate_token(t, to, mode)).collect::<Vec<_>>().join(" ")
}

/// A precomposed letter with a dot above or below, split (NFD) for the swaras.
fn decompose(c: char) -> (char, Option<char>) {
    const ABOVE: char = '\u{0307}';
    const BELOW: char = '\u{0323}';
    match c {
        'Ṡ' => ('S', Some(ABOVE)),
        'ṡ' => ('s', Some(ABOVE)),
        'Ṙ' => ('R', Some(ABOVE)),
        'ṙ' => ('r', Some(ABOVE)),
        'Ġ' => ('G', Some(ABOVE)),
        'ġ' => ('g', Some(ABOVE)),
        'Ṁ' => ('M', Some(ABOVE)),
        'ṁ' => ('m', Some(ABOVE)),
        'Ṗ' => ('P', Some(ABOVE)),
        'ṗ' => ('p', Some(ABOVE)),
        'Ḋ' => ('D', Some(ABOVE)),
        'ḋ' => ('d', Some(ABOVE)),
        'Ṅ' => ('N', Some(ABOVE)),
        'ṅ' => ('n', Some(ABOVE)),
        'Ṣ' => ('S', Some(BELOW)),
        'ṣ' => ('s', Some(BELOW)),
        'Ṛ' => ('R', Some(BELOW)),
        'ṛ' => ('r', Some(BELOW)),
        'Ṃ' => ('M', Some(BELOW)),
        'ṃ' => ('m', Some(BELOW)),
        'Ḍ' => ('D', Some(BELOW)),
        'ḍ' => ('d', Some(BELOW)),
        'Ṇ' => ('N', Some(BELOW)),
        'ṇ' => ('n', Some(BELOW)),
        other => (other, None),
    }
}

/// Frequency of a sung swara token with its cell modifier, or None for
/// anything that isn't a swara (the words of a bandish stay silent).
pub fn swar_frequency(token: &str, modifier: Option<Modifier>, sa: f64, mode: Mode) -> Option<f64> {
    let en = translate_token(token, Lang::En, mode);
    let mut base = String::new();
    let (mut above, mut below) = (false, false);
    for c in en.chars() {
        let (b, mark) = decompose(c);
        match mark {
            Some('\u{0307}') => above = true,
            Some(_) => below = true,
            None => {}
        }
        match b {
            '\u{0307}' => above = true,
            '\u{0323}' => below = true,
            // other combining marks (underline U+0331, udatta U+0951) carry no saptak
            '\u{0300}'..='\u{036f}' | '\u{0951}' => {}
            _ => base.push(b),
        }
    }
    let key = base.to_lowercase();
    let name = match key.as_str() {
        "s" => "sa",
        "r" => "re",
        "g" => "ga",
        "m" => "ma",
        "p" => "pa",
        "d" | "dh" => "dha",
        "n" => "ni",
        k => k,
    };
    let (shuddh, komal, tivra): (f64, Option<f64>, Option<f64>) = match name {
        "sa" => (1.0, None, None),
        "re" => (9.0 / 8.0, Some(16.0 / 15.0), None),
        "ga" => (5.0 / 4.0, Some(6.0 / 5.0), None),
        "ma" => (4.0 / 3.0, None, Some(45.0 / 32.0)),
        "pa" => (1.5, None, None),
        "dha" => (5.0 / 3.0, Some(8.0 / 5.0), None),
        "ni" => (15.0 / 8.0, Some(16.0 / 9.0), None),
        _ => return None,
    };
    let mut ratio = shuddh;
    if modifier == Some(Modifier::Underline) {
        if let Some(k) = komal {
            ratio = k;
        }
    }
    if modifier == Some(Modifier::Vertical) {
        if let Some(t) = tivra {
            ratio = t;
        }
    }
    if modifier == Some(Modifier::DotAbove) || (modifier.is_none() && above) {
        ratio *= 2.0;
    }
    if modifier == Some(Modifier::DotBelow) || (modifier.is_none() && below) {
        ratio /= 2.0;
    }
    Some(sa * ratio)
}

/// Matras per displayed line: the whole cycle if it fits in `fit` matras,
/// else the fewest, most even lines of whole vibhags.
pub fn matras_per_line(vibhags: &[usize], fit: usize) -> usize {
    let sum: usize = vibhags.iter().sum();
    if sum <= fit {
        return sum;
    }
    fn longest(v: &[usize], start: usize, lines: usize) -> usize {
        if lines == 1 {
            return v[start..].iter().sum();
        }
        let mut best = usize::MAX;
        let mut run = 0;
        for end in start..=v.len() - lines {
            run += v[end];
            best = best.min(run.max(longest(v, end + 1, lines - 1)));
        }
        best
    }
    for lines in 2..=vibhags.len() {
        let len = longest(vibhags, 0, lines);
        if len <= fit {
            return len;
        }
    }
    vibhags.iter().copied().max().unwrap_or(sum)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Tabla,
    Vocal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    Bhatkhande,
    Paluskar,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Hi,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modifier {
    Underline,
    DotBelow,
    DotAbove,
    Vertical,
}

impl Modifier {
    pub fn id(self) -> &'static str {
        match self {
            Modifier::Underline => "underline",
            Modifier::DotBelow => "dot-below",
            Modifier::DotAbove => "dot-above",
            Modifier::Vertical => "vertical",
        }
    }
    pub fn from_id(s: &str) -> Option<Self> {
        Some(match s {
            "underline" => Modifier::Underline,
            "dot-below" => Modifier::DotBelow,
            "dot-above" => Modifier::DotAbove,
            "vertical" => Modifier::Vertical,
            _ => return None,
        })
    }
}

/// (modifier or None for "clear", icon, title)
pub const FORMAT_OPTS: [(Option<Modifier>, &str, &str); 5] = [
    (Some(Modifier::Underline), "R̲", "Underline (Komal / Double Speed)"),
    (Some(Modifier::DotBelow), "Ṣ", "Mandra Saptak (Dot Below / Dot Above in Paluskar)"),
    (Some(Modifier::DotAbove), "Ṡ", "Taar Saptak (Dot Above / Line Above in Paluskar)"),
    (Some(Modifier::Vertical), "M|", "Tivra (Vertical Line / Slanted Stroke in Paluskar)"),
    (None, "⨂", "Clear Format"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub content: String,
    pub modifier: Option<Modifier>,
}

impl Cell {
    fn rest() -> Cell {
        Cell { content: "-".into(), modifier: None }
    }
}

type Lines = Vec<Vec<Cell>>;

fn blank_line(matras: usize) -> Vec<Cell> {
    vec![Cell::rest(); matras]
}

pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    /// each cell "content" or "content|modifier"
    pub lines: &'static [&'static [&'static str]],
}

pub fn templates(mode: Mode) -> &'static [Template] {
    const TABLA: [Template; 3] = [
        Template {
            id: "kaida",
            name: "Kaida (Teentaal)",
            title: "Teentaal Kaida - Dha Ti Ta",
            lines: &[&[
                "Dha Ti Ta Dha", "Ti Ta Dha Dha", "Ti Ta Dha Ge", "Na Dha Ti Ta", "Ta Ti Ta Ta", "Ti Ta Ta Ta", "Ti Ta Dha Ge", "Na Dha Ti Ta", "Dha Ti Ta Dha", "Ti Ta Dha Dha", "Ti Ta Dha Ge",
                "Na Dha Ti Ta", "Dha Ti Ta Dha", "Ti Ta Dha Ge", "Na Dha Ti Ta", "-",
            ]],
        },
        Template {
            id: "rela",
            name: "Rela (Teentaal)",
            title: "Teentaal Rela - Tirakita",
            lines: &[&[
                "Tirakita Dha Tirakita", "Dha Dha Tirakita", "Dha Ge Na Dha", "Tirakita Dha Ge", "Tirakita Ta Tirakita", "Ta Ta Tirakita", "Dha Ge Na Dha", "Tirakita Dha Ge",
                "Dha Tirakita Dha", "Dha Tirakita Dha", "Dha Ge Na Dha", "Tirakita Dha Ge", "Dha Tirakita Dha", "Tirakita Dha Ge", "Na Dha Ti Ta", "-",
            ]],
        },
        Template {
            id: "tukda",
            name: "Tukda (Teentaal)",
            title: "Teentaal Tukda - Kat Ta",
            lines: &[&[
                "Kat Ta Kat Ta", "Dhere Dhere Kat Ta", "Kat Ta Dhere Dhere", "Kat Ta Kat Ta", "Kat Ta Kat Ta", "Dhere Dhere Kat Ta", "Kat Ta Dhere Dhere", "Kat Ta Kat Ta", "Kat Ta Kat Ta",
                "Dhere Dhere Kat Ta", "Kat Ta Dhere Dhere", "Kat Ta Kat Ta", "Dha - - -", "- - - -", "- - - -", "-",
            ]],
        },
    ];
    const VOCAL: [Template; 3] = [
        Template {
            id: "yaman",
            name: "Sargam Geet (Raag Yaman)",
            title: "Sargam Geet - Raag Yaman (Teentaal)",
            lines: &[
                &["Ṇ|dot-below", "R", "G", "M|vertical", "P", "D", "N", "Ṡ|dot-above", "Ṡ|dot-above", "N", "D", "P", "M|vertical", "G", "R", "S"],
                &["G", "G", "R", "S", "Ṇ|dot-below", "R", "G", "M|vertical", "P", "D", "P", "M|vertical", "G", "R", "G", "S"],
            ],
        },
        Template {
            id: "bhairav",
            name: "Chhota Khayal Bandish (Raag Bhairav)",
            title: "Bandish - Raag Bhairav (Teentaal)",
            lines: &[
                &["Jaa", "go", "Mo", "ri", "S", "R|underline", "G", "M", "P", "D|underline", "N", "Ṡ|dot-above", "Ṡ|dot-above", "N", "D|underline", "P"],
                &["Pyaare", "tum", "bin", "ho", "M", "G", "R|underline", "S", "G", "M", "P", "D|underline", "N", "D|underline", "P", "-"],
            ],
        },
        Template {
            id: "bilawal",
            name: "Lakshan Geet (Raag Bilawal)",
            title: "Lakshan Geet - Raag Bilawal (Teentaal)",
            lines: &[&["Bi", "la", "wa", "l", "S", "R", "G", "M", "P", "D", "N", "Ṡ|dot-above", "Ṡ|dot-above", "N", "D", "P"]],
        },
    ];
    match mode {
        Mode::Tabla => &TABLA,
        Mode::Vocal => &VOCAL,
    }
}

/// A composition as saved, shared and exported.
#[derive(Clone, Debug, PartialEq)]
pub struct Composition {
    pub title: String,
    pub mode: Mode,
    pub system: System,
    pub language: Lang,
    pub taal: String,
    pub lines: Lines,
}

pub fn serialize(c: &Composition) -> Value {
    let lines: Vec<Value> = c
        .lines
        .iter()
        .map(|l| Value::Array(l.iter().map(|m| match m.modifier { Some(md) => json!([m.content, md.id()]), None => json!(m.content) }).collect()))
        .collect();
    json!({
        "app": "swaralaya-notation",
        "v": DOC_VERSION,
        "title": c.title,
        "mode": if c.mode == Mode::Vocal { "vocal" } else { "tabla" },
        "system": if c.system == System::Paluskar { "paluskar" } else { "bhatkhande" },
        "language": if c.language == Lang::Hi { "hi" } else { "en" },
        "taal": c.taal,
        "lines": lines,
    })
}

/// Validate a stored, imported or shared composition.
pub fn deserialize(obj: &Value) -> Result<Composition, String> {
    let o = obj.as_object().filter(|o| o.get("app").and_then(Value::as_str) == Some("swaralaya-notation")).ok_or("Not a Swaralaya composition")?;
    if o.get("v").and_then(Value::as_u64) != Some(DOC_VERSION) {
        return Err("This composition was made by a newer version".into());
    }
    let taal = match o.get("taal") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(v) => v.to_string(),
        None => "undefined".into(),
    };
    let cfg = TAALS.iter().find(|t| t.id == taal).ok_or_else(|| format!("Unknown taal \"{taal}\""))?;
    let lines = o.get("lines").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or("The composition has no lines")?;
    let lines: Lines = lines
        .iter()
        .take(500)
        .map(|line| {
            let cells = line.as_array().cloned().unwrap_or_default();
            (0..cfg.matras)
                .map(|i| {
                    let c = cells.get(i);
                    let (content, modifier) = match c {
                        Some(Value::Array(a)) => (a.first().cloned(), a.get(1).and_then(Value::as_str).and_then(Modifier::from_id)),
                        other => (other.cloned(), None),
                    };
                    let content = match content {
                        Some(Value::String(s)) if !s.is_empty() => s.chars().take(MAX_CELL).collect(),
                        _ => "-".to_string(),
                    };
                    Cell { content, modifier }
                })
                .collect()
        })
        .collect();
    let s = |k: &str| o.get(k).and_then(Value::as_str);
    Ok(Composition {
        title: s("title").map_or_else(|| "Untitled Composition".to_string(), |t| t.chars().take(120).collect()),
        mode: if s("mode") == Some("vocal") { Mode::Vocal } else { Mode::Tabla },
        system: if s("system") == Some("paluskar") { System::Paluskar } else { System::Bhatkhande },
        language: if s("language") == Some("hi") { Lang::Hi } else { Lang::En },
        taal,
        lines,
    })
}

#[derive(Clone, Debug)]
pub struct LibraryEntry {
    pub name: String,
    pub doc: Value,
    pub saved: i64,
}

pub fn load_library(ctx: &Ctx) -> Vec<LibraryEntry> {
    let v = match ctx.store.get(LIBRARY_KEY) {
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok(),
        Some(v) => Some(v.clone()),
        None => None,
    };
    v.and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| {
            let name = e.get("name")?.as_str()?.to_string();
            let doc = e.get("doc").filter(|d| !d.is_null())?.clone();
            Some(LibraryEntry { name, doc, saved: e.get("saved").and_then(Value::as_i64).unwrap_or(0) })
        })
        .collect()
}

fn store_library(ctx: &mut Ctx, list: &[LibraryEntry]) {
    let arr: Vec<Value> = list.iter().map(|e| json!({"name": e.name, "doc": e.doc, "saved": e.saved})).collect();
    ctx.store.set(LIBRARY_KEY, Value::Array(arr));
}

#[derive(Clone, Debug)]
pub enum Msg {
    Mode(Mode),
    System(System),
    Lang(Lang),
    Taal(String),
    Template(String),
    Title(String),
    Select(usize, usize),
    CellInput(String),
    CellNext,
    Insert(String),
    Format(Option<Modifier>),
    PaletteSearch(String),
    AddLine,
    Undo,
    Redo,
    TogglePlay,
    // library
    SaveName(String),
    Save,
    SaveQuick,
    Open(usize),
    Delete(String),
    ConfirmDelete(Option<String>),
    ExportJson,
    ImportJson,
    Imported(Result<(String, String), String>),
    Share,
    ShareInput(String),
    OpenShared,
    ExportPdf,
    PdfDone(Result<std::path::PathBuf, String>),
}

pub struct Notation {
    pub mode: Mode,
    pub system: System,
    pub language: Lang,
    pub taal: String,
    pub title: String,
    pub lines: Lines,
    pub active: (usize, usize),
    pub palette_search: String,
    history: Vec<Lines>,
    history_index: usize,
    typed: bool,
    // playback (follows the Lehra player's tempo and Sa)
    pub bpm: u32,
    pub sa: f64,
    playing: bool,
    next_time: f64,
    cur: (usize, usize),
    marks: Vec<(f64, usize, usize)>,
    pub playing_cell: Option<(usize, usize)>,
    // library
    pub save_name: String,
    pub share_code: String,
    pub share_input: String,
    pub library_status: String,
    pub confirm_delete: Option<String>,
    pub saved_flash: Option<Instant>,
    pub exporting_pdf: bool,
}

impl Notation {
    pub fn new(_ctx: &Ctx) -> Self {
        let mut n = Notation {
            mode: Mode::Tabla,
            system: System::Bhatkhande,
            language: Lang::En,
            taal: "16".into(),
            title: "Untitled Composition".into(),
            lines: vec![blank_line(16)],
            active: (0, 0),
            palette_search: String::new(),
            history: Vec::new(),
            history_index: 0,
            typed: false,
            bpm: 100,
            sa: 146.83,
            playing: false,
            next_time: 0.0,
            cur: (0, 0),
            marks: Vec::new(),
            playing_cell: None,
            save_name: String::new(),
            share_code: String::new(),
            share_input: String::new(),
            library_status: String::new(),
            confirm_delete: None,
            saved_flash: None,
            exporting_pdf: false,
        };
        n.commit_history();
        n
    }

    pub fn config(&self) -> &'static TaalConfig {
        taal_config(&self.taal)
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn animating(&self) -> bool {
        self.playing || self.saved_flash.is_some()
    }

    pub fn can_undo(&self) -> bool {
        self.history_index > 0
    }

    pub fn can_redo(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    pub fn composition(&self) -> Composition {
        Composition {
            title: if self.title.is_empty() { "Untitled Composition".into() } else { self.title.clone() },
            mode: self.mode,
            system: self.system,
            language: self.language,
            taal: self.taal.clone(),
            lines: self.lines.clone(),
        }
    }

    fn commit_history(&mut self) {
        self.typed = false;
        if self.history.get(self.history_index) == Some(&self.lines) && !self.history.is_empty() {
            return;
        }
        if !self.history.is_empty() {
            self.history.truncate(self.history_index + 1);
        }
        self.history.push(self.lines.clone());
        if self.history.len() > HISTORY_MAX {
            self.history.remove(0);
        }
        self.history_index = self.history.len() - 1;
    }

    fn reset_history(&mut self) {
        self.history.clear();
        self.history_index = 0;
        self.commit_history();
    }

    fn apply(&mut self, c: Composition) {
        self.stop();
        self.mode = c.mode;
        self.system = c.system;
        self.language = c.language;
        self.taal = c.taal;
        self.title = c.title;
        self.lines = c.lines;
        self.active = (0, 0);
        self.reset_history();
    }

    fn load_template(&mut self, id: &str) {
        let Some(t) = templates(self.mode).iter().find(|t| t.id == id) else { return };
        self.taal = "16".into();
        self.title = t.title.into();
        let lang = self.language;
        let mode = self.mode;
        self.lines = t
            .lines
            .iter()
            .map(|l| {
                l.iter()
                    .map(|c| {
                        let (content, modifier) = match c.split_once('|') {
                            Some((a, m)) => (a, Modifier::from_id(m)),
                            None => (*c, None),
                        };
                        let content = if lang == Lang::Hi { translate_content(content, Lang::Hi, mode) } else { content.to_string() };
                        Cell { content, modifier }
                    })
                    .collect()
            })
            .collect();
        self.active = (0, 0);
        self.commit_history();
    }

    fn active_cell(&mut self) -> Option<&mut Cell> {
        let (l, m) = self.active;
        self.lines.get_mut(l).and_then(|line| line.get_mut(m))
    }

    // ── Playback ─────────────────────────────────────────────────────

    fn stop(&mut self) {
        self.playing = false;
        self.marks.clear();
        self.playing_cell = None;
    }

    fn schedule(&mut self, ctx: &mut Ctx) {
        let now = ctx.now();
        let sr = ctx.sr();
        let cols = self.config().matras;
        while self.next_time < now + SCHEDULE_AHEAD {
            let (l, m) = self.cur;
            let t = self.next_time;
            let dur = 60.0 / self.bpm.max(1) as f64;
            if let Some(cell) = self.lines.get(l).and_then(|line| line.get(m)) {
                if cell.content != "-" && cell.content != "ऽ" {
                    self.marks.push((t, l, m));
                    let tokens: Vec<&str> = cell.content.split(' ').filter(|t| !t.trim().is_empty()).collect();
                    let tok_dur = dur / tokens.len().max(1) as f64;
                    for (i, tok) in tokens.iter().enumerate() {
                        if *tok == "-" || *tok == "ऽ" {
                            continue;
                        }
                        let at = t + i as f64 * tok_dur;
                        if self.mode == Mode::Vocal {
                            if let Some(f) = swar_frequency(tok, cell.modifier, self.sa, self.mode) {
                                ctx.send(AudioCmd::Shot(Box::new(play_swar(Bus::Notation, f, at, tok_dur, None, sr))));
                            }
                        } else {
                            let en = translate_token(tok, Lang::En, self.mode);
                            for v in play_bol(Bus::Notation, &en, at, tok_dur, self.sa, 1.0, sr) {
                                ctx.send(AudioCmd::Shot(Box::new(v)));
                            }
                        }
                    }
                }
            }
            self.next_time += dur;
            self.cur.1 += 1;
            if self.cur.1 >= cols {
                self.cur.1 = 0;
                self.cur.0 += 1;
                if self.cur.0 >= self.lines.len() {
                    self.cur.0 = 0;
                }
            }
        }
    }

    pub fn tick(&mut self, ctx: &mut Ctx) -> Task<Message> {
        if self.saved_flash.is_some_and(|t| t.elapsed().as_millis() > 1200) {
            self.saved_flash = None;
        }
        if !self.playing {
            return Task::none();
        }
        self.schedule(ctx);
        let now = ctx.now();
        self.marks.retain(|&(t, l, m)| {
            if t <= now {
                self.playing_cell = Some((l, m));
                false
            } else {
                true
            }
        });
        Task::none()
    }

    pub fn leave(&mut self, _ctx: &mut Ctx) {
        self.stop();
    }

    pub fn save(&mut self, _ctx: &mut Ctx) {}

    fn save_to_library(&mut self, ctx: &mut Ctx, name: &str) {
        let mut list = load_library(ctx);
        list.retain(|e| e.name != name);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        list.insert(0, LibraryEntry { name: name.to_string(), doc: serialize(&self.composition()), saved: now });
        store_library(ctx, &list);
        self.library_status = format!("Saved “{name}”.");
    }

    pub fn update(&mut self, msg: Msg, ctx: &mut Ctx) -> Task<Message> {
        // typing in a cell is one undo step, committed when something else happens
        if self.typed && !matches!(msg, Msg::CellInput(_) | Msg::PaletteSearch(_) | Msg::Title(_) | Msg::SaveName(_) | Msg::ShareInput(_)) {
            self.commit_history();
        }
        match msg {
            Msg::Mode(m) => {
                if m != self.mode {
                    self.mode = m;
                    let first = templates(m)[0].id;
                    self.load_template(first);
                }
            }
            Msg::System(s) => self.system = s,
            Msg::Lang(l) => {
                if l != self.language {
                    let mode = self.mode;
                    for line in &mut self.lines {
                        for c in line {
                            c.content = translate_content(&c.content, l, mode);
                        }
                    }
                    self.language = l;
                }
            }
            Msg::Taal(id) => {
                let cfg = taal_config(&id);
                self.taal = cfg.id.into();
                self.lines = vec![blank_line(cfg.matras)];
                self.active = (0, 0);
                self.commit_history();
            }
            Msg::Template(id) => self.load_template(&id),
            Msg::Title(t) => self.title = t,
            Msg::Select(l, m) => {
                self.active = (l, m);
                return iced::widget::operation::focus(CELL_INPUT);
            }
            Msg::CellInput(t) => {
                if let Some(c) = self.active_cell() {
                    c.content = t;
                }
                self.typed = true;
            }
            Msg::CellNext => {
                let cols = self.config().matras;
                let (mut l, mut m) = self.active;
                m += 1;
                if m >= cols {
                    m = 0;
                    l += 1;
                    if l >= self.lines.len() {
                        l = 0;
                    }
                }
                self.active = (l, m);
                return iced::widget::operation::focus(CELL_INPUT);
            }
            Msg::Insert(text) => {
                if let Some(c) = self.active_cell() {
                    if c.content == "-" || c.content.trim().is_empty() {
                        c.content = text;
                    } else {
                        c.content.push(' ');
                        c.content.push_str(&text);
                    }
                    self.commit_history();
                }
            }
            Msg::Format(m) => {
                if let Some(c) = self.active_cell() {
                    c.modifier = m;
                    self.commit_history();
                }
            }
            Msg::PaletteSearch(s) => self.palette_search = s,
            Msg::AddLine => {
                let cols = self.config().matras;
                self.lines.push(blank_line(cols));
                self.commit_history();
            }
            Msg::Undo => {
                if self.history_index > 0 {
                    self.history_index -= 1;
                    self.lines = self.history[self.history_index].clone();
                    self.clamp_active();
                }
            }
            Msg::Redo => {
                if self.history_index + 1 < self.history.len() {
                    self.history_index += 1;
                    self.lines = self.history[self.history_index].clone();
                    self.clamp_active();
                }
            }
            Msg::TogglePlay => {
                if self.playing {
                    self.stop();
                } else if ctx.ensure_audio() {
                    self.playing = true;
                    self.cur = (0, 0);
                    self.next_time = ctx.now() + 0.1;
                    self.marks.clear();
                    self.schedule(ctx);
                }
            }
            Msg::SaveName(s) => self.save_name = s.chars().take(80).collect(),
            Msg::Save => {
                let name: String = self.save_name.trim().chars().take(80).collect();
                if !name.is_empty() {
                    self.save_to_library(ctx, &name);
                }
            }
            Msg::SaveQuick => {
                let t = if self.title.trim().is_empty() { "Untitled Composition".to_string() } else { self.title.trim().chars().take(80).collect() };
                self.save_to_library(ctx, &t);
                self.saved_flash = Some(Instant::now());
                ctx.toast(&format!("Saved “{t}” in your library."), ToastKind::Success);
            }
            Msg::Open(i) => {
                let list = load_library(ctx);
                if let Some(e) = list.get(i) {
                    match deserialize(&e.doc) {
                        Ok(c) => {
                            self.apply(c);
                            return Task::done(Message::CloseModal);
                        }
                        Err(err) => self.library_status = format!("Couldn't open it: {err}"),
                    }
                }
            }
            Msg::Delete(name) => {
                if self.confirm_delete.as_deref() != Some(name.as_str()) {
                    self.confirm_delete = Some(name);
                } else {
                    let list: Vec<_> = load_library(ctx).into_iter().filter(|e| e.name != name).collect();
                    store_library(ctx, &list);
                    self.confirm_delete = None;
                }
            }
            Msg::ConfirmDelete(n) => self.confirm_delete = n,
            Msg::ExportJson => {
                let doc = serialize(&self.composition());
                let title = doc.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or("composition");
                let safe: String = title.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '-' } else { c }).collect();
                let path = crate::lehra::export::unique_path(&crate::lehra::export::downloads_dir(), &format!("{safe}.json"));
                match serde_json::to_string_pretty(&doc).map_err(|e| e.to_string()).and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string())) {
                    Ok(()) => {
                        self.library_status = format!("Saved {} in {}.", path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(), path.parent().map(|p| p.display().to_string()).unwrap_or_default());
                    }
                    Err(e) => self.library_status = format!("Couldn't save the file: {e}"),
                }
            }
            Msg::ImportJson => {
                return Task::perform(
                    async {
                        let Some(f) = rfd::AsyncFileDialog::new().add_filter("Swaralaya composition", &["json"]).set_title("Import a composition").pick_file().await else {
                            return Err(String::new());
                        };
                        let name = f.file_name();
                        let bytes = f.read().await;
                        String::from_utf8(bytes).map(|s| (name.clone(), s)).map_err(|_| format!("Couldn't import {name}: it isn't text"))
                    },
                    |r| Message::Notation(Msg::Imported(r)),
                );
            }
            Msg::Imported(r) => match r {
                Ok((name, text)) => match serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()).and_then(|v| deserialize(&v)) {
                    Ok(c) => {
                        self.apply(c);
                        self.library_status = format!("Opened “{name}”.");
                    }
                    Err(e) => self.library_status = format!("Couldn't import {name}: {e}"),
                },
                Err(e) if e.is_empty() => {}
                Err(e) => self.library_status = e,
            },
            Msg::Share => {
                self.share_code = crate::share::encode(&serialize(&self.composition()));
                self.library_status = match arboard::Clipboard::new().and_then(|mut c| c.set_text(self.share_code.clone())) {
                    Ok(()) => "Code copied — whoever opens it in Swaralaya sees this composition.".into(),
                    Err(_) => "Copy the code above to share this composition.".into(),
                };
            }
            Msg::ShareInput(s) => self.share_input = s,
            Msg::OpenShared => {
                let r = crate::share::payload_from(&self.share_input, "n")
                    .ok_or_else(|| "it isn’t a composition code".to_string())
                    .and_then(|p| crate::share::decode(&p))
                    .and_then(|v| deserialize(&v));
                match r {
                    Ok(c) => {
                        self.apply(c);
                        self.share_input.clear();
                        self.library_status = "Opened the shared composition.".into();
                        return Task::done(Message::CloseModal);
                    }
                    Err(e) => self.library_status = format!("This code can't be opened: {e}"),
                }
            }
            Msg::ExportPdf => {
                if self.exporting_pdf {
                    return Task::none();
                }
                self.exporting_pdf = true;
                let c = self.composition();
                return Task::perform(blocking(move || crate::notation_pdf::export(&c)), |r| Message::Notation(Msg::PdfDone(r)));
            }
            Msg::PdfDone(r) => {
                self.exporting_pdf = false;
                match r {
                    Ok(p) => ctx.toast(&format!("Saved {}", p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()), ToastKind::Success),
                    Err(e) => ctx.toast(&format!("Couldn't export the PDF: {e}"), ToastKind::Error),
                }
            }
        }
        Task::none()
    }

    fn clamp_active(&mut self) {
        let cols = self.config().matras;
        let l = self.active.0.min(self.lines.len().saturating_sub(1));
        self.active = (l, self.active.1.min(cols - 1));
    }

    pub fn shortcut(&mut self, ctx: &mut Ctx, key: &str, _shift: bool, repeat: bool) -> Task<Message> {
        if repeat {
            return Task::none();
        }
        match key {
            "space" => self.update(Msg::TogglePlay, ctx),
            _ => Task::none(),
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translation() {
        assert_eq!(translate_content("Dha Ti Ta", Lang::Hi, Mode::Tabla), "धा ती ता");
        assert_eq!(translate_content("Dha", Lang::Hi, Mode::Vocal), "ध");
        assert_eq!(translate_content("धा ती", Lang::En, Mode::Tabla), "Dha Ti");
        assert_eq!(translate_content("Ṡ", Lang::Hi, Mode::Vocal), "सा");
        assert_eq!(translate_content("Jaa", Lang::Hi, Mode::Vocal), "Jaa");
    }

    #[test]
    fn frequencies() {
        let sa = 100.0;
        assert_eq!(swar_frequency("Pa", None, sa, Mode::Vocal), Some(150.0));
        assert_eq!(swar_frequency("Ṡ", None, sa, Mode::Vocal), Some(200.0));
        assert_eq!(swar_frequency("Ṇ", None, sa, Mode::Vocal), Some(15.0 / 8.0 * 50.0));
        assert_eq!(swar_frequency("R", Some(Modifier::Underline), sa, Mode::Vocal), Some(100.0 * 16.0 / 15.0));
        assert_eq!(swar_frequency("M", Some(Modifier::Vertical), sa, Mode::Vocal), Some(100.0 * 45.0 / 32.0));
        assert_eq!(swar_frequency("ध", None, sa, Mode::Vocal), Some(sa * (5.0 / 3.0)));
        assert_eq!(swar_frequency("Jaa", None, sa, Mode::Vocal), None);
    }

    #[test]
    fn per_line() {
        assert_eq!(matras_per_line(&[4, 4, 4, 4], 16), 16);
        assert_eq!(matras_per_line(&[4, 4, 4, 4], 12), 8);
        assert_eq!(matras_per_line(&[5, 2, 3, 4], 8), 7);
        assert_eq!(matras_per_line(&[4, 4, 4, 4], 2), 4);
    }

    #[test]
    fn round_trip() {
        let mut n = Notation::new(&Ctx::new(crate::store::Store::memory()));
        n.mode = Mode::Vocal;
        n.load_template("yaman");
        let doc = serialize(&n.composition());
        let back = deserialize(&doc).unwrap();
        assert_eq!(back.lines, n.lines);
        assert_eq!(back.lines[0][0].modifier, Some(Modifier::DotBelow));
        assert!(deserialize(&json!({"app": "x"})).is_err());
        let short = deserialize(&json!({"app": "swaralaya-notation", "v": 1, "taal": 8, "lines": [["Dha"]]})).unwrap();
        assert_eq!(short.lines[0].len(), 8);
        assert_eq!(short.lines[0][1].content, "-");
    }

    #[test]
    fn history() {
        let mut ctx = Ctx::new(crate::store::Store::memory());
        let mut n = Notation::new(&ctx);
        let _ = n.update(Msg::Insert("Dha".into()), &mut ctx);
        let _ = n.update(Msg::Insert("Ti".into()), &mut ctx);
        assert_eq!(n.lines[0][0].content, "Dha Ti");
        let _ = n.update(Msg::Undo, &mut ctx);
        assert_eq!(n.lines[0][0].content, "Dha");
        let _ = n.update(Msg::Undo, &mut ctx);
        assert_eq!(n.lines[0][0].content, "-");
        let _ = n.update(Msg::Redo, &mut ctx);
        assert_eq!(n.lines[0][0].content, "Dha");
    }
}
