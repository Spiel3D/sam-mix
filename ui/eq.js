// Égaliseur : la courbe dessinée est calculée avec les mêmes formules que le moteur.
import { WELL, S, h, send, set, get, chan, listOf, knob, K, num, hz, note, clamp, choose, press, canvas, color, dragging, flush, toast, menu, gesture, hooks } from './core.js';

const FS = 48000, F0 = 20, F1 = 20000;
export const KINDS = { bell: 'Cloche', lowShelf: 'Plateau grave', highShelf: 'Plateau aigu', lowCut: 'Coupe-bas', highCut: 'Coupe-haut', notch: 'Réjecteur', bandPass: 'Passe-bande' };
const SIDES = { both: 'Stéréo', left: 'Gauche', right: 'Droite', mid: 'Centre', sides: 'Côtés' };
const cut = k => k === 'lowCut' || k === 'highCut', hasGain = k => k === 'bell' || k.endsWith('Shelf');

function stage(kind, f0, gain, q) {
  const a = 10 ** (gain / 40), w = 2 * Math.PI * f0 / FS, sn = Math.sin(w), cs = Math.cos(w), al = sn / (2 * q), sq = 2 * Math.sqrt(a) * al;
  switch (kind) {
    case 'bell': return [1 + al * a, -2 * cs, 1 - al * a, 1 + al / a, -2 * cs, 1 - al / a];
    case 'lowShelf': return [a * (a + 1 - (a - 1) * cs + sq), 2 * a * (a - 1 - (a + 1) * cs), a * (a + 1 - (a - 1) * cs - sq), a + 1 + (a - 1) * cs + sq, -2 * (a - 1 + (a + 1) * cs), a + 1 + (a - 1) * cs - sq];
    case 'highShelf': return [a * (a + 1 + (a - 1) * cs + sq), -2 * a * (a - 1 + (a + 1) * cs), a * (a + 1 + (a - 1) * cs - sq), a + 1 - (a - 1) * cs + sq, 2 * (a - 1 - (a + 1) * cs), a + 1 - (a - 1) * cs - sq];
    case 'lowCut': return [(1 + cs) / 2, -(1 + cs), (1 + cs) / 2, 1 + al, -2 * cs, 1 - al];
    case 'highCut': return [(1 - cs) / 2, 1 - cs, (1 - cs) / 2, 1 + al, -2 * cs, 1 - al];
    case 'notch': return [1, -2 * cs, 1, 1 + al, -2 * cs, 1 - al];
    default: return [al, 0, -al, 1 + al, -2 * cs, 1 - al];
  }
}
function stages(b, extra = 0) {
  if (!cut(b.kind)) return [stage(b.kind, b.freq, b.gain + extra, b.q)];
  const r = b.q / Math.SQRT1_2, Q = { 12: [b.q], 24: [.5412, 1.3066 * r], 36: [.5176, .7071, 1.9319 * r], 48: [.5098, .6013, .9, 2.5629 * r] }[b.slope] || [b.q];
  return Q.map(q => stage(b.kind, b.freq, 0, q));
}
const mag = (c, w) => { const c1 = Math.cos(w), c2 = Math.cos(2 * w), s1 = Math.sin(w), s2 = Math.sin(2 * w); return 10 * Math.log10(Math.max(1e-12, ((c[0] + c[1] * c1 + c[2] * c2) ** 2 + (c[1] * s1 + c[2] * s2) ** 2) / ((c[3] + c[4] * c1 + c[5] * c2) ** 2 + (c[4] * s1 + c[5] * s2) ** 2))); };
export function response(bands, n, dyn) {
  const st = bands.map((b, i) => b.on ? stages(b, dyn?.[i] || 0) : null);
  return Array.from({ length: n }, (_, i) => { const w = 2 * Math.PI * F0 * (F1 / F0) ** (i / (n - 1)) / FS; return st.map(s => s ? s.reduce((t, c) => t + mag(c, w), 0) : 0); });
}
export function thumb(el, eq, col) {
  const [x, w, t] = canvas(el); if (!w) return;
  x.clearRect(0, 0, w, t); x.strokeStyle = '#ffffff22'; x.beginPath(); x.moveTo(0, t / 2); x.lineTo(w, t / 2); x.stroke();
  const r = response(eq.bands, 48); x.strokeStyle = eq.on && eq.bands.some(b => b.on) ? col : '#6b7584'; x.lineWidth = 1.8; x.beginPath();
  r.forEach((v, i) => x.lineTo(i / 47 * w, clamp(t / 2 - v.reduce((a, b) => a + b, 0) / 15 * t / 2, 1.5, t - 1.5))); x.stroke();
}

