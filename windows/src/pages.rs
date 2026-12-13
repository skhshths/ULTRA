//! ULTRA's own pages, opened by typing ultra://<name> into the address bar (like Chrome's
//! chrome://settings). Some open one of ULTRA's panels; the rest are documents shown in the tab
//! itself (the webview gets the page as HTML; the tab keeps the ultra:// address).

/// Every page, for ultra://about and the address bar's suggestions: (name, what it shows).
pub const PAGES: &[(&str, &str)] = &[
    ("settings", "settings"),
    ("downloads", "downloads"),
    ("cell", "spreadsheets saved to your ULTRA ID"),
    ("history", "everywhere you've been, searchable"),
    ("memory", "what each tab is using; sleep the heavy ones"),
    ("about", "about ULTRA and its pages"),
    ("privacy", "privacy policy"),
    ("terms", "terms of use"),
    ("licenses", "license and third-party notices"),
];

const PRIVACY: &str = include_str!("../../PRIVACY.md");
const TERMS: &str = include_str!("../../TERMS.md");
const NOTICES: &str = include_str!("../../THIRD_PARTY_NOTICES.md");
const LICENSE: &str = include_str!("../../LICENSE");

/// What was typed, as an ULTRA page address: "ultra://Settings/", "ultra:settings" ->
/// "ultra://settings"; "ultra://" -> about; "ultra://home" -> the new-tab page. None: not ours.
pub fn normalize(input: &str) -> Option<String> {
    let lower = input.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix("ultra://").or_else(|| lower.strip_prefix("ultra:"))?;
    let path = rest.trim_start_matches('/').split(['?', '#']).next().unwrap_or("");
    let mut parts = path.split('/');
    let name = parts.next().unwrap_or("");
    // A sheet: ultra://cell/<id> (any short id is kept, so a wrong one says it doesn't exist).
    if name == "cell" {
        let id = parts.next().unwrap_or("");
        return Some(if !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            format!("ultra://cell/{id}")
        } else {
            "ultra://cell".into()
        });
    }
    Some(match name {
        "" => "ultra://about".into(),
        "home" | "newtab" => crate::HOME.into(),
        "license" | "notices" | "credits" => "ultra://licenses".into(),
        n => format!("ultra://{n}"),
    })
}

/// Is this one of ULTRA's document pages (shown in the tab)?
pub fn is_page(url: &str) -> bool {
    url.starts_with("ultra://") && panel(url).is_none()
}

/// The live pages: they talk to ULTRA with `page:` messages.
pub fn is_live(url: &str) -> bool {
    matches!(url, "ultra://history" | "ultra://memory" | "ultra://cell") || url.starts_with("ultra://cell/")
}

/// The panel an address opens instead of a page (the command that opens it).
pub fn panel(url: &str) -> Option<&'static str> {
    match url.strip_prefix("ultra://")? {
        "settings" => Some("settings"),
        "downloads" => Some("downloads"),
        _ => None,
    }
}

/// A secret for this run of ULTRA. It's written into the live pages (history, memory) and every
/// `page:` message must carry it: another document that ends up in the same tab never has it.
pub fn secret() -> &'static str {
    static SECRET: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SECRET.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        (0..2u8)
            .map(|i| {
                let mut h = std::collections::hash_map::RandomState::new().build_hasher();
                h.write_u8(i);
                h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
                format!("{:016x}", h.finish())
            })
            .collect()
    })
}

