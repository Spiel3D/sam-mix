// Outils communs : état, liaison avec le moteur, éléments d'interface.
export const S = { hist: {}, alarm: {}, cfg: null, dev: [], apps: [], voices: [], types: [], saves: [], blocked: new Set(), asleep: {}, rec: null, undo: false, redo: false, max: [16, 8, 16], view: 'mix', sel: null, tab: 'eq', focus: null, m: { s: {}, b: {}, pl: [], pp: [] }, st: { dev: {}, play: {} }, fft: null, drag: 0, later: false };
export const PALETTE = Array.from({ length: 12 }, (_, i) => i);
export const COLORS = ['#f07f5a', '#ebb84a', '#b9c45a', '#7fc28a', '#5bb8b0', '#6fa8dc', '#a596e6', '#de86b6', '#e8705f', '#d9a27a', '#8fb7c9', '#c9cdd6'];
// Fond, panneau, relief, bord, creux.
export const THEMES = { ardoise: ['Ardoise', '#20242b', '#2a2f38', '#363d48', '#444d5a', '#15181d'], noir: ['Noir', '#0d0e10', '#17191c', '#24272c', '#343840', '#050607'], nuit: ['Nuit', '#141b2d', '#1d2740', '#2a3757', '#3a4a70', '#0c1120'], prune: ['Prune', '#231a2b', '#30243b', '#41314f', '#574469', '#17101d'], foret: ['Forêt', '#18231f', '#22312b', '#30443c', '#42594f', '#0f1714'], cafe: ['Café', '#26201c', '#342c27', '#463b34', '#5c4f46', '#191512'], petrole: ['Pétrole', '#13262b', '#1b343a', '#29474f', '#3a5d66', '#0b181c'] };
/** Marque la place réelle (fenêtre divisée par l'échelle) pour que la mise en page se resserre aussi quand l'affichage est agrandi. */
export function fitSize() { const k = (S.cfg?.settings.scale || 100) / 100, r = document.documentElement; for (const w of [1240, 1180, 1060]) r.classList.toggle('w' + w, innerWidth / k <= w); r.classList.toggle('h700', innerHeight / k <= 700); }
addEventListener('resize', fitSize);
export function applyLook() {
  fitSize();
  const l = S.cfg.settings.look, r = document.documentElement.style, t = THEMES[l.theme] || THEMES.ardoise;
  ['desk', 'panel', 'raise', 'edge', 'well'].forEach((k, i) => r.setProperty('--' + k, t[i + 1])); WELL.c = t[5];
  PALETTE.forEach(i => r.setProperty('--c' + i, l.palette[i] || COLORS[i])); r.setProperty('--sw', l.stripWidth + 'px'); r.setProperty('--z', S.cfg.settings.scale / 100);
  document.body.className = l.hide.map(k => 'no-' + k).join(' ');
}
export const WELL = { c: '#15181d' };
export const hooks = { render() {}, wave() {}, peek() {}, added() {}, trial() {}, net() {}, state() {} };
export const ICON = {
  arrow: '<svg viewBox="0 0 22 10" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M1 5h18M15 1l5 4-5 4"/></svg>',
  tip: '<svg viewBox="0 0 12 12" fill="none" stroke="#1b1e23" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2 6h8M6.5 2.5L10 6l-3.5 3.5"/></svg>',
};

