//! Vibe mode: background music from free, legal sources.
//!
//! - **Openverse** (api.openverse.org): openly licensed audio from Jamendo, ccMixter, Wikimedia
//!   and others.
//! - **Internet Archive** (archive.org): its Creative Commons uploads, netlabel releases, live
//!   recordings from bands that allow taping (etree) and digitised 78rpm records.
//!
//! Searches run off the UI thread through the system curl (the chrome page can't connect
//! anywhere). The chrome plays the files itself, so music keeps going whatever the tabs do.
//! The person's own list is kept in `vibe.json`.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One song.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Track {
    /// "ov:<openverse id>" or "ia:<item>/<file>".
    pub id: String,
    pub title: String,
    pub artist: String,
    /// The audio file (always https).
    pub url: String,
    /// Where the song lives (credit and licence).
    pub page: String,
    /// Where it came from: "jamendo", "ccmixter", "internet archive", …
    pub src: String,
    pub license: String,
    /// Length in seconds, 0 if unknown.
    pub dur: u32,
}

/// Built-in soundtracks: a name and what's searched for.
pub const STATIONS: &[(&str, &str)] = &[
    ("lofi", "lofi"),
    ("chill", "chill"),
    ("ambient", "ambient"),
    ("focus", "instrumental"),
    ("piano", "piano"),
    ("jazz", "jazz"),
    ("classical", "classical"),
    ("acoustic", "acoustic guitar"),
    ("synthwave", "synthwave"),
    ("electronic", "electronic"),
    ("hip hop", "hip hop beat"),
    ("rock", "rock"),
    ("cinematic", "cinematic"),
    ("78rpm", "78rpm"),
];

/// The most songs kept in the list.
pub const MAX_LIST: usize = 5000;
const TRACKS_PER_ITEM: usize = 8;

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn get_json(url: &str) -> Result<Value, String> {
    let out = crate::updater::curl()
        .args(["-sS", "-L", "-f", "--max-time", "15", "-H", "User-Agent: ULTRA (vibe mode)", url])
        .output()
        .map_err(|_| "couldn't run curl".to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().chars().take(160).collect());
    }
    serde_json::from_slice(&out.stdout).map_err(|_| "a music site sent something unreadable".to_string())
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Array(a) => a.first().map(text).unwrap_or_default(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// "123.4" or "2:03" or "1:02:03" → seconds.
fn seconds(s: &str) -> u32 {
    let s = s.trim();
    if s.contains(':') {
        s.split(':').fold(0u32, |a, p| a.saturating_mul(60).saturating_add(p.trim().parse::<f64>().unwrap_or(0.0) as u32))
    } else {
        s.parse::<f64>().map(|f| f as u32).unwrap_or(0)
    }
}

fn https(u: &str) -> bool {
    u.starts_with("https://") && u.len() < 2000 && !u.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'' || c == '\\')
}

impl Track {
    /// Safe to keep and play: an https file, sane lengths.
    pub fn clean(mut self) -> Option<Track> {
        if !https(&self.url) || self.id.is_empty() {
            return None;
        }
        if !https(&self.page) {
            self.page.clear();
        }
        self.id = clip(&self.id, 300);
        self.title = clip(if self.title.is_empty() { "untitled" } else { &self.title }, 200);
        self.artist = clip(&self.artist, 120);
        self.src = clip(&self.src, 40);
        self.license = clip(&self.license, 60);
        Some(self)
    }
}

/// Openverse, one page of 20.
fn openverse(q: &str, page: u32) -> Result<Vec<Track>, String> {
    let v = get_json(&format!("https://api.openverse.org/v1/audio/?q={}&page_size=20&page={}", enc(q), page.clamp(1, 12)))?;
    Ok(openverse_parse(&v))
}

