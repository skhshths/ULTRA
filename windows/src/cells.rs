//! ULTRA Cell: spreadsheets at ultra://cell/<id>, listed at ultra://cell.
//!
//! Sheets belong to an ULTRA ID: each ID keeps its own in the data folder, under
//! `cells/<ID code>/<sheet id>.json`, so another ID on the same computer never sees them, and
//! deleting the ID everywhere deletes them too. A sheet is its title, its cells (address -> what
//! was typed, formulas included), each cell's formatting, column widths and how many rows it
//! shows; the page computes the rest.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Limits that keep a sheet file sane (the page enforces the same ones).
pub const COLS: u32 = 26;
pub const MAX_ROWS: u32 = 5000;
const MAX_CELLS: usize = 50_000;
const MAX_VALUE: usize = 10_000;
const MAX_TITLE: usize = 120;

/// One cell's formatting. Every part is optional; colors are #rrggbb.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Fmt {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub b: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub i: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub u: bool,
    /// Text color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// Alignment: "l", "c" or "r".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    /// Number format: "n2" (1,234.50), "int" (1,235), "pct" (12.5%), "usd" ($1,234.50).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nf: Option<String>,
    /// Which sides have a border: any of "t", "r", "b", "l".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bd: Option<String>,
    /// Merged: this cell covers [columns, rows] from here (it's the top-left one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m: Option<[u32; 2]>,
}

fn hex_color(v: &Value) -> Option<String> {
    v.as_str().filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())).map(|c| c.to_ascii_lowercase())
}

impl Fmt {
    /// Only the known parts, with sane values.
    fn from_json(v: &Value) -> Fmt {
        let pick = |k: &str, ok: &[&str]| v[k].as_str().filter(|x| ok.contains(x)).map(String::from);
        let bd: String = "trbl".chars().filter(|c| v["bd"].as_str().is_some_and(|s| s.contains(*c))).collect();
        Fmt {
            b: v["b"].as_bool().unwrap_or(false),
            i: v["i"].as_bool().unwrap_or(false),
            u: v["u"].as_bool().unwrap_or(false),
            color: hex_color(&v["color"]),
            fill: hex_color(&v["fill"]),
            align: pick("align", &["l", "c", "r"]),
            nf: pick("nf", &["n2", "int", "pct", "usd"]),
            bd: (!bd.is_empty()).then_some(bd),
            m: v["m"].as_array().and_then(|a| {
                let n = |i: usize| a.get(i).and_then(|x| x.as_u64()).filter(|&x| x >= 1);
                let (c, r) = (n(0)?.min(26) as u32, n(1)?.min(5000) as u32);
                (c > 1 || r > 1).then_some([c, r])
            }),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Sheet {
    pub id: String,
    pub title: String,
    pub cells: BTreeMap<String, String>,
    #[serde(default)]
    pub fmt: BTreeMap<String, Fmt>,
    /// Column widths in pixels, by letter (only the ones changed from the default).
    #[serde(default)]
    pub widths: BTreeMap<String, u32>,
    pub rows: u32,
    pub created: u64,
    pub updated: u64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// The folder for one ULTRA ID's sheets (its code, made safe as a folder name).
pub fn folder(data: &Path, id_code: &str) -> PathBuf {
    let safe: String = id_code.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    data.join("cells").join(if safe.is_empty() { "unknown".into() } else { safe })
}

/// A sheet id: 10 lowercase letters and digits.
pub fn valid_id(id: &str) -> bool {
    id.len() == 10 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn new_id() -> String {
    use rand_core::RngCore;
    const ABC: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 10];
    rand_core::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| ABC[(*b as usize) % ABC.len()] as char).collect()
}

/// An address the grid has: A1 … Z5000.
fn valid_addr(a: &str) -> bool {
    let mut ch = a.chars();
    let Some(c) = ch.next() else { return false };
    let rest = ch.as_str();
    c.is_ascii_uppercase() && (c as u32 - 'A' as u32) < COLS && !rest.is_empty() && !rest.starts_with('0') && rest.parse::<u32>().is_ok_and(|r| (1..=MAX_ROWS).contains(&r))
}

pub fn load(dir: &Path, id: &str) -> Option<Sheet> {
    if !valid_id(id) {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{id}.json"))).ok()?).ok()
}

fn write(dir: &Path, s: &Sheet) -> bool {
    let _ = std::fs::create_dir_all(dir);
    serde_json::to_string(s).is_ok_and(|j| crate::library::write_atomic(&dir.join(format!("{}.json", s.id)), j).is_ok())
}

/// A new, empty sheet; returns its id.
pub fn create(dir: &Path) -> Option<String> {
    let id = new_id();
    let t = now_ms();
    write(dir, &Sheet { id: id.clone(), rows: 100, created: t, updated: t, ..Default::default() }).then_some(id)
}

/// Save what the page sent (checked: only real addresses, sizes within limits).
pub fn save(dir: &Path, id: &str, v: &Value) -> Result<u64, String> {
    let mut s = load(dir, id).ok_or("this sheet doesn't exist any more")?;
    s.title = v["title"].as_str().unwrap_or("").trim().chars().take(MAX_TITLE).collect();
    s.rows = v["rows"].as_u64().unwrap_or(100).clamp(1, MAX_ROWS as u64) as u32;
    let cells = v["cells"].as_object().ok_or("nothing to save")?;
    if cells.len() > MAX_CELLS {
        return Err(format!("too many filled cells (the limit is {MAX_CELLS})"));
    }
    s.cells = cells
        .iter()
        .filter(|(k, _)| valid_addr(k))
        .filter_map(|(k, v)| v.as_str().filter(|t| !t.is_empty()).map(|t| (k.clone(), t.chars().take(MAX_VALUE).collect())))
        .collect();
    s.fmt = v["fmt"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, _)| valid_addr(k))
                .take(MAX_CELLS)
                .map(|(k, f)| (k.clone(), Fmt::from_json(f)))
                .filter(|(_, f)| *f != Fmt::default())
                .collect()
        })
        .unwrap_or_default();
    s.widths = v["widths"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, _)| k.len() == 1 && k.bytes().all(|b| b.is_ascii_uppercase() && ((b - b'A') as u32) < COLS))
                .filter_map(|(k, w)| w.as_u64().map(|w| (k.clone(), w.clamp(40, 600) as u32)))
                .collect()
        })
        .unwrap_or_default();
    s.updated = now_ms();
    if write(dir, &s) { Ok(s.updated) } else { Err("couldn't save the sheet".into()) }
}