export function h(tag, props, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k === 'html') e.innerHTML = v;
    else if (k === 'style') e.style.cssText += ';' + v;
    else if (k === 'c') e.style.setProperty('--c', `var(--c${v})`);
    else if (k in e && !['list', 'form', 'type', 'width', 'height'].includes(k)) e[k] = v;
    else e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...kids.flat(9).filter(k => k != null && k !== false));
  return e;
}
export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
export const strip = id => S.cfg.strips.find(s => s.id === id);
export const bus = id => S.cfg.buses.find(b => b.id === id);
/** Nœud : une sortie qui renvoie vers d'autres sorties. */
export const node = id => { const b = bus(id); return b?.output.kind === 'node' ? b : null; };
/** Ce d'où part une flèche : une entrée ou un nœud. */
export const from = id => strip(id) || node(id);
export const origins = () => [...S.cfg.strips, ...S.cfg.buses.filter(b => b.output.kind === 'node')];
/** Ce qu'on lit sous le nom d'une sortie. */
export function say(b) {
  const o = b.output, st = S.st.dev[b.id];
  if (!b.on) return 'Éteinte';
  if (o.kind === 'node') { const l = Object.entries(b.sends).filter(([k, v]) => v.on && !v.mute && bus(k)), off = l.filter(([k]) => !bus(k).on).length; return l.length ? `${l.length} sortie${l.length > 1 ? 's' : ''}${off ? `, ${off} éteinte${off > 1 ? 's' : ''}` : ''}` : 'Tire une flèche vers une sortie'; }
  if (S.asleep[b.id]) return 'En veille, clique sur le bouton pour rallumer';
  if (o.kind === 'group' && st?.[1]) return st[1];
  if (o.kind === 'net' && st) return st[0] === 2 ? st[1] || 'Connexion…' : st[0] === 0 ? 'Libre : rien ne s’y dirige' : o.name;
  return o.kind === 'none' ? 'Rien de branché' : o.name || o.id;
}
const PW = '<svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M8 1.800v6M4.300 4.200a5.300 5.300 0 1 0 7.400 0"/></svg>';
/** Bouton marche / arrêt d'une sortie ou d'un nœud. Éteinte, elle garde tous ses réglages et ses flèches. */
export function power(b, text) {
  const z = S.asleep[b.id], on = b.on && !z, isNode = b.output.kind === 'node';
  return h('button', { className: 'pw' + (z ? ' zz' : ''), 'aria-pressed': String(on), 'aria-label': `${on ? 'Éteindre' : 'Allumer'} ${b.name}`, title: z ? z : on ? (isNode ? 'Éteindre : plus rien ne part vers ses sorties' : 'Éteindre. Les réglages et les flèches restent.') : 'Allumer', onclick: e => { e.stopPropagation(); send({ c: 'power', id: b.id, on: !on }); } }, h('span', { html: PW }), text && h('span', {}, z ? 'En veille' : on ? (isNode ? 'Allumé' : 'Allumée') : isNode ? 'Éteint' : 'Éteinte'));
}
export const chan = id => strip(id) || bus(id);
export const voice = id => S.cfg.voices.find(v => v.id === id) || S.voices.find(v => v.id === id);
export const listOf = id => strip(id) ? 'strips' : 'buses';

// ---- liaison ----
let ws, queue = new Map(), raf = 0;
/** Les réglages encore en attente partent d'abord : une commande ne peut pas les doubler. */
export function send(m) { if (queue.size && m.c !== 'set') flush(); if (ws?.readyState === 1) ws.send(JSON.stringify(m)); }
function walk(path) { let v = S.cfg; for (const p of path) { if (v == null) return; v = Array.isArray(v) && typeof p === 'string' ? v.find(e => e.id === p) : v[p]; } return v; }
export const get = walk;
export function put(path, v) { const o = walk(path.slice(0, -1)); if (o) o[path.at(-1)] = v; }
/** Toucher au réglage d'un effet éteint l'allume, pour ce canal seulement. Seul son interrupteur l'éteint. */
function wake([list, id, fx, k, i, j]) {
  if (!['strips', 'buses'].includes(list) || k == null || k === 'on') return;
  const c = chan(id), e = c?.[fx]; if (!e || typeof e !== 'object' || typeof e.on !== 'boolean') return;
  const band = k === 'bands' && j && j !== 'on' && e.bands[i]; if (band && !band.on) set([list, id, 'eq', 'bands', i, 'on'], true);
  if (e.on) return;
  // L'anti-écho ne sert qu'une entrée à la fois.
  if (fx === 'aec') for (const o of S.cfg.strips) if (o.id !== id && o.aec.on) set(['strips', o.id, 'aec', 'on'], false);
  set([list, id, fx, 'on'], true);
  if (id === S.sel) { const m = document.querySelector(`#sel [data-fx="${fx}"]`); m?.classList.add('on'); m?.querySelector('.tg')?.setAttribute('aria-checked', 'true'); }
  S.drag ? S.later = true : setTimeout(refresh);
}
/** Change un réglage tout de suite à l'écran ; l'envoi est regroupé, une fois par image au plus. */
export function set(path, v) {
  wake(path); put(path, v);
  queue.set(JSON.stringify(path), v);
  raf ||= requestAnimationFrame(flush);
}
export function flush() { raf = 0; for (const [p, v] of queue) send({ c: 'set', p: JSON.parse(p), v }); queue.clear(); }

