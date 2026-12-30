// Barre du haut, mixeur, rendu général.
import { WELL, tune, flush, PALETTE, applyLook, S, hooks, h, send, set, get, strip, bus, chan, listOf, connect, refresh, press, menu, ask, confirm, toast, canvas, color, clamp, toPos, toDb, dB, num, clock, gesture, dragging, ICON, flag, noted } from './core.js';
import { thumb } from './eq.js';
import { node, say, power } from './core.js';
import { linkMenu, link, linked, patchView } from './links.js';
import { pickSource, pickOutput } from './add.js';
import { selected, guide, fxPage, helpBox, stray, doubled, fixDouble, captured, fixCapture } from './panels.js';
import { settingsPage, chapter } from './pages.js';
import { soundsPage } from './sounds.js';
import { edge, sizeOf, keepSize, folded, fold, shrink } from './layout.js';

const view = document.getElementById('view'), top = document.getElementById('top');
const VIEWS = { mix: 'Mixeur', patch: 'Branchements', sounds: 'Sons', fx: 'Effets actifs', settings: 'Réglages' };
let ticks = [], copied = null, guided = false, calm = false;

const TOP = {
  mix: 'M4 2v14M9 2v14M14 2v14M2 11h4M7 5h4M12 9h4', patch: 'M1.500 4.500h4v4h-4zM12.500 9.500h4v4h-4zM5.500 6.500h2.500c2.500 0 2 5 4.500 5', sounds: 'M2 2h6v6H2zM10 2h6v6h-6zM2 10h6v6H2zM11.500 10.500l4 2.500-4 2.500z', fx: 'M9 1.500l1.700 4.800 4.800 1.700-4.800 1.700L9 14.500 7.300 9.700 2.500 8l4.800-1.700zM14.500 12.500v4M12.500 14.500h4', settings: 'M9 11.8a2.800 2.800 0 1 0 0-5.600 2.800 2.800 0 0 0 0 5.600zM9 1.500v2.300M9 14.200v2.300M1.500 9h2.300M14.200 9h2.300M3.700 3.700l1.600 1.600M12.700 12.700l1.600 1.600M3.700 14.300l1.600-1.600M12.700 5.300l1.600-1.600',
  undo: 'M6 3L2.500 6.500 6 10M3 6.500h7.500a4 4 0 0 1 0 8H7', redo: 'M12 3l3.500 3.500L12 10M15 6.500H7.500a4 4 0 0 0 0 8H11', dim: 'M2 7v4h3l4 3.500v-11L5 7zM12.500 7.500L15 10l2.500-2.500M15 3.500V10',
}, pic = k => h('span', { style: 'display:grid', html: `<svg viewBox="0 0 18 18" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="${TOP[k]}"/></svg>` });
function bar() {
  const rec = S.rec;
  top.replaceChildren(h('img', { src: '/logo.svg', alt: 'Sam Mix', className: 'logo' }), h('nav', { 'aria-label': 'Vues' }, Object.entries(VIEWS).map(([k, n]) => h('button', { 'aria-current': S.view === k ? 'page' : null, 'data-view': k, onclick: () => { S.view = k; render(); } }, pic(k), n))),
    h('div', { className: 'duo2' }, h('button', { disabled: !S.undo, title: 'Annuler (Ctrl + Z)', 'aria-label': 'Annuler', onclick: () => send({ c: 'undo' }) }, pic('undo')), h('button', { disabled: !S.redo, title: 'Rétablir (Ctrl + Y)', 'aria-label': 'Rétablir', onclick: () => send({ c: 'redo' }) }, pic('redo'))),
    h('button', { className: 'dimb', 'aria-pressed': String(!!S.dim), title: 'Baisse tout ce que tu entends d’un coup. Reclique pour revenir.', onclick: () => send({ c: 'dim' }) }, pic('dim'), S.dim ? 'Tout est baissé' : 'Baisser tout'),
    h('button', { className: 'rec' + (rec ? ' live' : ''), title: rec ? 'Arrêter' : 'Enregistrer une sortie', onclick: e => rec ? send({ c: 'recStop' }) : S.cfg.buses.length === 1 ? send({ c: 'recStart', bus: S.cfg.buses[0].id }) : menu(e.currentTarget, S.cfg.buses.map(b => ['Enregistrer ' + b.name, () => send({ c: 'recStart', bus: b.id })])) }, h('i'), h('span', { id: 'rect' }, rec ? clock(S.st.rec || 0) : 'Enregistrer')));
}

