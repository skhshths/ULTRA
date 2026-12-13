// ULTRA Cell: one spreadsheet (ultra://cell/<id>). ULTRA hands over the sheet through
// ultraData(); every change is sent back with page:{a:'save'} a moment later.
// `send` and KEY come from the page around this script.
(() => {
  const COLS = 26, MAX_ROWS = 5000;
  const $ = (id) => document.getElementById(id);
  const colName = (c) => String.fromCharCode(65 + c);
  const key = (c, r) => colName(c) + (r + 1);
  const parseRef = (s) => {
    const m = /^\$?([A-Za-z])\$?(\d+)$/.exec(s);
    if (!m) return null;
    const c = m[1].toUpperCase().charCodeAt(0) - 65, r = +m[2] - 1;
    return c < COLS && r >= 0 && r < MAX_ROWS ? { c, r } : null;
  };

  // ── formulas ──
  class Err { constructor(t) { this.t = t; } toString() { return this.t; } }
  const isErr = (v) => v instanceof Err;
  let cells = {}, cache = new Map();
  const num = (v) => {
    if (isErr(v)) throw v;
    if (v == null || v === '') return 0;
    if (typeof v === 'boolean') return v ? 1 : 0;
    if (typeof v === 'number') return v;
    const n = Number(String(v).trim());
    if (String(v).trim() !== '' && !isNaN(n)) return n;
    throw new Err('#VALUE!');
  };
  const str = (v) => { if (isErr(v)) throw v; return v == null ? '' : typeof v === 'boolean' ? (v ? 'TRUE' : 'FALSE') : String(v); };
  const truthy = (v) => { if (isErr(v)) throw v; return typeof v === 'string' ? v !== '' && v.toUpperCase() !== 'FALSE' : !!v; };
  const flat = (args) => args.flatMap((a) => (a && a.range ? a.range : [a]));
  const nums = (args) => flat(args).filter((v) => { if (isErr(v)) throw v; return typeof v === 'number' || typeof v === 'boolean'; }).map(num);
  const FN = {
    SUM: (a) => nums(a).reduce((x, y) => x + y, 0),
    AVERAGE: (a) => { const n = nums(a); if (!n.length) throw new Err('#DIV/0!'); return n.reduce((x, y) => x + y, 0) / n.length; },
    MIN: (a) => { const n = nums(a); return n.length ? Math.min(...n) : 0; },
    MAX: (a) => { const n = nums(a); return n.length ? Math.max(...n) : 0; },
    COUNT: (a) => nums(a).length,
    COUNTA: (a) => flat(a).filter((v) => v != null && v !== '').length,
    ROUND: (a) => { const p = Math.pow(10, a.length > 1 ? num(a[1]) : 0); return Math.round(num(a[0]) * p) / p; },
    ABS: (a) => Math.abs(num(a[0])),
    SQRT: (a) => { const x = num(a[0]); if (x < 0) throw new Err('#NUM!'); return Math.sqrt(x); },
    POWER: (a) => Math.pow(num(a[0]), num(a[1])),
    MOD: (a) => { const d = num(a[1]); if (d === 0) throw new Err('#DIV/0!'); return num(a[0]) - d * Math.floor(num(a[0]) / d); },
    IF: (a) => (truthy(a[0]) ? a[1] : a.length > 2 ? a[2] : false),
    AND: (a) => flat(a).every(truthy),
    OR: (a) => flat(a).some(truthy),
    NOT: (a) => !truthy(a[0]),
    CONCAT: (a) => flat(a).map(str).join(''),
    LEN: (a) => str(a[0]).length,
    UPPER: (a) => str(a[0]).toUpperCase(),
    LOWER: (a) => str(a[0]).toLowerCase(),
    TODAY: () => new Date().toISOString().slice(0, 10),
  };
  FN.AVG = FN.AVERAGE; FN.CONCATENATE = FN.CONCAT;

  function tokens(src) {
    const out = [], re = /\s*(?:(\d+\.?\d*(?:[eE][-+]?\d+)?|\.\d+)|("(?:[^"]|"")*")|(\$?[A-Za-z]+\$?\d+|[A-Za-z_][A-Za-z0-9_.]*)|(<>|<=|>=|[-+*/^&(),:=<>%]))/y;
    let i = 0;
    while (i < src.length) {
      if (/^\s*$/.test(src.slice(i))) break;
      re.lastIndex = i;
      const m = re.exec(src);
      if (!m) throw new Err('#ERR');
      i = re.lastIndex;
      if (m[1] != null) out.push({ t: 'n', v: +m[1] });
      else if (m[2] != null) out.push({ t: 's', v: m[2].slice(1, -1).replace(/""/g, '"') });
      else if (m[3] != null) out.push({ t: 'id', v: m[3] });
      else out.push({ t: 'op', v: m[4] });
    }
    return out;
  }
  function evalFormula(src, stack) {
    const tk = tokens(src);
    let p = 0;
    const peek = () => tk[p], take = () => tk[p++];
    const isOp = (v) => tk[p] && tk[p].t === 'op' && tk[p].v === v;
    const expect = (v) => { if (!isOp(v)) throw new Err('#ERR'); p++; };
    const compare = () => {
      let l = concat();
      while (tk[p] && tk[p].t === 'op' && ['=', '<>', '<', '>', '<=', '>='].includes(tk[p].v)) {
        const op = take().v;
        let r = concat();
        // An empty cell counts as 0 next to a number (=A5=0 is TRUE for an empty A5).
        if (l == null && typeof r === 'number') l = 0;
        if (r == null && typeof l === 'number') r = 0;
        const both = typeof l === 'number' && typeof r === 'number';
        const a = both ? l : str(l).toLowerCase(), b = both ? r : str(r).toLowerCase();
        l = op === '=' ? a === b : op === '<>' ? a !== b : op === '<' ? a < b : op === '>' ? a > b : op === '<=' ? a <= b : a >= b;
      }
      return l;
    };
    const concat = () => { let l = add(); while (isOp('&')) { take(); l = str(l) + str(add()); } return l; };
    const add = () => {
      let l = mul();
      while (isOp('+') || isOp('-')) { const op = take().v, r = mul(); l = op === '+' ? num(l) + num(r) : num(l) - num(r); }
      return l;
    };
    const mul = () => {
      let l = pow();
      while (isOp('*') || isOp('/')) {
        const op = take().v, r = pow();
        if (op === '/') { if (num(r) === 0) throw new Err('#DIV/0!'); l = num(l) / num(r); } else l = num(l) * num(r);
      }
      return l;
    };
    const pow = () => { let l = unary(); while (isOp('^')) { take(); l = Math.pow(num(l), num(unary())); } return l; };
    const unary = () => {
      if (isOp('-')) { take(); return -num(unary()); }
      if (isOp('+')) { take(); return num(unary()); }
      let v = primary();
      if (isOp('%')) { take(); v = num(v) / 100; }
      return v;
    };
    const primary = () => {
      const t = take();
      if (!t) throw new Err('#ERR');
      if (t.t === 'n' || t.t === 's') return t.v;
      if (t.t === 'op' && t.v === '(') { const v = compare(); expect(')'); return v; }
      if (t.t === 'id') {
        const up = t.v.toUpperCase();
        if (isOp('(')) {
          take();
          const args = [];
          if (!isOp(')')) { do { args.push(arg()); } while (isOp(',') && take()); }
          expect(')');
          const f = FN[up];
          if (!f) throw new Err('#NAME?');
          return f(args);
        }
        if (up === 'TRUE') return true;
        if (up === 'FALSE') return false;
        const ref = parseRef(t.v);
        if (!ref) throw new Err('#NAME?');
        if (isOp(':')) throw new Err('#VALUE!'); // a range only makes sense inside a function
        const v = val(key(ref.c, ref.r), stack);
        if (isErr(v)) throw v;
        return v;
      }
      throw new Err('#ERR');
    };
    // A function argument may be a range (A1:B5).
    const arg = () => {
      const t = peek(), n = tk[p + 1];
      if (t && t.t === 'id' && n && n.t === 'op' && n.v === ':') {
        const a = parseRef(t.v), b = tk[p + 2] && tk[p + 2].t === 'id' ? parseRef(tk[p + 2].v) : null;
        if (!a || !b) throw new Err('#REF!');
        p += 3;
        const range = [];
        for (let r = Math.min(a.r, b.r); r <= Math.max(a.r, b.r); r++)
          for (let c = Math.min(a.c, b.c); c <= Math.max(a.c, b.c); c++) range.push(val(key(c, r), stack));
        return { range };
      }
      // An error in an argument is passed along, not thrown, so IF can skip the branch it
      // doesn't take (=IF(B1=0, 0, A1/B1)); functions that use the value raise it.
      try { return compare(); } catch (e) { if (isErr(e)) return e; throw e; }
    };
    const v = compare();
    if (p < tk.length) throw new Err('#ERR');
    return v;
  }
  function val(k, stack) {
    if (cache.has(k)) return cache.get(k);
    if (stack.has(k)) return new Err('#CYCLE!');
    const raw = cells[k];
    let v = null;
    if (raw == null || raw === '') v = null;
    else if (raw[0] === '=' && raw.length > 1) {
      stack.add(k);
      try { v = evalFormula(raw.slice(1), stack); if (v && v.range) v = new Err('#VALUE!'); } catch (e) { v = isErr(e) ? e : new Err('#ERR'); }
      stack.delete(k);
    } else if (/^\s*[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?\s*$/.test(raw)) v = +raw;
    else if (/^\s*true\s*$/i.test(raw)) v = true;
    else if (/^\s*false\s*$/i.test(raw)) v = false;
    else v = raw;
    cache.set(k, v);
    return v;
  }
  const show = (v) => v == null ? '' : isErr(v) ? v.t : typeof v === 'boolean' ? (v ? 'TRUE' : 'FALSE')
    : typeof v === 'number' ? (Number.isInteger(v) ? String(v) : String(Math.round(v * 1e10) / 1e10)) : String(v);
  window.__cellEval = (sheet, k) => { cells = sheet; cache = new Map(); return show(val(k, new Set())); };
  if (!document.getElementById('grid')) return; // loaded only for its formulas (tests)

  const NF = {
    n2: { minimumFractionDigits: 2, maximumFractionDigits: 2 },
    int: { maximumFractionDigits: 0 },
    pct: { style: 'percent', maximumFractionDigits: 2 },
    usd: { style: 'currency', currency: 'USD' },
  };
  const showFmt = (v, nf) => (typeof v === 'number' && NF[nf] ? v.toLocaleString(undefined, NF[nf]) : show(v));

  // ── the sheet ──
  const DEF_W = 100, HEAD_W = 46;
  let rows = 100, sel = { c: 0, r: 0 }, anchor = { c: 0, r: 0 }, editing = null, loaded = false, saveTimer = 0;
  let fmt = {}, widths = {}, painted = new Set();
  const undo = [], redo = [];
  const grid = $('grid'), wrap = $('wrap'), ed = $('ed'), fx = $('fx'), sink = $('sink'), curBox = $('cur'), rangeBox = $('range');
  const td = (c, r) => grid.tBodies[0] && grid.tBodies[0].rows[r] && grid.tBodies[0].rows[r].cells[c + 1];
  const width = (c) => widths[colName(c)] || DEF_W;

  function sizeColumns() {
    const cols = grid.querySelectorAll('col');
    let total = HEAD_W;
    for (let c = 0; c < COLS; c++) { cols[c + 1].style.width = width(c) + 'px'; total += width(c); }
    grid.style.width = total + 'px';
  }
  function rowHtml(from, to) {
    let h = '';
    for (let r = from; r < to; r++) h += `<tr><th>${r + 1}</th>${'<td></td>'.repeat(COLS)}</tr>`;
    return h;
  }
  function build() {
    let h = `<colgroup><col style="width:${HEAD_W}px">${'<col>'.repeat(COLS)}</colgroup><thead><tr><th class="corner"></th>`;
    for (let c = 0; c < COLS; c++) h += `<th>${colName(c)}<span class="rz" data-c="${c}"></span></th>`;
    grid.innerHTML = h + `</tr></thead><tbody>${rowHtml(0, rows)}</tbody>`;
    sizeColumns();
    painted = new Set();
  }
  // More rows as you scroll near the bottom (no button to press).
  function growRows() {
    if (rows >= MAX_ROWS) return;
    const add = Math.min(100, MAX_ROWS - rows);
    grid.tBodies[0].insertAdjacentHTML('beforeend', rowHtml(rows, rows + add));
    rows += add;
    paint();
    queueSave();
  }
  wrap.addEventListener('scroll', () => { if (wrap.scrollTop + wrap.clientHeight > wrap.scrollHeight - 240) growRows(); });

  function paintCell(k, c, r) {
    const cell = td(c, r);
    if (!cell) return;
    const raw = cells[k], f = fmt[k] || {};
    const v = raw == null || raw === '' ? null : val(k, new Set());
    cell.textContent = raw == null || raw === '' ? '' : showFmt(v, f.nf);
    cell.className = isErr(v) ? 'err' : typeof v === 'number' ? 'num' : typeof v === 'boolean' ? 'bool' : '';
    const s = cell.style;
    s.fontWeight = f.b ? '700' : '';
    s.fontStyle = f.i ? 'italic' : '';
    s.textDecoration = f.u ? 'underline' : '';
    s.color = f.color || '';
    s.background = f.fill || '';
    s.textAlign = f.align === 'l' ? 'left' : f.align === 'c' ? 'center' : f.align === 'r' ? 'right' : '';
    const bd = f.bd || '', line = 'var(--rule)';
    const sh = [];
    if (bd.includes('t')) sh.push(`inset 0 1.5px 0 ${line}`);
    if (bd.includes('b')) sh.push(`inset 0 -1.5px 0 ${line}`);
    if (bd.includes('l')) sh.push(`inset 1.5px 0 0 ${line}`);
    if (bd.includes('r')) sh.push(`inset -1.5px 0 0 ${line}`);
    s.boxShadow = sh.join(', ');
  }
  function paint() {
    cache = new Map();
    const keys = new Set([...Object.keys(cells), ...Object.keys(fmt), ...painted]);
    painted = new Set();
    for (const k of keys) {
      const ref = parseRef(k);
      if (!ref || ref.r >= rows) continue;
      paintCell(k, ref.c, ref.r);
      if (cells[k] || fmt[k]) painted.add(k);
    }
    mark(false);
  }

  // Merged cells: the top-left cell's formatting has m: [columns, rows].
  const merges = () => { const out = []; for (const k in fmt) { const m = fmt[k].m; const p = m && parseRef(k); if (p) out.push({ c0: p.c, r0: p.r, c1: Math.min(COLS - 1, p.c + m[0] - 1), r1: p.r + m[1] - 1 }); } return out; };
  const mergeAt = (c, r) => merges().find((e) => c >= e.c0 && c <= e.c1 && r >= e.r0 && r <= e.r1) || null;
  const extent = (c, r) => mergeAt(c, r) || { c0: c, r0: r, c1: c, r1: r };
  // Where an arrow, Tab or Enter goes: past the whole merged cell.
  const past = (c, r, dc, dr) => { const e = extent(c, r); return { c: dc > 0 ? e.c1 + 1 : dc < 0 ? e.c0 - 1 : c, r: dr > 0 ? e.r1 + 1 : dr < 0 ? e.r0 - 1 : r }; };
  const range = () => {
    let g = { c0: Math.min(sel.c, anchor.c), c1: Math.max(sel.c, anchor.c), r0: Math.min(sel.r, anchor.r), r1: Math.max(sel.r, anchor.r) };
    const ms = merges();
    for (let grown = true; grown;) {
      grown = false;
      for (const e of ms) {
        if (e.c0 > g.c1 || e.c1 < g.c0 || e.r0 > g.r1 || e.r1 < g.r0) continue;
        if (e.c0 < g.c0 || e.c1 > g.c1 || e.r0 < g.r0 || e.r1 > g.r1) { g = { c0: Math.min(g.c0, e.c0), c1: Math.max(g.c1, e.c1), r0: Math.min(g.r0, e.r0), r1: Math.max(g.r1, e.r1) }; grown = true; }
      }
    }
    return g;
  };
  const box = (c0, r0, c1, r1) => {
    r1 = Math.min(r1, rows - 1);
    const a = td(c0, r0), b = td(c1, r1), w = wrap.getBoundingClientRect();
    const ra = a.getBoundingClientRect(), rb = b.getBoundingClientRect();
    return { left: ra.left - w.left + wrap.scrollLeft, top: ra.top - w.top + wrap.scrollTop, width: rb.right - ra.left, height: rb.bottom - ra.top };
  };
  const place = (el, b) => Object.assign(el.style, { left: b.left + 'px', top: b.top + 'px', width: b.width + 'px', height: b.height + 'px' });
  // Merged cells are drawn over the grid: one box with the top-left cell's text and look.
  function drawMerges() {
    const host = $('merges');
    host.textContent = '';
    for (const e of merges()) {
      const src = td(e.c0, e.r0);
      if (!src || e.r0 >= rows) continue;
      const el = document.createElement('div'), b = box(e.c0, e.r0, e.c1, e.r1), s = src.style;
      el.className = 'mg ' + src.className + (e.r1 > e.r0 ? ' tall' : '');
      place(el, b);
      Object.assign(el.style, { fontWeight: s.fontWeight, fontStyle: s.fontStyle, textDecoration: s.textDecoration, color: s.color, background: s.background, boxShadow: s.boxShadow, textAlign: s.textAlign });
      if (e.r1 === e.r0) el.style.lineHeight = (b.height - 1) + 'px';
      el.textContent = src.textContent;
      host.appendChild(el);
    }
  }
  function mark(scroll = true) {
    drawMerges();
    const g = range(), here = extent(sel.c, sel.r);
    place(curBox, box(here.c0, here.r0, here.c1, here.r1));
    const multi = g.c0 !== here.c0 || g.c1 !== here.c1 || g.r0 !== here.r0 || g.r1 !== here.r1;
    rangeBox.style.display = multi ? 'block' : 'none';
    if (multi) place(rangeBox, box(g.c0, g.r0, g.c1, g.r1));
    grid.querySelectorAll('th.hl').forEach((x) => x.classList.remove('hl'));
    const head = grid.tHead.rows[0].cells;
    for (let c = g.c0; c <= g.c1; c++) head[c + 1].classList.add('hl');
    for (let r = g.r0; r <= g.r1; r++) grid.tBodies[0].rows[r].cells[0].classList.add('hl');
    $('ref').textContent = multi ? `${key(g.c0, g.r0)}:${key(g.c1, g.r1)}` : key(sel.c, sel.r);
    if (document.activeElement !== fx) fx.value = cells[key(sel.c, sel.r)] || '';
    tools();
    if (scroll) {
      const b = box(here.c0, here.r0, here.c0, here.r0), top = 26, left = HEAD_W;
      if (b.top - top < wrap.scrollTop) wrap.scrollTop = b.top - top;
      else if (b.top + b.height > wrap.scrollTop + wrap.clientHeight) wrap.scrollTop = b.top + b.height - wrap.clientHeight;
      if (b.left - left < wrap.scrollLeft) wrap.scrollLeft = b.left - left;
      else if (b.left + b.width > wrap.scrollLeft + wrap.clientWidth) wrap.scrollLeft = b.left + b.width - wrap.clientWidth;
    }
  }
  function select(c, r, extend) {
    sel = { c: Math.max(0, Math.min(COLS - 1, c)), r: Math.max(0, Math.min(rows - 1, r)) };
    // A click or move into a merged cell lands on the merged cell itself (its top-left).
    const e = !extend && mergeAt(sel.c, sel.r);
    if (e) sel = { c: e.c0, r: e.r0 };
    if (!extend) anchor = { ...sel };
    if (sel.r >= rows - 5) growRows();
    mark();
  }

  // Changes: [kind, address, value] with kind 'v' (what's typed) or 'f' (formatting, or null).
  // Every call is one undo step.
  const getF = (k) => (fmt[k] ? JSON.stringify(fmt[k]) : null);
  function apply(kind, k, v) {
    if (kind === 'v') { if (v) cells[k] = v; else delete cells[k]; }
    else if (v) fmt[k] = JSON.parse(v); else delete fmt[k];
  }
  function change(list, record = true) {
    const step = [];
    for (const [kind, k, v] of list) {
      const before = kind === 'v' ? cells[k] || '' : getF(k);
      const after = kind === 'v' ? (v || '').slice(0, 10000) : v && Object.keys(v).length ? JSON.stringify(v) : null;
      if (before === after) continue;
      step.push([kind, k, before, after]);
      apply(kind, k, after);
    }
    if (!step.length) return;
    if (record) { undo.push(step); if (undo.length > 300) undo.shift(); redo.length = 0; }
    paint();
    queueSave();
  }
  const setVal = (list) => change(list.map(([k, v]) => ['v', k, v]));
  function eachCell(fn) { const g = range(); for (let r = g.r0; r <= g.r1; r++) for (let c = g.c0; c <= g.c1; c++) fn(c, r, g); }
  // Formatting for the selection: fn(copy of a cell's formatting, column, row, range) edits it.
  function setFmt(fn) {
    const list = [];
    eachCell((c, r, g) => { const k = key(c, r), f = { ...(fmt[k] || {}) }; fn(f, c, r, g); for (const x in f) if (f[x] == null || f[x] === false || f[x] === '') delete f[x]; list.push(['f', k, f]); });
    change(list);
  }
  function toggle(prop) {
    let all = true;
    eachCell((c, r) => { if (!(fmt[key(c, r)] || {})[prop]) all = false; });
    setFmt((f) => { f[prop] = !all; });
  }
  // Borders: "outer" draws one line around the whole selection, never between its cells.
  function borders(mode) {
    setFmt((f, c, r, g) => {
      let bd = mode === 'none' ? '' : f.bd || '';
      const add = (s) => { if (!bd.includes(s)) bd += s; };
      if (mode === 'all') { add('t'); add('r'); add('b'); add('l'); }
      if (mode === 'outer') { if (r === g.r0) add('t'); if (r === g.r1) add('b'); if (c === g.c0) add('l'); if (c === g.c1) add('r'); }
      f.bd = bd;
    });
  }
  function startEdit(text) {
    const e = extent(sel.c, sel.r), b = box(e.c0, e.r0, e.c1, e.r1);
    editing = { c: sel.c, r: sel.r };
    place(ed, { ...b, width: Math.max(b.width, 140) });
    ed.style.display = 'block';
    const f = fmt[key(sel.c, sel.r)] || {};
    ed.style.fontWeight = f.b ? '700' : '';
    ed.style.fontStyle = f.i ? 'italic' : '';
    ed.value = text;
    ed.focus();
    ed.setSelectionRange(text.length, text.length);
  }
  function endEdit(commit, dc = 0, dr = 0) {
    if (!editing) return;
    const at = editing;
    editing = null;
    ed.style.display = 'none';
    if (commit) setVal([[key(at.c, at.r), ed.value]]);
    const to = past(at.c, at.r, dc, dr);
    select(to.c, to.r);
    sink.focus();
  }
  // Merge the selection into one cell (only the top-left cell's contents are kept), or split it.
  function mergeToggle() {
    const g = range(), here = mergeAt(sel.c, sel.r);
    if (here && g.c0 === here.c0 && g.c1 === here.c1 && g.r0 === here.r0 && g.r1 === here.r1) {
      const k = key(here.c0, here.r0), f = { ...fmt[k] };
      delete f.m;
      return change([['f', k, f]]);
    }
    if (g.c0 === g.c1 && g.r0 === g.r1) return;
    const ak = key(g.c0, g.r0), list = [];
    let lost = 0;
    for (let r = g.r0; r <= g.r1; r++) for (let c = g.c0; c <= g.c1; c++) {
      const k = key(c, r);
      if (k === ak) continue;
      if (cells[k]) { lost++; list.push(['v', k, '']); }
      if (fmt[k] && fmt[k].m) { const f = { ...fmt[k] }; delete f.m; list.push(['f', k, f]); }
    }
    list.push(['f', ak, { ...(fmt[ak] || {}), m: [g.c1 - g.c0 + 1, g.r1 - g.r0 + 1] }]);
    change(list);
    sel = { c: g.c0, r: g.r0 }; anchor = { ...sel };
    mark(false);
    if (lost) { $('status').textContent = `merged: ${lost} other cell${lost > 1 ? 's' : ''} cleared (ctrl+z brings ${lost > 1 ? 'them' : 'it'} back)`; $('status').className = 'pill'; }
  }
  function clearRange() { const list = []; eachCell((c, r) => list.push([key(c, r), ''])); setVal(list); }
  function step(back) {
    const s = (back ? undo : redo).pop();
    if (!s) return;
    (back ? redo : undo).push(s);
    for (const [kind, k, before, after] of s) apply(kind, k, back ? before : after);
    paint();
    queueSave();
  }
  function queueSave() {
    if (!loaded) return;
    $('status').textContent = 'saving…';
    $('status').className = 'pill busy';
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => send({ a: 'save', title: $('title').value, rows, cells, fmt, widths }), 450);
  }
  window.ultraSaved = (ok, msg) => { $('status').textContent = ok ? 'saved' : msg || "couldn't save"; $('status').className = ok ? 'pill' : 'pill bad'; };

  // ── toolbar ──
  const SWATCHES = ['#e8eaed', '#9aa0a6', '#5f6368', '#202124', '#f28b82', '#fbbc04', '#fff475', '#ccff90', '#a7ffeb', '#9fe3d0', '#aecbfa', '#d7aefb',
    '#c5221f', '#e37400', '#f9ab00', '#188038', '#129eaf', '#1967d2', '#7627bb', '#b80672'];
  document.querySelectorAll('.swatches').forEach((m) => {
    const which = m.dataset.for;
    m.innerHTML = `<button class="none" data-sw="">${which === 'fill' ? 'no fill' : 'automatic'}</button><div class="sw">` + SWATCHES.map((c) => `<button data-sw="${c}" style="background:${c}" title="${c}"></button>`).join('') + '</div>';
    m.addEventListener('mousedown', (e) => {
      const b = e.target.closest('[data-sw]');
      if (!b) return;
      e.preventDefault();
      const c = b.dataset.sw;
      setFmt((f) => { f[which] = c || null; });
      $(which + '-bar').style.background = c || (which === 'fill' ? 'transparent' : 'var(--fg)');
      closeMenus();
      sink.focus();
    });
  });
  const closeMenus = () => document.querySelectorAll('.drop.open').forEach((d) => d.classList.remove('open'));
  document.addEventListener('mousedown', (e) => { if (!e.target.closest('.drop')) closeMenus(); });
  $('tools').addEventListener('mousedown', (e) => {
    const b = e.target.closest('[data-t]');
    if (!b) return;
    e.preventDefault(); // keep the keyboard on the sheet
    const t = b.dataset.t;
    if (t === 'undo') step(true);
    else if (t === 'redo') step(false);
    else if (t === 'b' || t === 'i' || t === 'u') toggle(t);
    else if (t === 'al' || t === 'ac' || t === 'ar') { const a = t[1]; const cur = (fmt[key(sel.c, sel.r)] || {}).align; setFmt((f) => { f.align = cur === a ? null : a; }); }
    else if (t === 'border') borders('outer');
    else if (t === 'clear') setFmt((f) => { for (const x in f) if (x !== 'm') delete f[x]; });
    else if (t === 'merge') mergeToggle();
    else if (t === 'menu') { const d = b.closest('.drop'); const was = d.classList.contains('open'); closeMenus(); if (!was) d.classList.add('open'); return; }
    else if (t === 'color' || t === 'fill') { const d = b.closest('.drop'); const was = d.classList.contains('open'); closeMenus(); if (!was) d.classList.add('open'); return; }
    sink.focus();
  });
  document.querySelectorAll('[data-b]').forEach((b) => b.addEventListener('mousedown', (e) => { e.preventDefault(); borders(b.dataset.b); closeMenus(); sink.focus(); }));
  $('nf').addEventListener('change', () => { const v = $('nf').value; setFmt((f) => { f.nf = v || null; }); sink.focus(); });
  function tools() {
    const f = fmt[key(sel.c, sel.r)] || {};
    for (const t of ['b', 'i', 'u']) document.querySelector(`[data-t="${t}"]`).classList.toggle('on', !!f[t]);
    for (const a of ['l', 'c', 'r']) document.querySelector(`[data-t="a${a}"]`).classList.toggle('on', f.align === a);
    $('nf').value = f.nf || '';
    document.querySelector('[data-t="merge"]').classList.toggle('on', !!mergeAt(sel.c, sel.r));
    $('undo-b').disabled = !undo.length;
    $('redo-b').disabled = !redo.length;
  }

  // ── keyboard and mouse ──
  sink.addEventListener('keydown', (e) => {
    const k = e.key, mod = e.ctrlKey || e.metaKey;
    const mv = { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] }[k];
    if (mv) {
      if (mod) select(mv[0] < 0 ? 0 : mv[0] > 0 ? COLS - 1 : sel.c, mv[1] < 0 ? 0 : mv[1] > 0 ? rows - 1 : sel.r, e.shiftKey);
      else if (e.shiftKey) select(sel.c + mv[0], sel.r + mv[1], true);
      else { const to = past(sel.c, sel.r, mv[0], mv[1]); select(to.c, to.r); }
      e.preventDefault();
      return;
    }
    const lk = k.toLowerCase();
    if (mod && lk === 'z') { step(!e.shiftKey); e.preventDefault(); return; }
    if (mod && lk === 'y') { step(false); e.preventDefault(); return; }
    if (mod && lk === 'a') { anchor = { c: 0, r: 0 }; sel = { c: COLS - 1, r: rows - 1 }; mark(false); e.preventDefault(); return; }
    if (mod && (lk === 'b' || lk === 'i' || lk === 'u')) { toggle(lk); e.preventDefault(); return; }
    if (mod || e.altKey) return; // copy, paste and ULTRA's own shortcuts
    if (k === 'Enter' || k === 'F2') { startEdit(cells[key(sel.c, sel.r)] || ''); e.preventDefault(); }
    else if (k === 'Tab') { const to = past(sel.c, sel.r, e.shiftKey ? -1 : 1, 0); select(to.c, to.r); e.preventDefault(); }
    else if (k === 'Delete' || k === 'Backspace') { clearRange(); e.preventDefault(); }
    else if (k === 'Home') { select(0, sel.r, e.shiftKey); e.preventDefault(); }
    else if (k === 'PageDown' || k === 'PageUp') { select(sel.c, sel.r + (k === 'PageDown' ? 20 : -20), e.shiftKey); e.preventDefault(); }
    else if (k === 'Escape') { anchor = { ...sel }; mark(false); }
    else if (k.length === 1) { startEdit(k); e.preventDefault(); }
  });
  ed.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { endEdit(true, 0, e.shiftKey ? -1 : 1); e.preventDefault(); }
    else if (e.key === 'Tab') { endEdit(true, e.shiftKey ? -1 : 1, 0); e.preventDefault(); }
    else if (e.key === 'Escape') { endEdit(false); e.preventDefault(); }
  });
  ed.addEventListener('blur', () => { if (editing) endEdit(true); });
  fx.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { setVal([[key(sel.c, sel.r), fx.value]]); const to = past(sel.c, sel.r, 0, 1); select(to.c, to.r); sink.focus(); e.preventDefault(); }
    else if (e.key === 'Escape') { fx.value = cells[key(sel.c, sel.r)] || ''; sink.focus(); e.preventDefault(); }
  });
  let dragging = false, resizing = null;
  grid.addEventListener('mousedown', (e) => {
    const rz = e.target.closest('.rz');
    if (rz) { const c = +rz.dataset.c; resizing = { c, x: e.clientX, w: width(c) }; document.body.classList.add('resizing'); e.preventDefault(); return; }
    const cell = e.target.closest('td'), head = e.target.closest('th');
    if (editing) endEdit(true);
    if (cell) { select(cell.cellIndex - 1, cell.parentElement.rowIndex - 1, e.shiftKey); dragging = true; }
    // A column or row header selects the whole column or row.
    else if (head && head.parentElement.parentElement === grid.tHead && head.cellIndex > 0) { const c = head.cellIndex - 1; sel = { c, r: 0 }; anchor = { c, r: rows - 1 }; mark(false); }
    else if (head && head.cellIndex === 0 && head.parentElement.parentElement === grid.tBodies[0]) { const r = head.parentElement.rowIndex - 1; sel = { c: 0, r }; anchor = { c: COLS - 1, r }; mark(false); }
    e.preventDefault();
    sink.focus();
  });
  grid.addEventListener('mouseover', (e) => { const cell = e.target.closest('td'); if (dragging && cell) select(cell.cellIndex - 1, cell.parentElement.rowIndex - 1, true); });
  window.addEventListener('mousemove', (e) => {
    if (!resizing) return;
    widths[colName(resizing.c)] = Math.max(40, Math.min(600, Math.round(resizing.w + e.clientX - resizing.x)));
    sizeColumns();
    mark(false);
  });
  window.addEventListener('mouseup', () => { dragging = false; if (resizing) { resizing = null; document.body.classList.remove('resizing'); queueSave(); } });
  grid.addEventListener('dblclick', (e) => {
    const rz = e.target.closest('.rz');
    if (rz) { delete widths[colName(+rz.dataset.c)]; sizeColumns(); mark(false); queueSave(); return; }
    if (e.target.closest('td')) startEdit(cells[key(sel.c, sel.r)] || '');
  });
  // Copy and paste as tab-separated text (works with other spreadsheets).
  const tsv = () => { const g = range(), out = []; for (let r = g.r0; r <= g.r1; r++) { const row = []; for (let c = g.c0; c <= g.c1; c++) row.push(cells[key(c, r)] || ''); out.push(row.join('\t')); } return out.join('\n'); };
  document.addEventListener('copy', (e) => { if (editing || document.activeElement !== sink) return; e.clipboardData.setData('text/plain', tsv()); e.preventDefault(); });
  document.addEventListener('cut', (e) => { if (editing || document.activeElement !== sink) return; e.clipboardData.setData('text/plain', tsv()); clearRange(); e.preventDefault(); });
  document.addEventListener('paste', (e) => {
    if (editing || document.activeElement !== sink) return;
    const text = e.clipboardData.getData('text/plain');
    if (!text) return;
    const list = [];
    text.replace(/\r/g, '').replace(/\n$/, '').split('\n').forEach((line, dr) => line.split('\t').forEach((v, dc) => {
      const c = sel.c + dc, r = sel.r + dr;
      if (c < COLS && r < MAX_ROWS) list.push([key(c, r), v]);
    }));
    while (Math.max(...list.map(([k]) => parseRef(k).r + 1)) > rows && rows < MAX_ROWS) growRows();
    setVal(list);
    e.preventDefault();
  });
  $('title').addEventListener('input', () => { document.title = $('title').value.trim() || 'untitled sheet'; queueSave(); });
  $('title').addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === 'Escape') { sink.focus(); e.preventDefault(); } });
  window.addEventListener('resize', () => mark(false));
  window.__cellSheet = () => ({ cells, fmt, widths, rows }); // tests

  window.ultraData = (d) => {
    if (d.noid || d.missing) {
      $('sheet').style.display = 'none';
      $('gone').style.display = '';
      $('gone-msg').textContent = d.noid ? 'Cell saves sheets to your ULTRA ID. Create one in settings first.' : "This sheet doesn't exist. It may have been deleted.";
      return;
    }
    if (loaded) return; // the page already holds the newest copy
    cells = { ...d.sheet.cells };
    fmt = { ...(d.sheet.fmt || {}) };
    widths = { ...(d.sheet.widths || {}) };
    rows = Math.max(100, Math.min(MAX_ROWS, d.sheet.rows || 100));
    $('title').value = d.sheet.title || '';
    document.title = d.sheet.title || 'untitled sheet';
    $('owner').textContent = d.me ? '@' + d.me : '';
    build();
    paint();
    select(0, 0);
    loaded = true;
    window.ultraSaved(true);
    requestAnimationFrame(() => document.body.classList.add('ready'));
    if (!d.sheet.title) $('title').focus(); else sink.focus();
  };
})();