fn openverse_parse(v: &Value) -> Vec<Track> {
    let Some(rs) = v["results"].as_array() else { return Vec::new() };
    rs.iter()
        .filter(|r| !matches!(r["category"].as_str(), Some("sound_effect" | "podcast" | "audiobook" | "news")))
        .filter(|r| r["mature"] != true)
        // Very short clips are samples and jingles, not songs.
        .filter(|r| r["duration"].as_u64().is_none_or(|d| d >= 45_000))
        .filter_map(|r| {
            let lic = text(&r["license"]);
            Track {
                id: format!("ov:{}", text(&r["id"])),
                title: text(&r["title"]),
                artist: text(&r["creator"]),
                url: text(&r["url"]),
                page: text(&r["foreign_landing_url"]),
                src: text(&r["source"]).replace('_', " "),
                license: if lic.is_empty() { String::new() } else { format!("cc {} {}", lic, text(&r["license_version"])).trim().to_string() },
                dur: (r["duration"].as_u64().unwrap_or(0) / 1000) as u32,
            }
            .clean()
        })
        .collect()
}

/// The Internet Archive collections and licences searched (all free to stream).
const IA_FILTER: &str = "mediatype:audio AND (licenseurl:*creativecommons* OR licenseurl:*publicdomain* OR collection:(etree OR georgeblood OR 78rpm OR netlabels))";

/// Internet Archive: a page of items, each opened up into its songs.
fn archive(q: &str, page: u32) -> Result<Vec<Track>, String> {
    let query = format!("({}) AND {}", q.replace(['(', ')', '"', ':'], " "), IA_FILTER);
    let v = get_json(&format!(
        "https://archive.org/advancedsearch.php?q={}&fl%5B%5D=identifier&rows=6&page={}&output=json",
        enc(&query),
        page.clamp(1, 500)
    ))?;
    let ids: Vec<String> = v["response"]["docs"].as_array().map(|d| d.iter().map(|x| text(&x["identifier"])).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    // Each item's file list in parallel.
    let handles: Vec<_> = ids.into_iter().map(|id| std::thread::spawn(move || archive_item(&id).unwrap_or_default())).collect();
    Ok(handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect())
}

fn archive_item(id: &str) -> Result<Vec<Track>, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Ok(Vec::new());
    }
    let v = get_json(&format!("https://archive.org/metadata/{id}"))?;
    Ok(archive_parse(id, &v))
}

fn archive_parse(id: &str, v: &Value) -> Vec<Track> {
    let md = &v["metadata"];
    let artist = text(&md["creator"]);
    let album = text(&md["title"]);
    let lic = text(&md["licenseurl"]);
    let license = if lic.contains("publicdomain") {
        "public domain".to_string()
    } else if let Some(i) = lic.find("/licenses/") {
        format!("cc {}", lic[i + 10..].trim_end_matches('/').replace('/', " "))
    } else if text(&md["collection"]).contains("etree") {
        "live, taping allowed".into()
    } else {
        String::new()
    };
    let Some(files) = v["files"].as_array() else { return Vec::new() };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut mp3s: Vec<&Value> = files.iter().filter(|f| text(&f["format"]).contains("MP3")).collect();
    // In track order where the item says so.
    mp3s.sort_by_key(|f| text(&f["track"]).split('/').next().unwrap_or("").trim().parse::<u32>().unwrap_or(u32::MAX));
    for f in mp3s {
        let name = text(&f["name"]);
        let secs = seconds(&text(&f["length"]));
        if name.is_empty() || (secs > 0 && secs < 45) {
            continue;
        }
        let stem = name.rsplit('/').next().unwrap_or(&name).trim_end_matches(".mp3").trim_end_matches(".MP3").to_string();
        let title = text(&f["title"]);
        let title = if title.is_empty() { stem.replace('_', " ") } else { title };
        // The same song in two bitrates: keep one.
        if !seen.insert(title.to_lowercase()) {
            continue;
        }
        let path: String = name.split('/').map(|p| percent(p)).collect::<Vec<_>>().join("/");
        let a = text(&f["creator"]);
        let t = Track {
            id: format!("ia:{id}/{name}"),
            title,
            artist: if a.is_empty() { artist.clone() } else { a },
            url: format!("https://archive.org/download/{id}/{path}"),
            page: format!("https://archive.org/details/{id}"),
            src: if album.is_empty() { "internet archive".into() } else { format!("internet archive · {}", clip(&album, 40)) },
            license: license.clone(),
            dur: secs,
        };
        if let Some(t) = t.clean() {
            out.push(t);
        }
        if out.len() >= TRACKS_PER_ITEM {
            break;
        }
    }
    out
}