export function connect() {
  const t = new URLSearchParams(location.search).get('t');
  ws = new WebSocket(`ws://${location.host}/ws?t=${t}`);
  ws.onopen = () => { document.getElementById('off').hidden = true; send({ c: 'visible', v: !document.hidden }); if (S.sel) send({ c: 'tap', id: S.sel }); };
  ws.onclose = () => { document.getElementById('off').hidden = false; setTimeout(connect, 1000); };
  ws.onmessage = e => {
    const m = JSON.parse(e.data);
    if (m.t === 'm') { S.m = m; for (const l of [m.s, m.b]) for (const id in l) { const q = S.hist[id] ||= []; if (q.push(l[id]) > 300) q.shift(); } if (m.fft) S.fft = m.fft; watch(); hooks.trial(m); hooks.meters?.(); }
    else if (m.t === 'st') { S.st = m; hooks.status?.(); }
    else if (m.t === 'state') {
      Object.assign(S, { cfg: m.cfg, dev: m.devices, apps: m.apps, voices: m.voices, types: m.types, boot: m.boot, saves: m.saves, rec: m.rec, dim: m.dim, missing: m.missing, asleep: m.asleep || {}, undo: m.undo, redo: m.redo, version: m.version, recFolder: m.recFolder, max: m.max, blocked: new Set(m.blocked.map(b => b.join('>'))) });
      if (!S.sel || !chan(S.sel)) { S.sel = m.cfg.strips[0]?.id ?? m.cfg.buses[0]?.id; send({ c: 'tap', id: S.sel }); }
      hooks.state(); refresh();
    }
    else if (m.t === 'patch') { put(m.p, m.v); if (m.undo) S.undo = true; refresh(); }
    else if (m.t === 'toast') toast(m.text, m.kind);
    else if (m.t === 'wave') hooks.wave(m);
    else if (m.t === 'new') hooks.added(m.ids);
    else if (m.t === 'peek') hooks.peek(m);
    else if (m.t === 'net') hooks.net(m);
  };
}
// L'affichage quitte la mémoire quand la fenêtre est fermée : au retour, on retrouve la même page.
const KEEP = ['view', 'sel', 'tab'];
try { const l = JSON.parse(localStorage.getItem('last') || '{}'); for (const k of KEEP) if (l[k]) S[k] = l[k]; if (['saves', 'keys'].includes(S.view)) S.view = 'settings'; } catch { }
document.addEventListener('visibilitychange', () => { send({ c: 'visible', v: !document.hidden }); try { localStorage.setItem('last', JSON.stringify(Object.fromEntries(KEEP.map(k => [k, S[k]])))); } catch { } });
/** Redessine, sauf pendant un geste : le changement est alors appliqué quand la souris est relâchée. */
export function refresh() { if (S.drag) { S.later = true; return; } hooks.render(); }
export function dragging(on) { S.drag += on ? 1 : -1; if (!S.drag && S.later) { S.later = false; hooks.render(); } }