/// The page's HTML.
pub fn html(url: &str) -> String {
    let name = url.strip_prefix("ultra://").unwrap_or("");
    let mut script = "";
    let (title, body) = match name {
        "cell" => {
            script = CELL_LIST_JS;
            ("Cell", CELL_LIST_BODY.to_string())
        }
        n if n.starts_with("cell/") => {
            script = CELL_JS;
            ("Cell", CELL_BODY.to_string())
        }
        "history" => {
            script = HISTORY_JS;
            ("History", HISTORY_BODY.to_string())
        }
        "memory" => {
            script = MEMORY_JS;
            ("Memory", MEMORY_BODY.to_string())
        }
        "privacy" => ("Privacy Policy", markdown(PRIVACY)),
        "terms" => ("Terms of Use", markdown(TERMS)),
        "licenses" => (
            "Licenses",
            format!(
                "{}<h2 id=\"gpl\">GNU General Public License, version 3</h2><p>ULTRA's own license.</p><pre>{}</pre>",
                markdown(NOTICES),
                escape(LICENSE)
            ),
        ),
        "about" => ("About ULTRA", about()),
        other => (
            "Not found",
            format!("<h1>ultra://{} isn't a page</h1><p>These are:</p>{}", escape(other), list()),
        ),
    };
    let key = if script.is_empty() { String::new() } else { format!("const KEY = '{}';", secret()) };
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>{title}</title><style>
:root {{ color-scheme: dark; }}
body {{ margin: 0; background: #141414; color: #d6d6d6; font: 15px/1.6 system-ui, -apple-system, "Segoe UI", sans-serif; }}
main {{ max-width: 760px; margin: 0 auto; padding: 48px 28px 80px; }}
h1 {{ font-size: 26px; color: #f2f2f2; margin: 0 0 6px; }}
h2 {{ font-size: 19px; color: #ececec; margin: 34px 0 8px; }}
h3 {{ font-size: 16px; color: #e6e6e6; margin: 24px 0 6px; }}
a {{ color: #9fe3d0; }}
code {{ background: #222; padding: 1px 5px; border-radius: 4px; font-size: 13px; }}
pre {{ background: #1b1b1b; border: 1px solid #262626; border-radius: 6px; padding: 12px; overflow-x: auto; font-size: 12px; line-height: 1.45; white-space: pre-wrap; }}
pre code {{ background: none; padding: 0; }}
table {{ border-collapse: collapse; width: 100%; margin: 12px 0; font-size: 14px; }}
th, td {{ border: 1px solid #2c2c2c; padding: 6px 9px; text-align: left; vertical-align: top; }}
th {{ background: #1c1c1c; color: #eee; }}
.pages a {{ font-family: ui-monospace, Consolas, monospace; }}
.muted {{ color: #8a8a8a; }}
{APP_CSS}{CELL_CSS}</style></head><body><main>{body}</main><script>
// Links to other ULTRA pages: ULTRA opens them (a page can't navigate to ultra:// itself).
document.addEventListener('click', (e) => {{
  const a = e.target.closest('a[href^="ultra://"]');
  if (a) {{ e.preventDefault(); window.ipc.postMessage('ultra:' + a.getAttribute('href').slice(8)); }}
}});
{key}{script}</script></body></html>"#
    )
}

/// The live pages (history, memory): they ask with `page:{...}` messages and ULTRA answers by
/// calling their `ultraData(...)`.
const APP_CSS: &str = r#"
.bar { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; margin: 18px 0 8px; }
input[type=search] { flex: 1; min-width: 200px; background: #1b1b1b; border: 1px solid #2c2c2c; border-radius: 6px; color: #eee; padding: 8px 11px; font: inherit; outline: none; }
input[type=search]:focus { border-color: #9fe3d0; }
button { background: #1d1d1d; border: 1px solid #2f2f2f; border-radius: 6px; color: #ccc; padding: 6px 11px; font: inherit; font-size: 13px; cursor: pointer; }
button:hover { border-color: #9fe3d0; color: #fff; }
button:disabled { opacity: .35; cursor: default; border-color: #2f2f2f; }
.day { font-size: 13px; color: #9a9a9a; text-transform: uppercase; letter-spacing: .06em; margin: 26px 0 6px; }
.item { display: grid; grid-template-columns: 52px 1fr auto; gap: 10px; align-items: center; padding: 5px 6px; border-radius: 6px; }
.item:hover { background: #1b1b1b; }
.item .time { color: #777; font-size: 12px; font-variant-numeric: tabular-nums; }
.item .what { min-width: 0; }
.item .what a { color: #e2e2e2; text-decoration: none; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.item .what a:hover { color: #9fe3d0; }
.item .host { color: #777; font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.item .x { padding: 2px 8px; opacity: 0; }
.item:hover .x { opacity: 1; }
.cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; margin: 18px 0; }
.card { background: #1a1a1a; border: 1px solid #262626; border-radius: 8px; padding: 12px 14px; }
.card b { display: block; font-size: 24px; color: #f2f2f2; font-weight: 600; font-variant-numeric: tabular-nums; }
.card span { color: #8a8a8a; font-size: 13px; }
.tabs td { vertical-align: middle; }
.tabs td.num, .tabs th.num { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
.tabs .name { cursor: pointer; color: #e2e2e2; max-width: 360px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tabs .name:hover { color: #9fe3d0; }
.st { font-size: 12px; padding: 1px 7px; border-radius: 10px; background: #222; color: #aaa; white-space: nowrap; }
.st.visible { background: #17332c; color: #9fe3d0; }
.st.asleep { background: #1c1c1c; color: #666; }
.bar-mem { height: 4px; background: #9fe3d0; border-radius: 2px; opacity: .7; margin-top: 3px; margin-left: auto; }
"#;

const HISTORY_BODY: &str = r#"<h1>History</h1><p class="muted" id="count"></p>
<div class="bar"><input type="search" id="q" placeholder="search your history" autofocus>
<button data-clear="3600">clear last hour</button><button data-clear="86400">last day</button><button data-clear="604800">last week</button><button data-clear="all">everything</button></div>
<div id="list"></div><p class="muted" id="more"></p>"#;

const HISTORY_JS: &str = r#"
const send = (o) => window.ipc.postMessage('page:' + JSON.stringify(Object.assign({ k: KEY }, o)));
let items = [], now = 0;
const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
const host = (u) => { try { return new URL(u).host || u; } catch (_) { return u; } };
const dayName = (t) => {
  const d = new Date(t * 1000), today = new Date(now * 1000);
  const start = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((start(today) - start(d)) / 86400000);
  if (diff === 0) return 'today';
  if (diff === 1) return 'yesterday';
  return d.toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric', year: d.getFullYear() === today.getFullYear() ? undefined : 'numeric' });
};
function render() {
  const q = $('q').value.trim().toLowerCase();
  const hits = q ? items.filter((v) => (v.t + ' ' + v.u).toLowerCase().includes(q)) : items;
  const shown = hits.slice(0, 600);
  const list = $('list');
  list.replaceChildren();
  let day = '';
  for (const v of shown) {
    const dn = dayName(v.l);
    if (dn !== day) { day = dn; list.append(el('div', 'day', dn)); }
    const row = el('div', 'item');
    row.append(el('div', 'time', new Date(v.l * 1000).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })));
    const what = el('div', 'what');
    const a = el('a', null, v.t || v.u);
    if (/^(https?|file|ultra):/i.test(v.u)) a.href = v.u;
    a.title = v.u;
    what.append(a, el('div', 'host', host(v.u) + (v.n > 1 ? ' · ' + v.n + ' visits' : '')));
    const x = el('button', 'x', '×');
    x.title = 'remove from history';
    x.onclick = () => send({ a: 'forget', u: v.u });
    row.append(what, x);
    list.append(row);
  }
  $('count').textContent = items.length ? items.length + ' pages' : 'nothing here yet';
  $('more').textContent = hits.length > shown.length ? 'showing the latest ' + shown.length + ' of ' + hits.length + ' · search to narrow it down' : (q && !hits.length ? 'nothing matches' : '');
}
let got = false;
window.ultraData = (d) => { got = true; items = d.items; now = d.now; render(); };
$('q').addEventListener('input', render);
document.querySelectorAll('[data-clear]').forEach((b) => { b.onclick = () => {
  const c = b.dataset.clear;
  if (c === 'all' && !confirm('Clear all of your history?')) return;
  send({ a: 'clear', secs: c === 'all' ? 0 : +c });
}; });
// Ask until ULTRA answers (a request sent while the page is still loading can go unanswered).
const hello = () => { if (!got) { send({ a: 'ready' }); setTimeout(hello, 400); } };
hello();
"#;

const MEMORY_BODY: &str = r#"<h1>Memory</h1><p class="muted" id="note"></p>
<div class="cards"><div class="card"><b id="total">…</b><span>ULTRA in all</span></div><div class="card"><b id="cpu">…</b><span>CPU</span></div>
<div class="card"><b id="awake">…</b><span>tabs awake</span></div><div class="card"><b id="asleep">…</b><span>asleep (using nothing)</span></div></div>
<div class="bar"><button id="trim">sleep every hidden tab</button></div>
<table class="tabs"><thead><tr><th>tab</th><th>state</th><th class="num" id="memh">memory</th><th class="num" id="cpuh">CPU</th><th class="num">idle</th><th></th></tr></thead><tbody id="rows"></tbody></table>"#;

const MEMORY_JS: &str = r#"
const send = (o) => window.ipc.postMessage('page:' + JSON.stringify(Object.assign({ k: KEY }, o)));
const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
const mb = (x) => x == null ? '–' : x >= 1024 ? (x / 1024).toFixed(1) + ' GB' : Math.round(x) + ' MB';
const ago = (s) => s < 60 ? 'now' : s < 3600 ? Math.round(s / 60) + ' min' : s < 86400 ? Math.round(s / 3600) + ' h' : Math.round(s / 86400) + ' d';
window.ultraData = (d) => {
  const proc = d.per === 'process';
  $('total').textContent = d.total ? mb(d.total) : '…';
  $('cpu').textContent = d.total ? d.cpu.toFixed(1) + '%' : '…';
  const awake = d.tabs.filter((t) => t.s !== 'asleep').length;
  $('awake').textContent = awake;
  $('asleep').textContent = d.tabs.length - awake;
  $('note').textContent = proc
    ? "each tab runs in its own process, and its numbers are that process's. sleeping a tab frees all of it; it reloads when you come back."
    : "tabs share the engine's processes, so the per-tab number is the page's own JavaScript memory. sleeping a tab frees everything it uses; it reloads when you come back.";
  $('memh').textContent = proc ? 'memory' : 'JS memory';
  $('cpuh').style.display = proc ? '' : 'none';
  const max = Math.max(1, ...d.tabs.map((t) => t.mb || 0));
  const rows = $('rows');
  rows.replaceChildren();
  for (const t of d.tabs) {
    const tr = el('tr');
    const name = el('td');
    const n = el('div', 'name', (t.audio ? '♪ ' : '') + (t.t || t.u));
    n.title = t.u;
    n.onclick = () => send({ a: 'show', id: t.id });
    name.append(n, el('div', 'muted', 'workspace ' + t.ws));
    const st = el('td');
    st.append(el('span', 'st ' + t.s, t.s));
    const m = el('td', 'num', mb(t.mb));
    if (t.mb) { const b = el('div', 'bar-mem'); b.style.width = Math.max(4, t.mb / max * 100) + '%'; m.append(b); }
    const c = el('td', 'num', t.cpu == null ? '–' : t.cpu.toFixed(1) + '%');
    c.style.display = proc ? '' : 'none';
    const act = el('td');
    const b = el('button', null, 'sleep');
    b.disabled = t.s !== 'awake';
    b.title = t.s === 'visible' ? "it's on screen" : t.s === 'asleep' ? 'already asleep' : 'free its memory now';
    b.onclick = () => send({ a: 'sleep', id: t.id });
    act.append(b);
    tr.append(name, st, m, c, el('td', 'num', t.s === 'visible' ? '–' : ago(t.idle)), act);
    rows.append(tr);
  }
};
$('trim').onclick = () => send({ a: 'trim' });
send({ a: 'ready' });
setInterval(() => { if (document.visibilityState === 'visible') send({ a: 'refresh' }); }, 2000);
"#;


const CELL_CSS: &str = r#"
body.wide main { max-width: none; padding: 0; }
body.wide { --acc: #9fe3d0; --rule: #c9cdd2; --line: #262626; --head: #1a1a1a; overflow: hidden; }
#sheet { display: flex; flex-direction: column; height: 100vh; }
.chead { display: flex; align-items: center; gap: 10px; padding: 12px 18px 8px; }
.crumb { display: flex; align-items: center; gap: 7px; color: #9a9a9a; text-decoration: none; font-size: 13px; padding: 4px 8px 4px 4px; border-radius: 6px; white-space: nowrap; }
.crumb:hover { background: #1d1d1d; color: #e8e8e8; }
.crumb .logo { width: 22px; height: 22px; border-radius: 5px; background: linear-gradient(135deg, #9fe3d0, #4fb39b); color: #0c1d18; display: grid; place-items: center; font-size: 13px; font-weight: 700; }
.slash { color: #444; }
#title { flex: 1; min-width: 0; background: none; border: 1px solid transparent; border-radius: 6px; color: #f2f2f2; font: 600 18px system-ui, -apple-system, "Segoe UI", sans-serif; outline: none; padding: 4px 8px; }
#title:hover { border-color: #2a2a2a; }
#title:focus { border-color: var(--acc); background: #171717; }
#title::placeholder { color: #5a5a5a; }
#owner { color: #777; font-size: 12px; }
.pill { font-size: 12px; color: #9fe3d0; background: #13241f; border: 1px solid #1f3d35; border-radius: 999px; padding: 2px 10px; white-space: nowrap; transition: color .2s, background .2s, border-color .2s; }
.pill.busy { color: #c8c8c8; background: #1c1c1c; border-color: #2c2c2c; }
.pill.bad { color: #ffb4ab; background: #2a1514; border-color: #4a2523; }
.tools { display: flex; align-items: center; gap: 2px; margin: 0 14px; padding: 4px 6px; background: #181818; border: 1px solid #242424; border-radius: 8px; flex-wrap: wrap; }
.tools button { width: 30px; height: 28px; padding: 0; display: inline-grid; place-items: center; background: none; border: 0; border-radius: 5px; color: #c4c4c4; font-size: 14px; cursor: pointer; }
.tools button:hover { background: #262626; color: #fff; border: 0; }
.tools button.on { background: #1d3a33; color: var(--acc); }
.tools button:disabled { opacity: .3; background: none; }
.tools button svg { width: 16px; height: 16px; }
.tools .sep { width: 1px; height: 18px; background: #2c2c2c; margin: 0 5px; }
.tools select { height: 28px; background: none; color: #c4c4c4; border: 0; border-radius: 5px; padding: 0 6px; font: 13px system-ui, sans-serif; cursor: pointer; outline: none; }
.tools select:hover { background: #262626; }
.tools select option { background: #1b1b1b; }
.tools button.colorbtn { position: relative; display: block; }
.tools .colorbtn .glyph { position: absolute; left: 0; right: 0; top: 4px; font-weight: 700; font-size: 14px; line-height: 15px; text-align: center; }
.tools .colorbtn svg { position: absolute; left: 7px; top: 4px; width: 16px; height: 16px; }
.tools .colorbtn .cline { position: absolute; left: 7px; right: 7px; bottom: 4px; height: 3px; border-radius: 2px; box-shadow: 0 0 0 1px rgba(255,255,255,.14); }
.tools .caret { width: 16px; font-size: 10px; color: #888; }
.drop { position: relative; display: inline-flex; }
.menu { display: none; position: absolute; top: 32px; left: 0; z-index: 20; background: #1e1e1e; border: 1px solid #333; border-radius: 8px; padding: 6px; box-shadow: 0 10px 30px rgba(0,0,0,.45); min-width: 150px; }
.drop.open .menu { display: block; animation: pop .12s ease-out; }
@keyframes pop { from { opacity: 0; transform: translateY(-4px); } }
.menu > button { display: block; width: 100%; text-align: left; height: auto; padding: 6px 10px; background: none; border: 0; border-radius: 5px; color: #ddd; font-size: 13px; }
.menu > button:hover { background: #2a2a2a; }
.swatches .sw { display: grid; grid-template-columns: repeat(6, 22px); gap: 5px; padding: 6px 4px 2px; }
.swatches .sw button { width: 22px; height: 22px; border-radius: 50%; border: 1px solid rgba(255,255,255,.15); padding: 0; cursor: pointer; }
.swatches .sw button:hover { transform: scale(1.15); border-color: #fff; }
.fbar { display: flex; align-items: center; gap: 0; margin: 8px 14px; background: #161616; border: 1px solid #262626; border-radius: 8px; overflow: hidden; }
#ref { min-width: 78px; padding: 7px 12px; font: 600 12px ui-monospace, Consolas, monospace; color: var(--acc); border-right: 1px solid #262626; text-align: center; }
.fx { padding: 0 10px; color: #6b6b6b; font: italic 600 13px Georgia, serif; border-right: 1px solid #262626; align-self: stretch; display: grid; place-items: center; }
#fx { flex: 1; background: none; border: 0; color: #eee; padding: 7px 12px; font: 13px ui-monospace, Consolas, monospace; outline: none; }
#wrap { position: relative; flex: 1; overflow: auto; margin: 0 14px 14px; border: 1px solid var(--line); border-radius: 8px; background: #121212; }
#grid { border-collapse: separate; border-spacing: 0; margin: 0; width: auto; table-layout: fixed; user-select: none; font: 13px system-ui, -apple-system, "Segoe UI", sans-serif; }
#grid th, #grid td { border: 0; border-right: 1px solid var(--line); border-bottom: 1px solid var(--line); padding: 0 8px; height: 26px; vertical-align: middle; line-height: 1.2; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; background: #131313; color: #dedede; }
#grid thead th { position: sticky; top: 0; z-index: 3; background: var(--head); color: #8d8d8d; font-weight: 500; font-size: 12px; text-align: center; padding: 0; }
#grid tbody th { position: sticky; left: 0; z-index: 2; background: var(--head); color: #7a7a7a; font-weight: 400; font-size: 12px; text-align: center; padding: 0; }
#grid th.corner { left: 0; z-index: 4; }
#grid th.hl { background: #1f2b28; color: var(--acc); }
#grid td.num { text-align: right; font-variant-numeric: tabular-nums; }
#grid td.bool { text-align: center; }
#grid td.err { color: #ffb4ab; }
.rz { position: absolute; top: 0; right: -3px; width: 7px; height: 100%; cursor: col-resize; z-index: 5; }
.rz:hover, body.resizing .rz { background: linear-gradient(var(--acc), var(--acc)) center / 2px 100% no-repeat; }
body.resizing { cursor: col-resize; }
#merges .mg { position: absolute; z-index: 1; pointer-events: none; box-sizing: border-box; background: #131313; color: #dedede; border-right: 1px solid var(--line); border-bottom: 1px solid var(--line); padding: 0 8px; font: 13px system-ui, -apple-system, "Segoe UI", sans-serif; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
#merges .mg.tall { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.35; padding: 5px 8px; text-overflow: clip; }
#merges .mg.num { text-align: right; font-variant-numeric: tabular-nums; }
#merges .mg.bool { text-align: center; }
#merges .mg.err { color: #ffb4ab; }
#cur, #range { position: absolute; pointer-events: none; z-index: 1; box-sizing: border-box; border-radius: 2px; }
#cur { border: 2px solid var(--acc); box-shadow: 0 0 0 1px rgba(0,0,0,.4), 0 0 12px rgba(159,227,208,.25); }
#range { border: 1px solid var(--acc); background: rgba(159,227,208,.09); }
body.ready #cur, body.ready #range { transition: left .11s cubic-bezier(.2,.8,.2,1), top .11s cubic-bezier(.2,.8,.2,1), width .11s cubic-bezier(.2,.8,.2,1), height .11s cubic-bezier(.2,.8,.2,1); }
#ed { position: absolute; display: none; z-index: 6; box-sizing: border-box; background: #0e0e0e; color: #fff; border: 2px solid var(--acc); border-radius: 2px; font: 13px system-ui, -apple-system, "Segoe UI", sans-serif; padding: 0 7px; outline: none; box-shadow: 0 6px 20px rgba(0,0,0,.5); }
#sink { position: fixed; left: -1000px; top: 0; width: 10px; opacity: 0; }
#gone { max-width: 560px; margin: 80px auto; padding: 0 28px; }
.lhead { display: flex; align-items: flex-end; justify-content: space-between; gap: 16px; margin-bottom: 18px; }
.lhead h1 { display: flex; align-items: center; gap: 10px; }
.lhead .logo { width: 30px; height: 30px; border-radius: 7px; background: linear-gradient(135deg, #9fe3d0, #4fb39b); color: #0c1d18; display: grid; place-items: center; font-size: 17px; font-weight: 700; }
.lhead p { margin: 4px 0 0; }
button.primary { background: #9fe3d0; color: #0c1d18; border-color: #9fe3d0; font-weight: 600; padding: 8px 16px; border-radius: 8px; font-size: 14px; white-space: nowrap; }
button.primary:hover { background: #bdf0e2; border-color: #bdf0e2; color: #0c1d18; }
button.primary:disabled { opacity: .4; }
#q { width: 100%; box-sizing: border-box; background: #181818; border: 1px solid #2a2a2a; border-radius: 8px; color: #eee; padding: 9px 12px; font: inherit; outline: none; margin-bottom: 16px; }
#q:focus { border-color: #9fe3d0; }
.cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 14px; }
.sheetcard { position: relative; display: block; text-decoration: none; background: #171717; border: 1px solid #262626; border-radius: 10px; overflow: hidden; transition: border-color .15s, transform .15s, box-shadow .15s; }
.sheetcard:hover { border-color: #3a5a52; transform: translateY(-2px); box-shadow: 0 8px 24px rgba(0,0,0,.35); }
.sheetcard .thumb { height: 96px; background-color: #121212; background-image: linear-gradient(#232323 1px, transparent 1px), linear-gradient(90deg, #232323 1px, transparent 1px); background-size: 34px 16px; border-bottom: 1px solid #222; position: relative; }
.sheetcard .thumb::after { content: ''; position: absolute; left: 0; top: 0; width: 34px; height: 100%; background: rgba(159,227,208,.05); border-right: 1px solid #2c3f3a; }
.sheetcard .meta { padding: 10px 12px 12px; }
.sheetcard .name { color: #ececec; font-weight: 600; font-size: 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.sheetcard .when { color: #7c7c7c; font-size: 12px; margin-top: 3px; }
.sheetcard .del { position: absolute; top: 8px; right: 8px; width: 26px; height: 26px; padding: 0; border-radius: 6px; background: rgba(20,20,20,.85); border: 1px solid #333; color: #bbb; opacity: 0; transition: opacity .15s; }
.sheetcard:hover .del { opacity: 1; }
.sheetcard .del:hover { color: #ffb4ab; border-color: #6b3330; }
.empty { text-align: center; color: #7a7a7a; padding: 50px 20px; border: 1px dashed #2c2c2c; border-radius: 10px; }
"#;

const CELL_BODY: &str = r#"<div id="sheet"><header class="chead"><a href="ultra://cell" class="crumb" title="all your sheets"><span class="logo">▦</span>Cell</a><span class="slash">/</span>
<input id="title" placeholder="untitled sheet" maxlength="120" spellcheck="false" autocomplete="off"><span id="owner"></span><span id="status" class="pill">saved</span></header>
<div class="tools" id="tools"><button data-t="undo" id="undo-b" title="undo (ctrl+z)"><svg viewBox="0 0 16 16"><path d="M5.5 4 2.5 7l3 3M3 7h6.5a3.5 3.5 0 0 1 0 7H8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg></button><button data-t="redo" id="redo-b" title="redo (ctrl+y)"><svg viewBox="0 0 16 16"><path d="M10.5 4l3 3-3 3M13 7H6.5a3.5 3.5 0 0 0 0 7H8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg></button><i class="sep"></i>
<select id="nf" title="number format"><option value="">automatic</option><option value="n2">1,234.50</option><option value="int">1,235</option><option value="pct">12.5%</option><option value="usd">$1,234.50</option></select><i class="sep"></i>
<button data-t="b" title="bold (ctrl+b)"><b>B</b></button><button data-t="i" title="italic (ctrl+i)"><i style="font-family:Georgia,serif">I</i></button><button data-t="u" title="underline (ctrl+u)"><u>U</u></button><i class="sep"></i>
<span class="drop"><button data-t="color" class="colorbtn" title="text color"><span class="glyph">A</span><span class="cline" id="color-bar" style="background:#e8eaed"></span></button><div class="menu swatches" data-for="color"></div></span>
<span class="drop"><button data-t="fill" class="colorbtn" title="fill color"><svg viewBox="0 0 16 16"><path d="M3 8.5 7.5 4l4.5 4.5L8.5 12a1 1 0 0 1-1.4 0L3 8.5Z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M6 2.5 7.5 4M13.2 10.2s1.1 1.4 1.1 2.1a1.1 1.1 0 0 1-2.2 0c0-.7 1.1-2.1 1.1-2.1Z" fill="currentColor" stroke="none"/></svg><span class="cline" id="fill-bar" style="background:transparent"></span></button><div class="menu swatches" data-for="fill"></div></span><i class="sep"></i>
<button data-t="al" title="align left"><svg viewBox="0 0 16 16"><path d="M2.5 4h11M2.5 7h7M2.5 10h11M2.5 13h7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg></button><button data-t="ac" title="align center"><svg viewBox="0 0 16 16"><path d="M2.5 4h11M4.5 7h7M2.5 10h11M4.5 13h7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg></button><button data-t="ar" title="align right"><svg viewBox="0 0 16 16"><path d="M2.5 4h11M6.5 7h7M2.5 10h11M6.5 13h7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg></button><i class="sep"></i>
<span class="drop"><button data-t="border" title="border around the selection (outside edges only)"><svg viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="11" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M8 5v6M5 8h6" stroke="currentColor" stroke-width="1" stroke-dasharray="1 1.3" opacity=".5"/></svg></button><button data-t="menu" class="caret" title="more borders">▾</button><div class="menu"><button data-b="outer">outline the selection</button><button data-b="all">every cell</button><button data-b="none">remove borders</button></div></span>
<button data-t="merge" title="merge: make the selected cells one big cell (again to split it)"><svg viewBox="0 0 16 16"><rect x="1.5" y="3.5" width="13" height="9" rx="1" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M4 8h8M4 8l2-2M4 8l2 2M12 8l-2-2M12 8l-2 2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/></svg></button>
<button data-t="clear" title="clear formatting"><svg viewBox="0 0 16 16"><path d="M4 3h8M8 3l-2 10M3 13h5M10.5 9.5l3 3m0-3-3 3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg></button></div>
<div class="fbar"><span id="ref">A1</span><span class="fx">fx</span><input id="fx" spellcheck="false" autocomplete="off" placeholder="a value, or a formula like =SUM(A1:A5)"></div>
<div id="wrap"><table id="grid"></table><div id="merges"></div><div id="range"></div><div id="cur"></div><input id="ed" spellcheck="false" autocomplete="off"></div>
<input id="sink" aria-label="sheet" autocomplete="off"></div>
<div id="gone" style="display:none"><h1>Cell</h1><p id="gone-msg"></p><p><a href="ultra://cell">your sheets</a> · <a href="ultra://settings">settings</a></p></div>"#;

const CELL_JS: &str = concat!(
    "const send = (o) => window.ipc.postMessage('page:' + JSON.stringify(Object.assign({ k: KEY }, o)));\ndocument.body.classList.add('wide');\n",
    include_str!("cell.js"),
    "\nconst hello = () => { if (!window.__cellLoaded) { send({ a: 'ready' }); setTimeout(hello, 400); } };\nconst orig = window.ultraData; window.ultraData = (d) => { window.__cellLoaded = true; orig(d); };\nhello();\n"
);

const CELL_LIST_BODY: &str = r#"<header class="lhead"><div><h1><span class="logo">▦</span>Cell</h1><p class="muted" id="sub"></p></div><button id="new" class="primary">+ New sheet</button></header>
<input type="search" id="q" placeholder="Search your sheets" autocomplete="off">
<div id="list" class="cards"></div>"#;

const CELL_LIST_JS: &str = r#"
const send = (o) => window.ipc.postMessage('page:' + JSON.stringify(Object.assign({ k: KEY }, o)));
const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
let items = [], got = false;
function render() {
  const q = $('q').value.trim().toLowerCase();
  const hits = items.filter((s) => !q || (s.title || 'untitled sheet').toLowerCase().includes(q));
  const list = $('list');
  list.replaceChildren();
  $('q').style.display = items.length ? '' : 'none';
  if (!hits.length) {
    const e = el('div', 'empty', items.length ? 'No sheet matches.' : 'No sheets yet. Click "New sheet" to make your first one.');
    e.style.gridColumn = '1 / -1';
    list.append(e);
  }
  for (const s of hits) {
    const card = el('a', 'sheetcard');
    card.href = 'ultra://cell/' + s.id;
    const meta = el('div', 'meta');
    meta.append(el('div', 'name', s.title || 'untitled sheet'), el('div', 'when', 'Edited ' + new Date(s.updated).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }) + ' · ' + s.filled + (s.filled === 1 ? ' cell' : ' cells')));
    const x = el('button', 'del', '×');
    x.title = 'delete this sheet';
    x.onclick = (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (confirm('Delete "' + (s.title || 'untitled sheet') + '"? This can\'t be undone.')) send({ a: 'delete', id: s.id });
    };
    card.append(el('div', 'thumb'), meta, x);
    list.append(card);
  }
}
window.ultraData = (d) => {
  got = true;
  if (d.noid) {
    $('sub').textContent = 'Cell saves spreadsheets to your ULTRA ID, so you need one first.';
    $('new').disabled = true;
    $('q').style.display = 'none';
    const e = el('div', 'empty'); const a = el('a', null, 'Create your ULTRA ID in settings'); a.href = 'ultra://settings'; e.append(a);
    e.style.gridColumn = '1 / -1';
    $('list').replaceChildren(e);
    return;
  }
  $('sub').textContent = 'Spreadsheets saved to your ULTRA ID, @' + d.me + '.';
  items = d.items;
  render();
};
$('new').onclick = () => send({ a: 'new' });
$('q').addEventListener('input', render);
const hello = () => { if (!got) { send({ a: 'ready' }); setTimeout(hello, 400); } };
hello();
"#;

fn about() -> String {
    format!(
        "<h1>{name}</h1><p class=\"muted\">{version}</p>\
         <p>A fast, minimal, tiling web browser. Free software under the \
         <a href=\"ultra://licenses\">GNU General Public License v3</a>.</p>\
         <h2>ULTRA's pages</h2><p>Type any of these into the address bar.</p>{list}",
        name = escape(crate::edition::NAME),
        version = escape(&crate::updater::version()),
        list = list()
    )
}

fn list() -> String {
    let rows: String = PAGES
        .iter()
        .map(|(n, d)| format!("<tr><td><a href=\"ultra://{n}\">ultra://{n}</a></td><td>{d}</td></tr>"))
        .collect();
    format!("<table class=\"pages\">{rows}</table>")
}

/// Markdown to HTML, with the repository's links between documents pointing at ULTRA's pages.
fn markdown(md: &str) -> String {
    use pulldown_cmark::{html, Options, Parser};
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(md, Options::ENABLE_TABLES));
    out.replace("href=\"PRIVACY.md\"", "href=\"ultra://privacy\"")
        .replace("href=\"TERMS.md\"", "href=\"ultra://terms\"")
        .replace("href=\"THIRD_PARTY_NOTICES.md\"", "href=\"ultra://licenses\"")
        .replace("href=\"LICENSE\"", "href=\"ultra://licenses#gpl\"")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes the Cell page out for the headless test (ULTRA_CELL_HTML=path).
    #[test]
    fn cell_page_out() {
        if let Some(p) = std::env::var_os("ULTRA_CELL_HTML") {
            std::fs::write(p, html("ultra://cell/x")).unwrap();
        }
    }

    #[test]
    fn addresses() {
        assert_eq!(normalize("ultra://Settings/").as_deref(), Some("ultra://settings"));
        assert_eq!(normalize("ultra:privacy").as_deref(), Some("ultra://privacy"));
        assert_eq!(normalize("ultra://").as_deref(), Some("ultra://about"));
        assert_eq!(normalize("ultra://home").as_deref(), Some(crate::HOME));
        assert_eq!(normalize("ultra://cell/ab12cd34ef").as_deref(), Some("ultra://cell/ab12cd34ef"));
        assert_eq!(normalize("ultra:cell").as_deref(), Some("ultra://cell"));
        assert_eq!(normalize("ultra://cell/../x").as_deref(), Some("ultra://cell"));
        assert!(is_live("ultra://cell/ab12cd34ef") && is_live("ultra://cell") && !is_live("ultra://terms"));
        assert_eq!(normalize("https://ultra.example"), None);
        assert_eq!(panel("ultra://settings"), Some("settings"));
        assert!(is_page("ultra://terms") && !is_page("ultra://settings") && !is_page("https://x.com"));
    }

    #[test]
    fn documents_render() {
        let p = html("ultra://privacy");
        assert!(p.contains("<title>Privacy Policy</title>") && p.contains("<table>"));
        assert!(html("ultra://terms").contains("href=\"ultra://privacy\""));
        assert!(html("ultra://licenses").contains("GNU GENERAL PUBLIC LICENSE"));
        assert!(html("ultra://<x>").contains("ultra://&lt;x&gt;"));
        assert!(html("ultra://history").contains("window.ultraData") && html("ultra://memory").contains("sleep every hidden tab"));
        assert!(html("ultra://history").contains(secret()) && !html("ultra://privacy").contains(secret()) && secret().len() == 32);
    }
}