let sel = 0, range = 15, spec = true, clip = null;
const ab = new Map(); // deux versions par canal, gardées le temps de la session
export const EQ_PRESETS = {
  'Plat, 4 bandes': [['lowCut', 60, 0, .707, 24, false], ['bell', 250, 0, 1], ['bell', 3000, 0, 1], ['highShelf', 10000, 0, .707]],
  'Voix claire': [['lowCut', 85, 0, .707, 24], ['bell', 260, -3, 1.1], ['bell', 3800, 3, .9], ['highShelf', 10500, 2.5, .707]],
  'Voix radio': [['lowCut', 70, 0, .707, 24], ['lowShelf', 140, 3, .707], ['bell', 380, -3.5, 1.2], ['bell', 4200, 3.5, .9], ['highShelf', 9500, 3, .707]],
  'Téléphone': [['lowCut', 420, 0, .707, 48], ['bell', 1600, 5, .8], ['highCut', 3300, 0, .707, 48]],
  'Basses en avant': [['lowShelf', 95, 5, .707], ['bell', 280, -2, 1]],
  'Pas dans les jeux': [['lowShelf', 120, -4, .707], ['bell', 2600, 4, .9], ['bell', 5200, 3, 1.2]],
  'Musique chaleureuse': [['lowShelf', 110, 3, .707], ['bell', 450, -1.5, .9], ['highShelf', 8000, 1.5, .707]],
  'Nuit': [['lowShelf', 130, -7, .707], ['bell', 2500, 1.5, .8]],
  'Graphique, 10 bandes': [31.5, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000].map(f => ['bell', f, 0, 1.41]),
};
export const makeBands = l => l.map(([kind, freq, gain, q, slope = 12, on = true]) => ({ on, kind, freq, gain, q, slope, side: 'both', dynamic: 0, thr: -30 }));