/** Surveille chaque entrée : arrêtée (débranchée, refusée, plus aucun signal) ou saturée. Résultat dans S.alarm. */
const seen = new Map();
function watch() {
  const now = performance.now(); let any = false;
  for (const s of S.cfg.strips) {
    const k = s.source.kind, key = k + s.source.id, live = k === 'device', d = S.st.dev[s.id], m = S.m.s[s.id]; if (!m) continue;
    let w = seen.get(s.id); if (!w || w.key !== key) seen.set(s.id, w = { key, had: false, last: now, quiet: false, back: 0, clip: -1e9, ok: false });
    const lvl = Math.max(m[0], m[1]); if (lvl > -99) { if (w.quiet) w.back++; w.quiet = false; w.had = true; w.last = now; }
    // Certains micros coupent d'eux-mêmes entre deux phrases : après deux retours, ce silence-là n'alerte plus.
    else if (live && w.had && w.back < 2 && now - w.last > 6000) w.quiet = true;
    if (live && lvl >= -.1) w.clip = now;
    const stop = !['none', 'file', 'sounds', 'gen'].includes(k) && d?.[0] >= 3 ? d[1] || 'Débranché' : w.quiet ? 'Plus aucun son' : '', was = S.alarm[s.id];
    if (!stop) w.ok = false; else if (S.sel === s.id && was?.[0] !== 'stop') w.ok = false;
    if (stop && was?.[0] !== 'stop') toast(`${s.name} s’est arrêté : ${stop.toLowerCase()}`, 'warn');
    any ||= !!stop && !w.ok; S.alarm[s.id] = stop ? ['stop', stop, w.ok] : now - w.clip < 1500 ? ['clip', 'Trop fort, ça sature'] : null;
  }
  if (any !== watch.any) hooks.alarm?.(watch.any = any);
}
/** Vu : le nom reste rouge mais ne clignote plus. */
export const noted = id => { const w = seen.get(id); if (w) w.ok = true; };
/** Montre l'alerte d'une entrée sur sa tranche ou son bloc. */
export function flag(el, id, text) {
  const a = S.alarm[id], c = a ? a[0] + (a[2] ? ' ok' : '') : ''; if (el.flag === c) return; el.flag = c;
  el.classList.remove('stop', 'clip', 'ok'); if (a) el.classList.add(...c.split(' '));
  if (text) { text.was ??= text.textContent; text.textContent = a ? a[1] : text.was; }
}
export function toast(text, kind = 'ok') {
  const e = h('div', { className: kind }, text);
  // Une fenêtre ouverte passe devant tout le reste : les messages vont dedans pour rester lisibles.
  const box = document.getElementById('toasts'), top = document.querySelector('dialog[open]:last-of-type') || document.body; if (box.parentNode !== top) top.append(box); if (kind === 'ok') box.querySelectorAll('.ok').forEach(x => x.remove()); box.append(e);
  setTimeout(() => e.remove(), kind === 'ok' ? 2600 : 8000);
}

// ---- nombres ----
export const num = (v, d = 1) => (Object.is(+v.toFixed(d), -0) ? 0 : v).toFixed(d).replace('.', ',').replace('-', '−');
export const dB = v => v <= -60 ? 'coupé' : `${v > 0 ? '+' : ''}${num(v)}`;
export const hz = v => v >= 1000 ? `${num(v / 1000, v >= 10000 ? 1 : 2)} kHz` : `${num(v, v < 100 ? 1 : 0)} Hz`;
export const ms = v => v >= 1000 ? `${num(v / 1000, 2)} s` : `${num(v, v < 10 ? 1 : 0)} ms`;
export const clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
const NOTES = ['do', 'do♯', 'ré', 'ré♯', 'mi', 'fa', 'fa♯', 'sol', 'sol♯', 'la', 'la♯', 'si'];
export const note = f => { const n = Math.round(69 + 12 * Math.log2(f / 440)); return `${NOTES[((n % 12) + 12) % 12]}${Math.floor(n / 12) - 2}`; };
export function parse(t, unit) {
  let s = t.toLowerCase().replace(',', '.').replace('−', '-').trim(), v = parseFloat(s);
  if (unit === 'db' && /^(coup|muet|off|-?inf|zéro absolu)/.test(s)) return -999;
  if (isNaN(v)) return null;
  if (unit === 'db' && /%/.test(s)) return v > 0 ? 20 * Math.log10(v / 100) : -999;
  if (unit === 'hz' && /k/.test(s)) v *= 1000;
  if (unit === 'ms' && /\ds|\d s/.test(s)) v *= 1000;
  return v;
}