const select = id => { if (S.sel !== id) { S.sel = id; S.fft = null; send({ c: 'tap', id }); render(); } };

const faders = new Map(), group = new Set(), locked = id => S.cfg.settings.look.locked.includes(id);
const many = l => { flush(); if (l.length) send({ c: 'many', set: l }); }, pathOf = (id, k) => [listOf(id), id, k];
const LOCK = '<svg viewBox="0 0 12 14" width="11" height="13" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="1.5" y="6" width="9" height="7" rx="1.5" fill="currentColor"/><path d="M3.5 6V4a2.5 2.5 0 0 1 5 0v2"/></svg>', CHAIN = '<svg viewBox="0 0 16 10" width="16" height="10" fill="none" stroke="currentColor" stroke-width="2"><rect x="1" y="1.5" width="8" height="7" rx="3.5"/><rect x="7" y="1.5" width="8" height="7" rx="3.5"/></svg>';
/** Lie des volumes : ils bougent ensemble en gardant leurs écarts. */
function tie(id) { group.has(id) ? group.delete(id) : group.add(id); toast(group.size > 1 ? `${group.size} volumes liés. Échap pour les délier.` : group.size ? 'Ctrl + clic sur un autre titre pour lier les deux volumes' : 'Volumes déliés'); render(); }
const lock = id => { const p = ['settings', 'look', 'locked'], l = get(p); set(p, l.includes(id) ? l.filter(x => x !== id) : [...l, id]); render(); };
function mute(c, alone) {
  if (alone) { const o = (strip(c.id) ? S.cfg.strips : S.cfg.buses).filter(x => x.id !== c.id), v = !o.every(x => x.mute); return many([...o.map(x => [pathOf(x.id, 'mute'), v]), [pathOf(c.id, 'mute'), false]]); }
  const ids = group.has(c.id) ? [...group].filter(chan) : [c.id]; many(ids.map(i => [pathOf(i, 'mute'), !c.mute]));
}
function solo(c, alone) { if (!strip(c.id)) return; many(alone ? S.cfg.strips.map(s => [pathOf(s.id, 'solo'), s.id === c.id]) : [[pathOf(c.id, 'solo'), !c.solo]]); }
function fader(c, base) {
  const f = h('div', { className: 'fader', tabIndex: 0, role: 'slider', 'aria-label': 'Volume de ' + c.name, 'aria-valuemin': -60, 'aria-valuemax': 12, 'data-k': base.join('/') + '/fader', title: 'Double-clic : taper le volume. Ctrl + clic : 0 dB. Maj : réglage fin. Clic droit : menu.' }, [12, 6, 0, -6, -12, -24, -40].map(d => h('span', { className: 'scale', style: `top:calc(11px + (100% - 22px) * ${1 - toPos(d)})` }, d > 0 ? '+' + d : d === 0 ? '0' : '−' + -d)), h('div', { className: 'cap' }));
  const cap = f.lastChild, out = h('output'), val = () => get([...base, 'fader']);
  const draw = () => { const v = val(); cap.style.top = `calc(11px + (100% - 22px) * ${1 - toPos(v)})`; out.textContent = dB(v); f.setAttribute('aria-valuenow', v); f.setAttribute('aria-valuetext', dB(v)); };
  const put = v => { set([...base, 'fader'], +clamp(v, -60, 12).toFixed(1)); draw(); };
  const go = (v, snap) => {
    if (locked(c.id)) return; v = clamp(v, -60, 12); if (snap && Math.abs(v) < .25) v = 0; const d = v - val(); put(v);
    if (group.has(c.id)) for (const i of group) if (i !== c.id && !locked(i)) { const o = faders.get(i); o?.put(o.val() + d); }
  };
  const step = (d, fine) => go(val() + d * (fine ? .1 : S.cfg.settings.look.wheel)), type = tune(f, out, { val, apply: v => go(v), def: 0, fmt: dB, unit: 'db', label: 'Volume de ' + c.name });
  out.title = 'Clique pour taper le volume'; faders.set(c.id, { val, put, go, step, type });
  let y, p;
  gesture(f, e => { y = e.clientY; p = toPos(val()); const r = f.getBoundingClientRect(), at = 1 - (e.clientY - r.top - 11) / (r.height - 22); if (Math.abs(at - p) > .12) { p = clamp(at, 0, 1); go(toDb(p), true); } }, e => { p = clamp(p + (y - e.clientY) / (f.clientHeight - 22) / (e.shiftKey ? 6 : 1), 0, 1); y = e.clientY; go(toDb(p), true); });
  for (const e of [f, out]) e.addEventListener('wheel', w => { w.preventDefault(); step(-Math.sign(w.deltaY || w.deltaX), w.shiftKey); }, { passive: false });
  f.addEventListener('keydown', e => { const d = { ArrowUp: 1, ArrowDown: -1, PageUp: 6, PageDown: -6 }[e.key]; if (d) { e.preventDefault(); step(d, e.shiftKey); } });
  draw(); f.out = out; return f;
}