/// Percent-encode one path segment.
fn percent(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// The sources, each searched on its own thread so the quicker one isn't held up.
pub const PARTS: [&str; 2] = ["ov", "ia"];

/// One page from one source ("ov" Openverse, "ia" Internet Archive).
pub fn search_part(part: &str, q: &str, page: u32) -> Result<Vec<Track>, String> {
    let q = clip(q.trim(), 120);
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let r = if part == "ov" { openverse(&q, page) } else { archive(&q, page) };
    r.map_err(|e| format!("couldn't reach the music sites ({e})"))
}

/// What a soundtrack searches for.
pub fn station_query(name: &str) -> Option<&'static str> {
    STATIONS.iter().find(|(n, _)| *n == name).map(|(_, q)| *q)
}

pub fn load(data: &Path) -> Vec<Track> {
    std::fs::read(data.join("vibe.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Track>>(&b).ok())
        .map(|v| v.into_iter().filter_map(Track::clean).take(MAX_LIST).collect())
        .unwrap_or_default()
}

pub fn save(data: &Path, list: &[Track]) {
    if let Ok(j) = serde_json::to_string(list) {
        let _ = crate::library::write_atomic(&data.join("vibe.json"), j);
    }
}

/// The list the chrome sent back: only well-formed https songs, no repeats.
pub fn parse_list(v: &Value) -> Vec<Track> {
    let mut out: Vec<Track> = Vec::new();
    for t in v.as_array().into_iter().flatten() {
        if let Some(t) = serde_json::from_value::<Track>(t.clone()).ok().and_then(Track::clean) {
            if !out.iter().any(|o| o.id == t.id) {
                out.push(t);
            }
        }
        if out.len() >= MAX_LIST {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_sources() {
        let ov = json!({ "results": [
            { "id": "a1", "title": "Song", "creator": "Me", "url": "https://x.example/a.mp3", "foreign_landing_url": "https://x.example/a", "source": "jamendo", "license": "by", "license_version": "3.0", "category": "music", "duration": 128000 },
            { "id": "a2", "title": "Boom", "url": "https://x.example/b.mp3", "category": "sound_effect", "duration": 90000 },
            { "id": "a3", "title": "Blip", "url": "https://x.example/c.mp3", "duration": 3000 },
            { "id": "a4", "title": "Bad", "url": "javascript:alert(1)", "duration": 90000 }
        ]});
        let t = openverse_parse(&ov);
        assert_eq!(t.len(), 1);
        assert_eq!((t[0].id.as_str(), t[0].dur, t[0].license.as_str()), ("ov:a1", 128, "cc by 3.0"));

        let ia = json!({ "metadata": { "creator": "Band", "title": "Live 1977", "collection": ["etree"] }, "files": [
            { "name": "t02.mp3", "format": "VBR MP3", "title": "Second", "track": "2", "length": "3:10" },
            { "name": "t01 a b.mp3", "format": "VBR MP3", "title": "First", "track": "1", "length": "201.5" },
            { "name": "t01.flac", "format": "Flac", "title": "First" },
            { "name": "t01_64kb.mp3", "format": "64Kbps MP3", "title": "First", "track": "1" },
            { "name": "intro.mp3", "format": "VBR MP3", "title": "Intro", "length": "12" }
        ]});
        let t = archive_parse("gd77", &ia);
        assert_eq!(t.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["First", "Second"]);
        assert_eq!(t[0].url, "https://archive.org/download/gd77/t01%20a%20b.mp3");
        assert_eq!((t[0].dur, t[1].dur, t[0].license.as_str()), (201, 190, "live, taping allowed"));
    }

    #[test]
    fn list_is_checked() {
        let good = json!({ "id": "x", "title": "", "artist": "", "url": "https://a.example/x.mp3", "page": "http://no", "src": "", "license": "", "dur": 0 });
        let l = parse_list(&json!([good, good, { "id": "y", "url": "http://a.example/y.mp3", "title": "", "artist": "", "page": "", "src": "", "license": "", "dur": 0 }, 5]));
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].title.as_str(), l[0].page.as_str()), ("untitled", ""));
        assert_eq!(seconds("1:02:03"), 3723);
        assert!(station_query("lofi").is_some() && station_query("nope").is_none());
    }
}