// Course d'un fader de console : large autour de 0 dB, serrée en bas.
const LAW = [[-60, 0], [-40, .13], [-30, .24], [-20, .39], [-10, .58], [0, .79], [12, 1]];
const lerp = (x, a, b) => { if (x <= LAW[0][a]) return LAW[0][b]; for (let i = 1; i < LAW.length; i++) if (x <= LAW[i][a]) { const p = LAW[i - 1], q = LAW[i]; return p[b] + (q[b] - p[b]) * (x - p[a]) / (q[a] - p[a]); } return LAW.at(-1)[b]; };
export const toPos = db => lerp(db, 0, 1), toDb = p => lerp(p, 1, 0);

// ---- gestes ----
/** Après un glisser, le clic qui suit ne doit rien ouvrir. S'il n'y en a pas, rien n'est retenu. */
export function eatClick() { const f = e => { e.stopPropagation(); e.preventDefault(); }; addEventListener('click', f, { capture: true, once: true }); setTimeout(() => removeEventListener('click', f, true), 60); }
export function gesture(el, start, move, end) {
  el.addEventListener('pointerdown', e => {
    if (e.button || start(e) === false) return;
    e.preventDefault(); el.setPointerCapture(e.pointerId); dragging(true); el.focus?.({ preventScroll: true });
    const mv = x => move(x), up = x => { el.removeEventListener('pointermove', mv); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); flush(); end?.(x); dragging(false); };
    el.addEventListener('pointermove', mv); el.addEventListener('pointerup', up); el.addEventListener('pointercancel', up);
  });
}

/** Remplace un nombre par une case où taper. Flèches haut et bas : un cran. « ++3 » ou « --3 » : ajoute ou enlève. */
export function typeIn(out, near, o) {
  if (document.querySelector('.typing')) return;
  const i = h('input', { type: 'text', className: 'typing', value: o.fmt(o.val()), 'aria-label': o.label }), float = !out?.offsetParent;
  let done = false; const read = () => { const t = i.value.trim().replaceAll('−', '-'), m = /^(\+\+|--)/.test(t); const v = parse(m ? t.slice(1) : t, o.unit); return v == null ? null : m ? o.val() + v : v; };
  const end = ok => { if (done) return; done = true; const v = ok ? read() : null; float ? i.remove() : i.replaceWith(out); dragging(false); if (v != null) { o.apply(v); flush(); } };
  dragging(true);
  if (float) { const r = near.getBoundingClientRect(); i.classList.add('float'); i.style.left = r.left + r.width / 2 + 'px'; i.style.top = r.top + r.height / 2 + 'px'; document.body.append(i); } else out.replaceWith(i);
  i.focus(); i.select(); i.addEventListener('blur', () => end(true));
  i.addEventListener('keydown', e => { e.stopPropagation(); const d = { ArrowUp: 1, ArrowDown: -1 }[e.key];
    if (e.key === 'Enter') { e.preventDefault(); end(true); } else if (e.key === 'Escape') { e.preventDefault(); end(false); } else if (d) { e.preventDefault(); const v = parse(i.value, o.unit); if (v != null && v > -900) i.value = num(v + d * (e.shiftKey ? .1 : 1)); } });
}
let kept = null;
/** Mêmes gestes sur tous les réglages : double-clic pour taper, Ctrl + clic pour remettre d'origine, clic droit pour le menu. */
export function tune(el, out, o) {
  const type = () => typeIn(out, el, o), back = () => { o.apply(o.def); flush(); }; let before = 0, t = 0;
  el.addEventListener('pointerdown', e => { if (e.button) return; if (e.ctrlKey) { e.preventDefault(); e.stopImmediatePropagation(); return back(); } if (e.timeStamp - t > 450) before = o.val(); t = e.timeStamp; });
  // Le premier clic a pu bouger le fader : on revient au volume d'avant.
  el.addEventListener('dblclick', e => { if (e.ctrlKey) return; e.stopPropagation(); if (o.val() !== before) o.apply(before); type(); });
  const ctx = e => { e.preventDefault(); e.stopPropagation(); if (el.closest('.menu')) return type(); menu({ x: e.clientX, y: e.clientY }, [['Taper une valeur', type], [`Remettre à ${o.fmt(o.def)}`, back], ['Copier la valeur', () => { kept = o.val(); toast(o.fmt(kept) + ' copié'); }], kept != null && [`Coller ${num(kept)}`, () => { o.apply(kept); flush(); }], ...(o.more || [])]); };
  el.addEventListener('contextmenu', ctx); if (out) { out.addEventListener('contextmenu', ctx); out.addEventListener('click', type); }
  return type;
}