const MET = [[-60, '#5fae72'], [-18, '#7fc28a'], [-12, '#ebb84a'], [-3, '#e5534b'], [12, '#e5534b']];
const peaks = new Map(), tops = new Map();
function meter(cv, l, r, gr, key, out) {
  const m = Math.max(l, r); if (m > (tops.get(key) ?? -99)) tops.set(key, m);
  const [x, w, t] = canvas(cv); if (!w) return;
  let g = cv.grad; if (!g || cv.gh !== t) { g = cv.grad = x.createLinearGradient(0, t, 0, 0); cv.gh = t; for (const [d, c] of MET) g.addColorStop(toPos(d), c); }
  x.fillStyle = WELL.c; x.fillRect(0, 0, w, t);
  const bw = Math.max(5, Math.min(26, (w - (gr == null ? 1 : 8)) / 2)); [l, r].forEach((v, i) => {
    const X = 1 + i * (bw + 1), H = toPos(v) * t; x.fillStyle = g; x.fillRect(X, t - H, bw, H);
    const k = key + i, p = peaks.get(k) || [-60, 0], now = performance.now(); if (v >= p[0]) { p[0] = v; p[1] = now; } else if (now - p[1] > 1200) p[0] -= .8; peaks.set(k, p);
    if (p[0] > -58) { x.fillStyle = p[0] >= -.1 ? '#e5534b' : '#ffffffb0'; x.fillRect(X, t - toPos(p[0]) * t, bw, 1.5); }
  });
  // Une sortie qui a touché 0 dB garde son voyant rouge jusqu'à ce qu'on clique.
  if (out && tops.get(key) >= -.05) { x.fillStyle = '#e5534b'; x.fillRect(1, 0, bw * 2 + 1, 6); }
  if (gr > .2) { x.fillStyle = '#ebb84a'; x.fillRect(w - 5, 0, 4, Math.min(t, gr / 30 * t)); }
}