pub fn delete(dir: &Path, id: &str) {
    if valid_id(id) {
        let _ = std::fs::remove_file(dir.join(format!("{id}.json")));
    }
}

/// Every sheet, most recently changed first: id, title, when, how many cells are filled.
pub fn list(dir: &Path) -> Vec<Value> {
    let mut all: Vec<Sheet> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.strip_suffix(".json").and_then(|id| load(dir, id))
        })
        .collect();
    all.sort_by(|a, b| b.updated.cmp(&a.updated));
    all.iter().map(|s| json!({ "id": s.id, "title": s.title, "updated": s.updated, "filled": s.cells.len() })).collect()
}

/// The sheet as the page needs it.
pub fn to_json(s: &Sheet) -> Value {
    json!({ "id": s.id, "title": s.title, "cells": s.cells, "fmt": s.fmt, "widths": s.widths, "rows": s.rows, "updated": s.updated })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheets_round_trip() {
        let dir = std::env::temp_dir().join(format!("ultra-cells-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let id = create(&dir).unwrap();
        assert!(valid_id(&id));
        let t = save(&dir, &id, &json!({ "title": "Budget", "rows": 120, "cells": { "A1": "rent", "B1": "1200", "B2": "=SUM(B1:B1)", "ZZ9": "nope", "A0": "nope", "C3": "" },
            "fmt": { "A1": { "b": true, "fill": "#1F6FEB", "bd": "tlx", "align": "c", "evil": "<script>" }, "B1": { "color": "red", "nf": "usd" }, "C1": {} },
            "widths": { "A": 1000, "B": 140, "AA": 50 } })).unwrap();
        let s = load(&dir, &id).unwrap();
        assert_eq!((s.title.as_str(), s.rows, s.updated), ("Budget", 120, t));
        assert_eq!(s.cells.len(), 3, "bad addresses and empty cells are dropped");
        let a1 = &s.fmt["A1"];
        assert!(a1.b && a1.fill.as_deref() == Some("#1f6feb") && a1.bd.as_deref() == Some("tl") && a1.align.as_deref() == Some("c"));
        assert!(s.fmt["B1"].color.is_none() && s.fmt["B1"].nf.as_deref() == Some("usd") && !s.fmt.contains_key("C1"));
        assert_eq!((s.widths["A"], s.widths["B"], s.widths.len()), (600, 140, 2));
        assert_eq!(list(&dir)[0]["filled"], 3);
        assert!(load(&dir, "../../evil").is_none() && !valid_id("../x") && !valid_addr("AA1") && valid_addr("Z5000") && !valid_addr("A5001"));
        // Merged cells: kept when sane, clamped when too big, dropped when 1×1 or nonsense.
        save(&dir, &id, &json!({ "title": "m", "rows": 100, "cells": {}, "fmt": { "A1": { "m": [3, 2] }, "B5": { "m": [99, 1] }, "C9": { "m": [1, 1] }, "D9": { "m": "x" } } })).unwrap();
        let s = load(&dir, &id).unwrap();
        assert_eq!(s.fmt["A1"].m, Some([3, 2]));
        assert_eq!(s.fmt["B5"].m, Some([26, 1]));
        assert!(!s.fmt.contains_key("C9") && !s.fmt.contains_key("D9"));
        delete(&dir, &id);
        assert!(list(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