/** Bouton rotatif. o : { min, max, def, fmt, unit, log, step, small } */
export function knob(label, path, o, live) {
  const A = 135, R = 21, C = 27;
  const toN = v => o.log ? Math.log(v / o.min) / Math.log(o.max / o.min) : (v - o.min) / (o.max - o.min);
  const toV = n => o.log ? o.min * (o.max / o.min) ** n : o.min + (o.max - o.min) * n;
  const pt = (a, r) => { const t = (a - 90) * Math.PI / 180; return `${C + r * Math.cos(t)} ${C + r * Math.sin(t)}`; };
  const arc = (a, b) => `M${pt(Math.min(a, b), R)}A${R} ${R} 0 ${Math.abs(b - a) > 180 ? 1 : 0} 1 ${pt(Math.max(a, b), R)}`;
  const zero = !o.log && o.min < 0 && o.max > 0 ? toN(0) : 0;
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  const out = h('output', { title: 'Clique pour taper une valeur' });
  const box = h('div', { className: 'knob' + (o.small ? ' small' : '') }, h('span', {}, label), svg, out);
  svg.setAttribute('viewBox', '0 0 54 54'); svg.setAttribute('tabindex', 0); svg.setAttribute('role', 'slider'); svg.setAttribute('aria-label', label); svg.dataset.k = path.join('/');
  const val = () => get(path) ?? o.def;
  const draw = () => {
    const v = val(), n = clamp(toN(v), 0, 1), a = -A + n * 2 * A, z = -A + zero * 2 * A;
    svg.innerHTML = `<path d="${arc(-A, A)}" fill="none" stroke="var(--well)" stroke-width="5" stroke-linecap="round"/>${Math.abs(a - z) > 1 ? `<path d="${arc(z, a)}" fill="none" stroke="var(--c)" stroke-width="5" stroke-linecap="round"/>` : ''}<circle cx="27" cy="27" r="15" fill="var(--cap)"/><path d="M13.2 21.2A15 15 0 0 1 40.8 21.2" fill="none" stroke="#ffffff2b" stroke-width="1.2"/><path d="M${pt(a, 7)}L${pt(a, 13)}" stroke="var(--ink)" stroke-width="2.8" stroke-linecap="round"/>`;
    out.textContent = o.fmt(v); svg.setAttribute('aria-valuenow', v); svg.setAttribute('aria-valuetext', o.fmt(v)); svg.setAttribute('aria-valuemin', o.min); svg.setAttribute('aria-valuemax', o.max);
  };
  const apply = v => { const st = o.step || (o.log ? 0 : .1); v = clamp(st ? Math.round(v / st) * st : v, o.min, o.max); set(path, +v.toPrecision(6)); draw(); live?.(v); };
  tune(svg, out, { val, apply, def: o.def, fmt: o.fmt, unit: o.unit, label });
  let y0, n0;
  gesture(svg, e => { y0 = e.clientY; n0 = toN(val()); }, e => { const k = e.shiftKey ? 900 : 170; n0 = clamp(n0 + (y0 - e.clientY) / k, 0, 1); y0 = e.clientY; apply(toV(n0)); });
  const nudge = (d, fine) => apply(toV(clamp(toN(val()) + d * (fine ? .002 : .02), 0, 1)));
  svg.addEventListener('wheel', e => { e.preventDefault(); nudge(-Math.sign(e.deltaY), e.shiftKey); }, { passive: false });
  svg.addEventListener('keydown', e => { const d = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 5, PageDown: -5 }[e.key]; if (d) { e.preventDefault(); nudge(d, e.shiftKey); } else if (e.key === 'Home') apply(o.def); });
  draw(); box.draw = draw;
  return box;
}
export const K = {
  db: (min, max, def = 0) => ({ min, max, def, unit: 'db', fmt: v => `${v > 0 && min < 0 && max > 0 ? '+' : ''}${num(v)} dB` }),
  pct: (def, max = 100) => ({ min: 0, max, def, step: 1, fmt: v => `${num(v, 0)} %` }),
  ms: (min, max, def) => ({ min, max, def, log: min > 0, step: min > 0 ? 0 : 1, unit: 'ms', fmt: ms }),
  hz: (min, max, def) => ({ min, max, def, log: true, unit: 'hz', fmt: hz }),
};