/** Tire une tranche par son titre pour la ranger ailleurs. Une barre claire montre où elle va tomber. */
function slide(e, el, c, isBus) {
  if (e.button || e.target.closest('button:not(.tag)')) return;
  const box = el.parentNode, x0 = e.clientX, tag = e.currentTarget, list = [...box.querySelectorAll('.ch')], from = list.indexOf(el), slot = h('div', { className: 'slot' }); let to = from, on = false, timer = 0, last = e;
  const spot = () => { const others = list.filter(n => n !== el); let i = others.findIndex(n => { const r = n.getBoundingClientRect(); return last.clientX < r.left + r.width / 2; }); if (i < 0) i = others.length; to = i; (others[i] ? others[i].before(slot) : others.at(-1)?.after(slot)); };
  // Près d'un bord, la rangée défile toute seule.
  const roll = () => { const r = box.getBoundingClientRect(), d = last.clientX < r.left + 40 ? -12 : last.clientX > r.right - 40 ? 12 : 0; if (d) { box.scrollLeft += d; spot(); } };
  const mv = m => { last = m; if (!on && Math.abs(m.clientX - x0) < 7) return; if (!on) { on = true; tag.setPointerCapture(e.pointerId); dragging(true); el.classList.add('lift'); timer = setInterval(roll, 30); } el.style.transform = `translateX(${m.clientX - x0}px)`; spot(); };
  const up = m => { removeEventListener('pointermove', mv); removeEventListener('pointerup', up); removeEventListener('pointercancel', up); if (!on) return; clearInterval(timer); slot.remove(); el.classList.remove('lift'); el.style.transform = ''; if (m.type === 'pointerup' && to !== from) { S.sel = c.id; send({ c: 'move', id: c.id, to }); } dragging(false); };
  addEventListener('pointermove', mv); addEventListener('pointerup', up); addEventListener('pointercancel', up);
}
/** Tranche réduite : une barre fine avec le niveau et la coupure. */
function thin(c, isBus) {
  const m = h('canvas'), el = h('article', { className: 'ch thin' + (S.sel === c.id ? ' on' : ''), c: c.color, 'data-bus': isBus ? c.id : null, 'aria-label': c.name }, h('button', { className: 'tag', title: `Agrandir ${c.name}`, onpointerdown: e => slide(e, el, c, isBus), onclick: () => fold('s:' + c.id, false) }, h('b', {}, c.name)), m, press('M', c.mute, e => mute(c, e.ctrlKey), { className: 'mute', title: c.mute ? 'Rétablir' : 'Couper', 'aria-label': 'Couper ' + c.name }));
  ticks.push(() => { const v = (isBus ? S.m.b : S.m.s)[c.id]; if (v) isBus ? meter(m, v[0], v[1], 0, c.id, true) : meter(m, v[2], v[3], 0, c.id); if (!isBus) flag(el, c.id); });
  return el;
}
/** Bord entre deux tranches : le tirer change la largeur de la tranche voisine. Avec Maj, de toutes. */
function side(c, isBus) {
  const k = 's:' + c.id, dir = isBus ? -1 : 1;
  return edge({ className: 'col', title: `Tire pour changer la largeur de ${c.name}. Maj : toutes les tranches. Double-clic : largeur normale.`, 'aria-label': 'Largeur de ' + c.name },
    () => document.querySelector(`.ch[data-id="${c.id}"]`)?.offsetWidth || 112,
    (x, _, w, e) => { const v = clamp(w + x * dir, 68, 520); (e.shiftKey ? [...document.querySelectorAll('.ch[data-id]')] : [document.querySelector(`.ch[data-id="${c.id}"]`)]).forEach(n => { if (n) { n.style.width = v + 'px'; n.wide = v; } }); },
    () => keepSize(Object.fromEntries([...document.querySelectorAll('.ch[data-id]')].filter(n => n.wide).map(n => ['s:' + n.dataset.id, [n.wide, 0]]))), () => { keepSize({ [k]: null }); render(); });
}
function channel(c, isBus) {
  if (folded('s:' + c.id)) return thin(c, isBus);
  const base = [isBus ? 'buses' : 'strips', c.id], io = isBus ? c.output : c.source, col = color(c.color);
  const act = (l, on, fn, cls, tip) => press(l, on, e => fn(c, e.ctrlKey), { className: cls, title: tip });
  const move = d => { const l = isBus ? S.cfg.buses : S.cfg.strips; send({ c: 'move', id: c.id, to: clamp(l.indexOf(c) + d, 0, l.length - 1) }); };
  const more = e => { e.stopPropagation(); const m = menu(e.currentTarget, [
    h('div', { className: 'pal' }, PALETTE.map(i => h('button', { c: i, 'aria-label': 'Couleur ' + (i + 1), onclick: () => { m.close(); set([...base, 'color'], i); render(); } }))),
    ['Renommer', () => rename()], ['Réduire', () => fold('s:' + c.id)], ['Déplacer à gauche', () => move(-1)], ['Déplacer à droite', () => move(1)], !isBus && ['Dupliquer', () => send({ c: 'duplicate', id: c.id })],
    isBus && !knot && ['Jouer un bip dedans', () => send({ c: 'tone', id: c.id })], ['Couper tous les autres', () => mute(c, true)], [group.has(c.id) ? 'Délier ce volume' : 'Lier ce volume à d’autres', () => tie(c.id)], [locked(c.id) ? 'Déverrouiller le volume' : 'Verrouiller le volume', () => lock(c.id)],
    ['Copier les traitements', () => copyFx(c)], copied && copied.isBus === isBus && ['Coller les traitements', () => send({ c: 'merge', id: c.id, v: copied.fx })],
    ['Supprimer', () => send({ c: 'remove', id: c.id }), 'danger']]); };
  const rename = () => ask('Renommer', 'Nom', c.name, 'Renommer', n => { set([...base, 'name'], n); render(); });
  const mini = h('canvas', { className: 'mini', title: 'Ouvrir l’égaliseur', onclick: () => { S.tab = 'eq'; S.sel === c.id ? render() : select(c.id); } });
  const f = fader(c, base), m = h('canvas', { onpointerenter: () => { const t = tops.get(c.id) ?? -99; m.title = `Plus fort atteint : ${dB(t)}${t > -60 ? ' dB' : ''}. Clique pour remettre à zéro.`; }, onclick: () => tops.delete(c.id) }), lufs = isBus ? h('span', { className: 'dim', title: 'Volume perçu sur 3 secondes (LUFS)' }) : h('button', { className: 'low', hidden: true, title: 'Baisse auto en cours. Clique pour la régler.', onclick: () => { S.sel = c.id; S.focus = 'duck'; send({ c: 'tap', id: c.id }); render(); } });
  const knot = isBus && node(c.id);
  const what = isBus ? say(c) : io.kind === 'none' ? 'Brancher…' : io.kind === 'file' ? io.name || 'Choisir un fichier' : io.name || io.id;
  const src = h('div', { className: 'track' }, io.kind === 'file' && io.id && h('button', { id: 'pl-' + c.id, 'aria-label': 'Lecture / pause', onclick: () => send({ c: 'play', id: c.id, do: 'toggle' }) }, '▶'),
    h('button', { className: 'src grow', title: what, onclick: () => knot ? (S.sel = c.id, S.tab = 'route', send({ c: 'tap', id: c.id }), render()) : io.kind === 'file' ? send({ c: 'pickFile', id: c.id }) : io.kind === 'sounds' ? (S.view = 'sounds', render()) : isBus ? pickOutput(v => set([...base, 'output'], v)) : pickSource(v => set([...base, 'source'], v)) }, !knot && h('i', { className: 'dot', 'data-dot': c.id }), h('span', { className: 'cut', 'data-say': isBus ? c.id : null }, what)));
  const outs = S.cfg.buses.filter(b => !isBus || !node(b.id));
  const sends = () => h('div', { className: 'sends' + (outs.length < 4 ? ' one' : '') }, outs.map(b => { const bad = S.blocked.has(c.id + '>' + b.id), off = !b.on || S.asleep[b.id]; return press(b.name, linked(c, b) && !bad, () => link(c.id, b.id, !linked(c, b)), { oncontextmenu: e => { e.preventDefault(); e.stopPropagation(); linkMenu(e.currentTarget, c.id); }, c: b.color, className: 'cut' + (bad ? ' bad' : '') + (off ? ' slept' : ''), title: bad ? 'Impossible : larsen' : `${c.name} → ${b.name}${off ? ' (éteinte)' : ''}. Clic droit : niveaux.` }); }));
  const route = !isBus ? sends() : knot ? h('div', { className: 'knotr' }, power(c, true), sends()) : h('div', { className: 'pair onoff' }, power(c), press('Écoute', c.listen, () => { set([...base, 'listen'], !c.listen); render(); }, { className: 'ear', title: 'Le Solo ne change que les sorties d’écoute' }));
  const el = h('article', { className: 'ch' + (S.sel === c.id ? ' on' : '') + (group.has(c.id) ? ' tied' : '') + (locked(c.id) ? ' locked' : '') + (isBus && (!c.on || S.asleep[c.id]) ? ' slept' : ''), c: c.color, 'data-id': c.id, style: sizeOf('s:' + c.id) ? `width:${sizeOf('s:' + c.id)[0]}px` : '', 'data-bus': isBus ? c.id : null, 'aria-label': c.name },
    h('div', { className: 'tag', onclick: e => { noted(c.id); e.ctrlKey ? tie(c.id) : select(c.id); }, ondblclick: e => { if (!e.ctrlKey && !e.target.closest('button')) shrink('s:' + c.id); }, title: 'Tire pour déplacer. Double-clic : réduire. Clic droit : renommer et autres. Ctrl + clic : lier les volumes.', oncontextmenu: e => { e.preventDefault(); more({ stopPropagation() { }, currentTarget: { getBoundingClientRect: () => ({ left: e.clientX, bottom: e.clientY, top: e.clientY }) } }); }, onpointerdown: e => slide(e, el, c, isBus) }, h('b', { className: 'cut grow' }, c.name), group.has(c.id) && h('span', { html: CHAIN, title: 'Volume lié' }), locked(c.id) && h('span', { html: LOCK, title: 'Volume verrouillé' }), h('button', { 'aria-label': 'Menu de ' + c.name, onclick: more }, '⋯')),
    src, mini, route, h('div', { className: 'run' }, f, m), h('div', { className: 'val' }, f.out, lufs),
    h('div', { className: 'pair' }, act('Muet', c.mute, mute, 'mute', 'Couper. Ctrl + clic : couper tous les autres.'), isBus ? h('button', { onclick: () => S.rec?.bus === c.id ? send({ c: 'recStop' }) : send({ c: 'recStart', bus: c.id }), className: 'mute', 'aria-pressed': String(S.rec?.bus === c.id), title: 'Enregistrer cette sortie' }, 'Enreg.') : act('Solo', c.solo, solo, 'solo', 'N’écouter que ce canal. Ctrl + clic : enlever les autres solos.')));
  el.addEventListener('pointerdown', () => { if (S.sel !== c.id) { S.sel = c.id; S.fft = null; send({ c: 'tap', id: c.id }); document.querySelectorAll('.ch.on').forEach(x => x.classList.remove('on')); el.classList.add('on'); setTimeout(hooks.panel); } }, { passive: true });
  requestAnimationFrame(() => thumb(mini, c.eq, col));
  ticks.push(() => {
    const v = (isBus ? S.m.b : S.m.s)[c.id]; if (!v) return; if (!isBus) flag(el, c.id, src.querySelector('.src .cut'));
    if (isBus) { meter(m, v[0], v[1], Math.max(v[2], v[3]), c.id, true); lufs.textContent = v[4] > -60 ? num(v[4], 0) : ''; } else { meter(m, v[2], v[3], v[4] + v[5], c.id); const d = v[7] > .5; if (lufs.hidden === d) lufs.hidden = !d; if (d) lufs.textContent = '▼' + num(v[7], 0); }
  });
  el.mini = () => thumb(mini, c.eq, col);
  return el;
}