export function eqPanel(id) {
  const base = [listOf(id), id, 'eq'], eq = get(base), ch = chan(id), col = color(ch.color);
  sel = clamp(sel, 0, Math.max(0, eq.bands.length - 1));
  const cv = h('canvas', { tabIndex: 0, 'aria-label': "Courbe d'égalisation. Double-clic : ajouter une bande. Molette : largeur. Suppr : enlever." });
  const tools = h('div', { className: 'tools' }), root = h('div', { id: 'eq' }, h('div', { className: 'plot' }, cv), tools);
  const M = { l: 34, r: 12, t: 10, b: 20 };
  let W = 0, H = 0, hover = -1;
  const X = f => M.l + Math.log(f / F0) / Math.log(F1 / F0) * (W - M.l - M.r), iX = x => F0 * (F1 / F0) ** clamp((x - M.l) / (W - M.l - M.r), 0, 1);
  const Y = g => M.t + (1 - (g + range) / (2 * range)) * (H - M.t - M.b), iY = y => (1 - (y - M.t) / (H - M.t - M.b)) * 2 * range - range;
  const nodeY = b => hasGain(b.kind) ? b.gain : 0;
  const bands = () => get(base)?.bands || []; // le canal a pu être supprimé juste avant le clic
  // Ajouter ou enlever une bande change la liste entière ; un simple réglage n'envoie que sa valeur.
  const replace = v => { set([...base, 'bands'], v); flush(); controls(); draw(); };
  const setB = (k, v) => { set([...base, 'bands', sel, k], v); draw(); };

  // Éteint, il ne change rien au son : impossible à manquer.
  const idle = h('button', { className: 'eqoff', hidden: true, onclick: () => { set([...base, 'on'], true); flush(); hooks.panel(); } }, h('b', {}, 'Égaliseur éteint'), h('span', {}, 'Cette courbe n’est pas appliquée au son. Clique, ou touche un point, pour l’allumer.')); cv.parentNode.append(idle);
  function draw() {
    const e = get(base); if (!e) return; idle.hidden = e.on;
    let x; [x, W, H] = canvas(cv); if (!W) return;
    x.fillStyle = WELL.c; x.fillRect(0, 0, W, H);
    x.font = '500 12px Sofia'; x.lineWidth = 1; x.textAlign = 'center';
    for (const f of [20, 30, 40, 50, 60, 80, 100, 200, 300, 400, 500, 600, 800, 1000, 2000, 3000, 4000, 5000, 6000, 8000, 10000, 20000]) {
      const big = [100, 1000, 10000].includes(f); x.strokeStyle = big ? '#ffffff26' : '#ffffff0f'; x.beginPath(); x.moveTo(X(f), M.t); x.lineTo(X(f), H - M.b); x.stroke();
      if ([20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000].includes(f)) { x.fillStyle = '#8c96a5'; x.fillText(f >= 1000 ? f / 1000 + 'k' : f, X(f), H - 5); }
    }
    x.textAlign = 'right';
    for (let g = -range; g <= range; g += range / 3) { x.strokeStyle = Math.abs(g) < .01 ? '#ffffff3a' : '#ffffff0f'; x.beginPath(); x.moveTo(M.l, Y(g)); x.lineTo(W - M.r, Y(g)); x.stroke(); x.fillStyle = '#8c96a5'; x.fillText(num(g, 0), M.l - 6, Y(g) + 4); }
    x.save(); x.beginPath(); x.rect(M.l, M.t, W - M.l - M.r, H - M.t - M.b); x.clip();
    const fft = spec && S.fft?.id === id ? S.fft : null;
    if (fft) {
      const sy = d => M.t + (1 - clamp((d + 90) / 84, 0, 1)) * (H - M.t - M.b), px = i => M.l + i / 119 * (W - M.l - M.r);
      x.beginPath(); x.moveTo(M.l, H); fft.post.forEach((d, i) => x.lineTo(px(i), sy(d))); x.lineTo(W - M.r, H); x.fillStyle = col + '38'; x.fill();
      x.beginPath(); fft.pre.forEach((d, i) => x.lineTo(px(i), sy(d))); x.strokeStyle = '#ffffff40'; x.stroke();
    }
    const n = Math.max(120, Math.round((W - M.l - M.r) / 2)), px = i => M.l + i / (n - 1) * (W - M.l - M.r);
    const live = e.on && fft?.dyn?.some(d => d), r = response(e.bands, n);
    const b = e.bands[sel];
    if (b?.on) { x.beginPath(); x.moveTo(M.l, Y(0)); r.forEach((v, i) => x.lineTo(px(i), Y(v[sel]))); x.lineTo(W - M.r, Y(0)); x.fillStyle = '#ffffff17'; x.fill(); }
    if (live) { x.beginPath(); response(e.bands, n, fft.dyn).forEach((v, i) => x.lineTo(px(i), Y(v.reduce((a, c) => a + c, 0)))); x.setLineDash([5, 4]); x.strokeStyle = '#fff'; x.lineWidth = 1.5; x.stroke(); x.setLineDash([]); }
    x.beginPath(); r.forEach((v, i) => x.lineTo(px(i), Y(v.reduce((a, c) => a + c, 0)))); x.strokeStyle = e.on ? col : '#6b7584'; x.lineWidth = 3; x.lineJoin = 'round'; x.stroke();
    x.restore();
    x.textAlign = 'center'; x.font = '700 13px Sofia';
    e.bands.forEach((b, i) => {
      const cx = X(b.freq), cy = clamp(Y(nodeY(b)), M.t, H - M.b), cur = i === sel;
      if (b.dynamic && hasGain(b.kind)) { const y2 = clamp(Y(b.gain + b.dynamic), M.t, H - M.b); x.strokeStyle = '#ffffff88'; x.lineWidth = 2; x.setLineDash([2, 3]); x.beginPath(); x.moveTo(cx, cy); x.lineTo(cx, y2); x.stroke(); x.setLineDash([]); x.beginPath(); x.arc(cx, y2, 3, 0, 7); x.fillStyle = '#fff'; x.fill(); }
      x.beginPath(); x.arc(cx, cy, cur || i === hover ? 12 : 10, 0, 7); x.fillStyle = b.on ? (cur ? '#fff' : col) : '#4b5563'; x.fill();
      x.fillStyle = b.on ? '#15181d' : '#cbd2dc'; x.fillText(i + 1, cx, cy + 4.5);
    });
  }

  function controls() {
    const e = get(base); if (!e) return; const b = e.bands[sel], p = k => [...base, 'bands', sel, k], both = () => draw();
    const slot = ab.get(id) || { cur: 'A', A: null, B: null }; ab.set(id, slot);
    const flip = to => { if (slot.cur === to) return; slot[slot.cur] = structuredClone(bands()); slot.cur = to; replace(structuredClone(slot[to] || bands())); };
    tools.replaceChildren(...[
      b ? [
        h('div', { className: 'field' }, h('span', {}, `Bande ${sel + 1}`), h('div', { className: 'row' },
          press(b.on ? 'Active' : 'Coupée', b.on, () => { setB('on', !b.on); controls(); }, { className: 'ear' }),
          choose(Object.entries(KINDS), b.kind, v => { setB('kind', v); controls(); }, { 'aria-label': 'Type de filtre' }))),
        knob('Fréquence', p('freq'), { ...K.hz(20, 20000, 1000), small: true }, () => { both(); hint.textContent = note(get(p('freq'))); }),
        hasGain(b.kind) && knob('Gain', p('gain'), { ...K.db(-24, 24), small: true }, both),
        knob(cut(b.kind) ? 'Résonance' : 'Largeur Q', p('q'), { min: .1, max: 30, def: cut(b.kind) || b.kind.endsWith('Shelf') ? .707 : 1, log: true, fmt: v => num(v, 2), small: true }, both),
        cut(b.kind) && h('div', { className: 'field' }, h('span', {}, 'Pente'), choose([12, 24, 36, 48].map(s => [s, `${s} dB/oct`]), b.slope, v => setB('slope', +v))),
        h('div', { className: 'field' }, h('span', {}, 'Agit sur'), choose(Object.entries(SIDES), b.side, v => setB('side', v))),
        hasGain(b.kind) && knob('Dynamique', p('dynamic'), { ...K.db(-24, 24), small: true }, v => { both(); if (!!v !== !!wasDyn) { wasDyn = v; } }),
        hasGain(b.kind) && knob('Seuil dyn.', p('thr'), { ...K.db(-80, 0, -30), small: true }, both),
        h('div', { className: 'field note' }, h('span', {}, 'Note'), hint),
      ] : h('p', { className: 'dim' }, 'Double-clique dans le graphique pour ajouter une bande.'),
      h('div', { className: 'row', style: 'margin-left:auto' },
        h('div', { className: 'seg', role: 'group', 'aria-label': 'Comparer deux réglages' }, ['A', 'B'].map(k => press(k, slot.cur === k, () => flip(k), { title: k === slot.cur ? 'Réglage affiché' : 'Basculer sur ' + k }))),
        press('Spectre', spec, () => { spec = !spec; controls(); draw(); }, { className: 'ear' }),
        choose([[6, '±6 dB'], [15, '±15 dB'], [24, '±24 dB']], range, v => { range = +v; draw(); }, { 'aria-label': 'Échelle' }),
        h('button', { onclick: ev => menu(ev.currentTarget, [...Object.entries(EQ_PRESETS).map(([n, v]) => [n, () => { sel = 0; replace(makeBands(v)); }]), ['Copier cet EQ', () => { clip = structuredClone(bands()); toast('EQ copié'); }], clip && ['Coller l’EQ copié', () => replace(structuredClone(clip))], ['Tout remettre à zéro', () => replace(bands().map(b => ({ ...b, gain: 0, dynamic: 0 }))), 'danger']]) }, 'Courbes toutes prêtes')),
    ].flat().filter(Boolean));
  }
  let wasDyn = 0;
  const hint = h('kbd', {}, eq.bands[sel] ? note(eq.bands[sel].freq) : '');

  const at = e => { const r = cv.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top; let best = -1, d = 20; bands().forEach((b, i) => { const q = Math.hypot(X(b.freq) - x, clamp(Y(nodeY(b)), M.t, H - M.b) - y); if (q < d || (q === d && i === sel)) { d = q; best = i; } }); return [best, x, y]; };
  let off = [0, 0], grabbed = false;
  gesture(cv, e => {
    const [i, x, y] = at(e); if (i < 0) return false;
    if (e.ctrlKey) { sel = i; setB('on', !bands()[i].on); controls(); return false; }
    grabbed = true; if (i !== sel) { sel = i; controls(); }
    const b = bands()[i]; off = [X(b.freq) - x, Y(nodeY(b)) - y]; draw();
  }, e => {
    const r = cv.getBoundingClientRect(), b = bands()[sel]; if (!b) return;
    set([...base, 'bands', sel, 'freq'], +clamp(iX(e.clientX - r.left + off[0]), 20, 20000).toPrecision(4));
    if (hasGain(b.kind) && !e.shiftKey) { let g = clamp(iY(e.clientY - r.top + off[1]), -24, 24); if (Math.abs(g) < range / 60) g = 0; set([...base, 'bands', sel, 'gain'], +g.toFixed(1)); }
    draw(); tools.querySelectorAll('.knob').forEach(k => k.draw()); hint.textContent = note(b.freq);
  }, () => { grabbed = false; });
  cv.addEventListener('pointermove', e => { if (grabbed) return; const i = at(e)[0]; if (i !== hover) { hover = i; cv.style.cursor = i < 0 ? 'crosshair' : 'grab'; draw(); } });
  const add = (f, g) => { const l = bands(); if (l.length >= S.max[2]) return toast(`${S.max[2]} bandes au maximum`, 'warn'); sel = l.length; replace([...l, ...makeBands([['bell', +f.toPrecision(4), +g.toFixed(1), 1]])]); };
  const drop = i => { sel = Math.max(0, i - 1); replace(bands().filter((_, j) => j !== i)); };
  cv.addEventListener('dblclick', e => { const [i, x, y] = at(e); if (i < 0) add(iX(x), clamp(iY(y), -24, 24)); else drop(i); });
  cv.addEventListener('contextmenu', e => { e.preventDefault(); const i = at(e)[0]; if (i < 0) return; sel = i; controls(); draw(); const b = bands()[i]; menu({ x: e.clientX, y: e.clientY }, [[b.on ? 'Couper la bande' : 'Activer la bande', () => { setB('on', !b.on); controls(); }], ...Object.entries(KINDS).map(([k, n]) => [n, () => { setB('kind', k); controls(); }]), ['Enlever la bande', () => drop(i), 'danger']]); });
  cv.addEventListener('wheel', e => { e.preventDefault(); const [i] = at(e); if (i >= 0 && i !== sel) { sel = i; controls(); } const b = bands()[sel]; if (!b) return; setB('q', +clamp(b.q * (e.deltaY < 0 ? 1.12 : 1 / 1.12), .1, 30).toPrecision(3)); tools.querySelectorAll('.knob').forEach(k => k.draw()); }, { passive: false });
  cv.addEventListener('keydown', e => {
    const b = bands()[sel]; if (!b) return;
    if (e.key === 'Delete' || e.key === 'Backspace') drop(sel);
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') setB('freq', +clamp(b.freq * 2 ** ((e.key === 'ArrowRight' ? 1 : -1) / (e.shiftKey ? 48 : 12)), 20, 20000).toPrecision(4));
    else if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && hasGain(b.kind)) setB('gain', +clamp(b.gain + (e.key === 'ArrowUp' ? .5 : -.5), -24, 24).toFixed(1));
    else if (/^[1-9]$/.test(e.key) && bands()[e.key - 1]) sel = e.key - 1; else return;
    e.preventDefault(); controls(); draw();
  });
  controls(); root.tick = draw; requestAnimationFrame(draw); new ResizeObserver(draw).observe(cv);
  return root;
}