export function press(label, on, fn, props = {}) { return h('button', { ...props, 'aria-pressed': String(!!on), onclick: fn }, label); }
export function check(label, path, fn) { const i = h('input', { type: 'checkbox', checked: get(path) }); i.dataset.k = path.join('/'); i.onchange = () => { set(path, i.checked); fn?.(i.checked); }; return h('label', { className: 'check' }, i, label); }
export function choose(opts, val, fn, props = {}) { const s = h('select', { ...props, onchange: e => fn(e.target.value) }, opts.map(o => o.items ? h('optgroup', { label: o.label }, o.items.map(x => h('option', { value: x[0] }, x[1]))) : h('option', { value: o[0] }, o[1]))); s.value = val; return s; }
export function field(label, el) { return h('label', { className: 'field' }, h('span', {}, label), el); }

/** Menu contextuel : [libellé, action, classe] ou un élément. */
export function menu(at, items) {
  document.querySelector('.menu')?.close();
  const r = at.getBoundingClientRect ? at.getBoundingClientRect() : { left: at.x, bottom: at.y, top: at.y };
  const m = h('div', { className: 'menu', role: 'menu' }, items.filter(Boolean).map(i => i instanceof Node ? i : h('button', { role: 'menuitem', className: i[2] || '', onclick: () => { m.close(); i[1](); } }, i[0])));
  const out = e => { if (!m.contains(e.target)) m.close(); }, esc = e => { if (e.key === 'Escape') { m.close(); at.focus?.(); } };
  m.close = () => { m.remove(); removeEventListener('pointerdown', out, true); removeEventListener('keydown', esc, true); };
  document.body.append(m);
  const b = m.getBoundingClientRect();
  m.style.left = clamp(r.left, 8, innerWidth - b.width - 8) + 'px';
  m.style.top = (r.bottom + b.height + 8 > innerHeight ? Math.max(8, r.top - b.height - 4) : r.bottom + 4) + 'px';
  setTimeout(() => addEventListener('pointerdown', out, true)); addEventListener('keydown', esc, true);
  m.querySelector('button')?.focus({ preventScroll: true });
  return m;
}
export function dialog(title, body, foot) {
  const d = h('dialog', { 'aria-label': title, onclose: () => { const t = d.querySelector('#toasts'); if (t) document.body.append(t); d.remove(); dragging(false); } }, h('h2', {}, title), h('div', { style: 'margin-top:14px' }, body), foot && h('div', { className: 'foot' }, foot(() => d.close())));
  document.body.append(d); dragging(true); d.showModal(); return d;
}
export function ask(title, label, value, ok, fn) {
  const i = h('input', { type: 'text', value, maxLength: 60, style: 'width:360px;max-width:100%' });
  const go = c => { if (i.value.trim()) { c(); fn(i.value.trim()); } };
  const d = dialog(title, field(label, i), c => [h('button', { onclick: c }, 'Annuler'), h('button', { className: 'main', onclick: () => go(c) }, ok)]);
  i.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); go(() => d.close()); } }); i.select();
}
export function confirm(title, text, ok, fn) { dialog(title, h('p', { className: 'dim', style: 'max-width:46ch' }, text), c => [h('button', { onclick: c }, 'Annuler'), h('button', { className: 'main', onclick: () => { c(); fn(); } }, ok)]); }
export function canvas(el) { const r = el.getBoundingClientRect(), d = devicePixelRatio || 1, w = Math.round(r.width * d), t = Math.round(r.height * d); if (el.width !== w || el.height !== t) { el.width = w; el.height = t; } const x = el.getContext('2d'); x.setTransform(d, 0, 0, d, 0, 0); return [x, r.width, r.height]; }
export const color = i => getComputedStyle(document.documentElement).getPropertyValue(`--c${i}`).trim();