function copyFx(c) { const { id, name, color, source, output, sends, fader, mute, solo, pos, ...fx } = structuredClone(c); copied = { isBus: !strip(c.id), fx }; toast('Traitements copiés'); }
function mixer() {
  const panel = selected(); ticks.push(() => document.getElementById('sel')?.tick?.());
  // Barre à tirer entre les effets et les faders : chacun choisit la place qu'il donne à l'un ou à l'autre.
  const bar = h('div', { id: 'split', role: 'separator', tabIndex: 0, 'aria-orientation': 'horizontal', 'aria-label': 'Hauteur des effets', title: 'Tire pour agrandir. Double-clic : taille normale.' });
  const root = h('div', { id: 'mix', style: `--split:${S.cfg.settings.split}%` }), size = v => { v = clamp(v, 25, 80); root.style.setProperty('--split', v + '%'); S.cfg.settings.split = v; };
  gesture(bar, () => { }, e => { const r = root.getBoundingClientRect(); size((e.clientY - r.top) / r.height * 100); }, () => set(['settings', 'split'], +S.cfg.settings.split.toFixed(1)));
  bar.addEventListener('dblclick', () => { size(54); set(['settings', 'split'], 54); });
  bar.addEventListener('keydown', e => { const d = { ArrowUp: -3, ArrowDown: 3 }[e.key]; if (d) { e.preventDefault(); size(S.cfg.settings.split + d); set(['settings', 'split'], S.cfg.settings.split); } });
  let outs; const mid = edge({ className: 'col mid', title: 'Tire pour partager la place entre tes entrées et tes sorties. Double-clic : automatique.', 'aria-label': 'Place des sorties' }, () => outs.offsetWidth, (x, _, w) => { outs.style.flex = `0 0 ${clamp(w - x, 90, root.clientWidth - 140)}px`; outs.style.maxWidth = 'none'; }, () => keepSize({ outs: [outs.offsetWidth, 0] }), () => { keepSize({ outs: null }); render(); });
  root.append(panel, bar, h('div', { id: 'bank' },
    h('div', { id: 'ins', 'data-keep': 1 }, S.cfg.strips.flatMap(s => [channel(s, false), folded('s:' + s.id) ? h('i', { className: 'nogap' }) : side(s, false)]), S.cfg.strips.length < S.max[0] && h('button', { className: 'add', onclick: () => hooks.addSource() }, 'Ajouter une entrée')),
    mid, outs = h('div', { id: 'outs', 'data-keep': 1, style: sizeOf('outs') ? `flex:0 0 ${sizeOf('outs')[0]}px;max-width:none` : '' }, S.cfg.buses.flatMap(b => [folded('s:' + b.id) ? h('i', { className: 'nogap' }) : side(b, true), channel(b, true)]), S.cfg.buses.length < S.max[1] && h('button', { className: 'add', style: 'margin-left:7px', onclick: () => hooks.addOutput() }, 'Ajouter une sortie'))));
  return root;
}
hooks.panel = () => { const o = document.getElementById('sel'); if (o) { o.replaceWith(selected()); } document.querySelectorAll('.ch').forEach(e => e.mini?.()); };

function render() {
  if (!S.cfg) return;
  applyLook(); document.body.style.zoom = S.cfg.settings.scale / 100;
  const key = document.activeElement?.dataset?.k, val = document.activeElement?.value, pos = document.activeElement?.selectionStart, keep = {};
  view.querySelectorAll('[data-keep],.page,#pads,#body,#patch').forEach(e => keep[e.id || e.className] = [e.scrollLeft, e.scrollTop]);
  ticks = []; faders.clear(); for (const i of group) if (!chan(i)) group.delete(i); bar();
  const root = { mix: mixer, patch: patchView, sounds: soundsPage, fx: fxPage, settings: settingsPage }[S.view]();
  if (S.view !== 'mix' && root.tick) ticks.push(root.tick);
  const rawOn = S.cfg.settings.raw && S.view === 'mix';
  const lost = ['mix', 'patch'].includes(S.view) ? stray() : null;
  const twice = !lost && ['mix', 'patch'].includes(S.view) && !calm ? doubled() : [];
  const both = ['mix', 'patch'].includes(S.view) ? captured() : [];
  const warn = lost ? h('div', { id: 'warn', role: 'alert' }, h('span', { className: 'grow' }, `Windows joue directement dans « ${lost.b.name} », sans passer par Sam Mix : l’éteindre ou la couper ici ne suffit pas.`), h('button', { title: lost.to ? 'Et le refaire tout seul à chaque connexion' : 'Ouvre les sorties de Windows', onclick: () => lost.to ? send({ c: 'keepHome', id: lost.to.id, name: lost.to.name }) : send({ c: 'openUrl', u: 'sound' }) }, lost.to ? `Remettre Windows sur ${lost.to.name.replace(/\s*\(.*$/, '')}` : 'Choisir une autre sortie')) : both.length ? h('div', { id: 'warn', role: 'alert' }, h('span', { className: 'grow' }, `« ${both.map(s => s.name).join(', ')} » capte toute la carte son : les applis qui ont déjà leur entrée arrivent deux fois.`), h('button', { onclick: fixCapture }, 'Corriger')) : twice.length ? h('div', { id: 'warn', role: 'alert' }, h('span', { className: 'grow' }, `Effet de réverb ? Tu entends ${twice.map(([s]) => s.name).join(', ')} deux fois : en direct et par Sam Mix.`), h('button', { onclick: fixDouble }, 'Corriger'), h('button', { className: 'bare', onclick: () => { calm = true; render(); } }, 'Ignorer')) : null;
  const note = warn || (rawOn ? h('div', { id: 'warn', role: 'status' }, h('span', { className: 'grow' }, 'Son brut : tous les effets sont en pause.'), h('button', { onclick: () => { set(['settings', 'raw'], false); render(); } }, 'Remettre les effets')) : null);
  view.classList.toggle('warned', !!note); view.replaceChildren(...[note, root].filter(Boolean)); hooks.live = root.status;
  view.querySelectorAll('[data-keep],.page,#pads,#body,#patch').forEach(e => { const k = keep[e.id || e.className]; if (k) [e.scrollLeft, e.scrollTop] = k; });
  if (key) { const e = view.querySelector(`[data-k="${CSS.escape(key)}"]`); if (e) { if (e.type === 'text' || e.type === 'search') { e.value = val; } e.focus({ preventScroll: true }); if (pos != null) try { e.setSelectionRange(pos, pos); } catch { } } }
  status();
  if (!guided && !S.cfg.settings.guideSeen) { guided = true; guide(); }
}
hooks.render = render;
let raf = 0;
hooks.meters = () => { raf ||= requestAnimationFrame(() => { raf = 0; for (const t of ticks) t(); }); };
function status() {
  document.querySelectorAll('[data-dot]').forEach(e => { const d = S.st.dev[e.dataset.dot]; if (d) { e.className = 'dot s' + d[0]; e.title = d[1] || ['Éteint', 'En marche', 'En attente', 'Débranché', 'Erreur'][d[0]]; } });
  document.querySelectorAll('[data-say]').forEach(e => { const b = bus(e.dataset.say); if (!b) return; const t = say(b); if (e.textContent !== t) e.textContent = t; });
  for (const s of S.cfg?.strips || []) { const b = document.getElementById('pl-' + s.id), p = S.st.play[s.id]; if (b && p) { b.textContent = p[0] ? '❚❚' : '▶'; b.title = `${clock(p[1] / 1000)} / ${clock(p[2] / 1000)}`; } }
  if (S.rec) { const r = document.getElementById('rect'); if (r) r.textContent = clock(S.st.rec || 0); }
  hooks.live?.();
}
hooks.status = status;
hooks.alarm = on => top.querySelector('[data-view=mix]')?.classList.toggle('alert', on);

addEventListener('contextmenu', e => { if (!e.target.closest('input')) e.preventDefault(); });
addEventListener('keydown', e => {
  if (e.defaultPrevented) return;
  if (e.key === 'Escape' && S.view === 'sounds' && !document.querySelector('.menu,dialog[open]')) { send({ c: 'soundStop', id: '' }); send({ c: 'listenStop' }); return; }
  if (e.key === 'Escape' && S.view === 'mix' && group.size && !document.querySelector('.menu,dialog[open]')) { group.clear(); toast('Volumes déliés'); render(); return; }
  if (e.key === 'Escape' && S.view === 'mix' && !document.querySelector('.menu') && !e.target.matches('input,select')) { if (S.full) { S.full = false; document.getElementById('mix').classList.remove('full'); hooks.panel(); } else if (!['eq', 'rack', 'route'].includes(S.tab)) { S.tab = 'rack'; hooks.panel(); } return; }
  if (e.target.matches('input[type=text],input[type=search]') || document.querySelector('dialog[open]')) return;
  const k = e.key.toLowerCase();
  if (e.ctrlKey && k === 'z' && !e.shiftKey) { e.preventDefault(); send({ c: 'undo' }); }
  else if (e.ctrlKey && (k === 'y' || (k === 'z' && e.shiftKey))) { e.preventDefault(); send({ c: 'redo' }); }
  else if (e.ctrlKey && k === 's') { e.preventDefault(); S.view = 'settings'; chapter('saves'); render(); view.querySelector('[data-k=savename]')?.focus(); }
  else if (e.ctrlKey && /^(Digit|Numpad)[1-5]$/.test(e.code)) { e.preventDefault(); S.view = Object.keys(VIEWS)[e.code.at(-1) - 1]; render(); }
  else if (e.target.matches('input,select,textarea') || document.querySelector('.menu')) return;
  else if (e.key === '?' || e.key === 'F1') { e.preventDefault(); helpBox(); }
  else if (S.view === 'mix' && chan(S.sel)) mixKey(e, k, chan(S.sel));
});
/** Clavier du mixeur : agit sur la tranche choisie. */
function mixKey(e, k, c) {
  const all = [...S.cfg.strips, ...S.cfg.buses], f = faders.get(c.id), near = d => { const n = all[clamp(all.indexOf(c) + d, 0, all.length - 1)]; select(n.id); view.querySelector('.ch.on')?.scrollIntoView({ inline: 'nearest', block: 'nearest' }); };
  const tab = t => { S.tab = t; hooks.panel(); };
  const act = e.ctrlKey ? { d: () => strip(c.id) && send({ c: 'duplicate', id: c.id }), c: () => { if (!String(getSelection())) copyFx(c); }, v: () => copied && copied.isBus === !strip(c.id) && send({ c: 'merge', id: c.id, v: copied.fx }) }[k]
    : e.altKey ? null : { m: () => mute(c, e.shiftKey), s: () => solo(c, e.shiftKey), e: () => tab('eq'), f: () => tab('rack'), v: () => f?.type(), p: () => { S.full = !S.full; document.getElementById('mix').classList.toggle('full', S.full); hooks.panel(); }, l: () => lock(c.id), r: () => fold('s:' + c.id), d: () => send({ c: 'dim' }), g: () => tie(c.id), arrowleft: () => near(-1), arrowright: () => near(1), arrowup: () => f?.step(1, e.shiftKey), arrowdown: () => f?.step(-1, e.shiftKey),
      f2: () => ask('Renommer', 'Nom', c.name, 'Renommer', n => { set([strip(c.id) ? 'strips' : 'buses', c.id, 'name'], n); render(); }), delete: () => { send({ c: 'remove', id: c.id }); toast(`${c.name} supprimé. Ctrl + Z pour annuler.`); } }[k] || (/^(Digit|Numpad)0$/.test(e.code) && (() => { f?.go(0); flush(); }));
  if (act) { e.preventDefault(); act(); }
}
let sized = 0; addEventListener('resize', () => { clearTimeout(sized); sized = setTimeout(() => document.querySelectorAll('.ch').forEach(e => e.mini?.()), 120); });
document.fonts?.ready.then(() => S.cfg && render());
connect();
