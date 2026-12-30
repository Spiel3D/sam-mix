// Branchements : on tire une flèche d'une entrée vers une sortie.
import { PALETTE, S, h, send, set, put, strip, bus, menu, toast, knob, press, field, ask, flush, ICON, dragging, toPos, dB, hooks, flag, noted, node as knot, from, origins, say, power, get } from './core.js';
import { edge, sizeOf, keepSize, folded, fold, shrink, justOpened } from './layout.js';

const NS = 'http://www.w3.org/2000/svg';
const sv = (t, a) => { const e = document.createElementNS(NS, t); for (const k in a) e.setAttribute(k, a[k]); return e; };
const why = 'Impossible : cette entrée réécoute déjà cette sortie, ça ferait un larsen.';
export const linked = (s, b) => !!s.sends[b.id]?.on && !s.sends[b.id].mute;
export function link(from, to, on) {
  if (S.blocked.has(from + '>' + to) && on !== false) return toast(why, 'warn');
  send({ c: 'link', from, to, on });
}

/** Même chose sans glisser : clic ou clavier. */
export function linkMenu(at, id) { const s = from(id); menu(at, S.cfg.buses.filter(b => strip(id) || !knot(b.id)).map(b => [`${linked(s, b) ? '✓' : '   '}  ${b.name}`, () => link(id, b.id, !linked(s, b))])); }

// ---- page Branchements : un plan de travail libre ----
const NW = 256, NH = 76, GRID = 10;
/** Largeur et hauteur d'un bloc : réduit, taille choisie, ou taille d'origine. */
const dim = id => folded('n:' + id) ? [168, 40] : sizeOf('n:' + id) || [NW, NH];
const pickN = new Set(), pickL = new Set(), frame = id => S.cfg.frames.find(f => f.id === id); // blocs et flèches sélectionnés
let zoom = 1, panel = null;
const key = (a, b) => a + '>' + b, split = k => k.split('>');
const snap = v => Math.max(0, Math.round(v / GRID) * GRID);
const isOut = id => !!bus(id), base = id => [frame(id) ? 'frames' : isOut(id) ? 'buses' : 'strips', id];
const many = o => send({ c: 'many', ...o });
const sendOf = k => { const [a, b] = split(k); return from(a)?.sends[b]; };
const DASH = { solid: 'Plein', dash: 'Tirets', dot: 'Pointillé' }, SHAPE = { curve: 'Courbe', straight: 'Droite', step: 'À angles' };

function place(w) {
  // Sans position choisie : entrées à gauche, sorties à droite.
  const nodes = S.cfg.buses.filter(b => knot(b.id)), P = new Map(), far = Math.max(nodes.length ? 820 : 560, Math.min(1000, w / zoom - NW - 70));
const taken = [...S.cfg.strips, ...S.cfg.buses].filter(c => c.pos).map(c => [c.pos, dim(c.id)]);
  // Chaque bloc garde son rang : en ranger un ne déplace pas les autres. Et aucun ne se pose sur un bloc déjà placé.
  const stack = (l, x) => { let y = 30; for (const c of l) {
    const [w, h] = dim(c.id); if (c.pos) { P.set(c.id, c.pos); y += h + 20; continue; }
    for (let hit; hit = taken.find(([p, d]) => p[0] < x + w && p[0] + d[0] > x && p[1] < y + h && p[1] + d[1] > y);) y = hit[0][1] + hit[1][1] + 20;
    P.set(c.id, [x, y]); y += h + 20;
  } };
  stack(S.cfg.strips, 40); stack(nodes, Math.round((40 + far) / 20) * 10); stack(S.cfg.buses.filter(b => !knot(b.id)), far);
  return P;
}
function trace(a, b, v) {
  const [bx, by] = v.bend || [0, 0];
  if (v.shape === 'straight') return bx || by ? `M${a.x} ${a.y}L${(a.x + b.x) / 2 + bx} ${(a.y + b.y) / 2 + by}L${b.x} ${b.y}` : `M${a.x} ${a.y}L${b.x} ${b.y}`;
  if (v.shape === 'step') { const x = (a.x + b.x) / 2 + bx; return `M${a.x} ${a.y}H${x}V${b.y}H${b.x}`; }
  const d = Math.max(50, Math.abs(b.x - a.x) * .5);
  // Tirer la courbe de N pixels demande de pousser ses deux poignées de 4/3 de N.
  return `M${a.x} ${a.y}C${a.x + d + bx * 4 / 3} ${a.y + by * 4 / 3} ${b.x - d + bx * 4 / 3} ${b.y + by * 4 / 3} ${b.x} ${b.y}`;
}

export function patchView() {
  for (const id of pickN) if (!strip(id) && !bus(id)) pickN.delete(id);
  for (const k of pickL) if (!sendOf(k)?.on) pickL.delete(k);
  const wires = sv('svg', { class: 'wires' }), lasso = h('div', { className: 'lasso', hidden: true }), board = h('div', { className: 'board' }, wires), space = h('div', { className: 'space' }, board, lasso);
  const area = h('div', { className: 'area', id: 'area', tabIndex: 0, 'data-k': 'area', 'aria-label': 'Plan des branchements' }, space), tools = h('div', { className: 'bar' });
  const root = h('div', { id: 'patch' }, tools, area);
  const el = new Map(), lines = new Map();
  let P = place(innerWidth);
  const at = e => { const r = board.getBoundingClientRect(), k = r.width / board.offsetWidth; return { x: (e.clientX - r.left) / k, y: (e.clientY - r.top) / k }; };

  // --- blocs
  const node = (c, out) => {
    const io = out ? c.output : c.source, st = S.st.dev[c.id], k = !!knot(c.id), slept = out && (!c.on || S.asleep[c.id]), off = () => { if (out) return send({ c: 'power', id: c.id }); set([...base(c.id), 'mute'], !c.mute); hooks.render(); };
    const tip = go => h('button', { className: go ? 'plug' : 'hole', html: go ? ICON.tip : '', 'aria-label': `Relier ${c.name}${k ? (go ? ' à une sortie' : ' à une entrée') : ''}`, title: go ? 'Tire la flèche vers une sortie' : 'Tire vers une entrée pour relier', onpointerdown: e => wire(e, c.id, !go), onkeydown: e => { if (e.key === 'Enter' && go) { e.preventDefault(); e.stopPropagation(); linkMenu(e.currentTarget, c.id); } } });
    const n = h('div', { className: 'node' + (c.mute ? ' off' : '') + (slept ? ' slept' : '') + (k ? ' knot' : '') + (folded('n:' + c.id) ? ' small' : ''), c: c.color, 'data-node': c.id, 'data-bus': out ? c.id : null, 'data-strip': !out || k ? c.id : null, tabIndex: 0, role: 'group', 'aria-label': c.name },
      h('div', { className: 'row', style: 'gap:6px' }, h('b', { className: 'cut grow' }, c.name), out && c.mute && h('button', { className: 'mute', 'aria-pressed': 'true', title: 'Rétablir', onclick: () => { set([...base(c.id), 'mute'], false); hooks.render(); } }, 'Muet'), out ? power(c) : h('button', { className: 'mute', 'aria-pressed': String(c.mute), title: c.mute ? 'Rétablir' : 'Couper', onclick: off }, 'Muet')),
      h('span', { className: 'dim row', style: 'gap:6px;min-width:0', title: out ? S.asleep[c.id] || say(c) : st?.[1] || io.name }, !k && h('i', { className: `dot s${st?.[0] ?? 0}`, 'data-dot': c.id }), h('span', { className: 'cut', 'data-say': out ? c.id : null }, out ? say(c) : io.kind === 'none' ? 'Rien de branché' : io.name || io.id)),
      h('div', { className: 'bar' }, h('i')), (out || k) && tip(false), (!out || k) && tip(true));
    if (!folded('n:' + c.id)) n.append(edge({ className: 'corner', title: 'Tire pour changer la taille. Double-clic : taille normale.', 'aria-label': 'Taille de ' + c.name }, () => [...dim(c.id)], (x, y, m) => { S.cfg.settings.look.sizes['n:' + c.id] = [snap(Math.max(160, Math.min(620, m[0] + x / zoom))), snap(Math.max(NH - 6, Math.min(320, m[1] + y / zoom)))]; lay(); }, () => keepSize({ ['n:' + c.id]: dim(c.id) }), () => { keepSize({ ['n:' + c.id]: null }); hooks.render(); }));
    else n.addEventListener('click', e => { if (!e.target.closest('button') && !n.moved) fold('n:' + c.id, false); });
    n.addEventListener('pointerdown', e => { if (e.button === 1) { e.preventDefault(); return e.stopPropagation(); } if (!e.button && !e.target.closest('button')) { noted(c.id); grab(e, c.id); } });
    n.addEventListener('auxclick', e => { if (e.button === 1) { e.preventDefault(); off(); } });
    n.addEventListener('dblclick', e => { if (!e.target.closest('button') && !e.shiftKey && !e.ctrlKey) shrink('n:' + c.id); });
    n.addEventListener('contextmenu', e => { e.preventDefault(); e.stopPropagation(); if (!pickN.has(c.id)) only(c.id); nodeMenu(e, c.id); });
    el.set(c.id, n); board.append(n);
  };
  const openMixer = id => { S.sel = id; S.view = 'mix'; send({ c: 'tap', id }); hooks.render(); };
  const only = (id, k) => { pickN.clear(); pickL.clear(); if (id) pickN.add(id); if (k) pickL.add(k); mark(); };
  const toggle = (set, v) => { set.has(v) ? set.delete(v) : set.add(v); mark(); };
  function mark() { for (const [id, n] of el) n.classList.toggle('sel', pickN.has(id)); for (const [k, l] of lines) l.g.classList.toggle('sel', pickL.has(k)); bar(); }

  function grab(e, id) {
    e.preventDefault(); e.stopPropagation(); area.focus({ preventScroll: true });
    if (e.shiftKey || e.ctrlKey) return toggle(pickN, id);
    const was = pickN.has(id); if (!was) only(id);
    const a = at(e), from = new Map([...pickN].map(i => [i, P.get(i)])), n = el.get(id); let moved = false; n.moved = false;
    hold(n, e, m => {
      const b = at(m); let dx = b.x - a.x, dy = b.y - a.y; if (!moved && Math.hypot(dx, dy) < 4) return; moved = n.moved = true; n.classList.add('move');
      // Tout le groupe s'arrête ensemble au bord du plan.
      dx = Math.max(dx, -Math.min(...[...from.values()].map(p => p[0]))); dy = Math.max(dy, -Math.min(...[...from.values()].map(p => p[1])));
      for (const [i, p] of from) P.set(i, [m.altKey ? p[0] + dx : snap(p[0] + dx), m.altKey ? p[1] + dy : snap(p[1] + dy)]); lay();
    }, () => { n.classList.remove('move'); if (moved) many({ set: [...from.keys()].map(i => [[...base(i), 'pos'], P.get(i)]) }); else if (was) only(id); });
  }
  /** Suit la souris jusqu'au relâchement. */
  function hold(t, e, mv, end) {
    t.setPointerCapture(e.pointerId); dragging(true);
    const up = x => { t.removeEventListener('pointermove', mv); t.removeEventListener('pointerup', up); t.removeEventListener('pointercancel', up); end(x); dragging(false); };
    t.addEventListener('pointermove', mv); t.addEventListener('pointerup', up); t.addEventListener('pointercancel', up);
  }

  // --- cadres : des zones nommées. Déplacer un cadre emmène les blocs qui sont dedans.
  const F = new Map();
  const put2 = f => { const n = F.get(f.id); n.style.transform = `translate(${f.pos[0]}px,${f.pos[1]}px)`; n.style.width = f.size[0] + 'px'; n.style.height = f.size[1] + 'px'; };
  const zone = f => {
    const cap = h('div', { className: 'cap cut', title: 'Tire pour déplacer la zone et ses blocs. Clic droit : renommer, couleur.' }, f.name), grip = h('button', { className: 'grip', 'aria-label': `Agrandir ${f.name}` }), n = h('div', { className: 'frame', c: f.color }, cap, grip);
    F.set(f.id, n); board.prepend(n); put2(f);
    cap.addEventListener('pointerdown', e => {
      if (e.button) return; e.preventDefault(); e.stopPropagation(); only(); const a = at(e), p0 = [...f.pos], ins = [...P].filter(([i, p]) => (d => p[0] + d[0] / 2 > f.pos[0] && p[0] + d[0] / 2 < f.pos[0] + f.size[0] && p[1] + d[1] / 2 > f.pos[1] && p[1] + d[1] / 2 < f.pos[1] + f.size[1])(dim(i))).map(([i, p]) => [i, [...p]]); let moved = false;
      hold(cap, e, m => { const b = at(m); let dx = b.x - a.x, dy = b.y - a.y; if (!moved && Math.hypot(dx, dy) < 4) return; moved = true; dx = Math.max(dx, -p0[0], ...ins.map(([, p]) => -p[0])); dy = Math.max(dy, -p0[1], ...ins.map(([, p]) => -p[1])); dx = Math.round(dx / GRID) * GRID; dy = Math.round(dy / GRID) * GRID; f.pos = [p0[0] + dx, p0[1] + dy]; for (const [i, p] of ins) P.set(i, [p[0] + dx, p[1] + dy]); put2(f); lay(); },
        () => { if (moved) many({ set: [[['frames', f.id, 'pos'], f.pos], ...ins.map(([i]) => [[...base(i), 'pos'], P.get(i)])] }); });
    });
    grip.addEventListener('pointerdown', e => { if (e.button) return; e.preventDefault(); e.stopPropagation(); const a = at(e), s0 = [...f.size]; hold(grip, e, m => { const b = at(m); f.size = [Math.max(160, snap(s0[0] + b.x - a.x)), Math.max(80, snap(s0[1] + b.y - a.y))]; put2(f); lay(); }, () => many({ set: [[['frames', f.id, 'size'], f.size]] })); });
    const name = () => ask('Renommer la zone', 'Nom', f.name, 'Renommer', v => many({ set: [[['frames', f.id, 'name'], v]] }));
    cap.addEventListener('contextmenu', e => { e.preventDefault(); e.stopPropagation(); const m = menu({ x: e.clientX, y: e.clientY }, [h('div', { className: 'pal' }, PALETTE.map(i => h('button', { c: i, 'aria-label': 'Couleur ' + (i + 1), onclick: () => { m.close(); many({ set: [[['frames', f.id, 'color'], i]] }); } }))), ['Renommer', name], ['Enlever le cadre (garder les blocs)', () => many({ remove: [f.id] }), 'danger']]); });
  };
  const surround = ids => { const q = ids.map(i => P.get(i)), x = Math.min(...q.map(p => p[0])), y = Math.min(...q.map(p => p[1])), r = Math.max(...q.map((p, n) => p[0] + dim(ids[n])[0])), b = Math.max(...q.map((p, n) => p[1] + dim(ids[n])[1])); return { pos: [Math.max(0, x - 30), Math.max(0, y - 50)], size: [r - x + 60, b - y + 80] }; };
  const frameUp = o => ask('Nouvelle zone', 'Nom', '', 'Créer', name => many({ frame: { name, color: S.cfg.frames.length * 3 % 8, ...o }, set: o.ids ? o.ids.map(i => [[...base(i), 'pos'], P.get(i)]) : [] }));

  // --- flèches
  const outP = id => { const p = P.get(id), d = dim(id); return { x: p[0] + d[0] + 13, y: p[1] + d[1] / 2 }; }, inP = (id, dy = 0) => { const p = P.get(id); return { x: p[0] - 13, y: p[1] + dim(id)[1] / 2 + dy }; };
  function lay() {
    // Une vue déjà remplacée peut recevoir un dernier appel : ses blocs n'existent plus.
    for (const id of el.keys()) if (!P.has(id)) return;
    let w = 0, t = 0; for (const [id, n] of el) { const p = P.get(id), d = dim(id); n.style.transform = `translate(${p[0]}px,${p[1]}px)`; n.style.width = d[0] + 'px'; n.style.height = d[1] + 'px'; w = Math.max(w, p[0] + d[0] + 60); t = Math.max(t, p[1] + d[1] + 60); }
    for (const f of S.cfg.frames) { w = Math.max(w, f.pos[0] + f.size[0] + 40); t = Math.max(t, f.pos[1] + f.size[1] + 40); }
    board.style.width = w + 'px'; board.style.height = t + 'px'; board.style.transform = `scale(${zoom})`; space.style.minWidth = w * zoom + 'px'; space.style.minHeight = t * zoom + 'px';
    for (const [k, l] of lines) {
      const [a, b] = split(k), v = sendOf(k); if (!v) continue;
      const into = origins().filter(s => s.sends[b]?.on).sort((x, y) => P.get(x.id)[1] - P.get(y.id)[1]), n = into.length, i = into.findIndex(s => s.id === a);
      const d = trace(outP(a), inP(b, n > 1 ? (i - (n - 1) / 2) * Math.min(12, (dim(b)[1] - 18) / (n - 1)) : 0), v);
      for (const p of l.paths) p.setAttribute('d', d);
      if (!l.paths[0].getAttribute('d')) continue; const m = l.paths[0].getPointAtLength(l.paths[0].getTotalLength() / 2); l.text.setAttribute('x', m.x); l.text.setAttribute('y', m.y - v.width / 2 - 7);
    }
  }
  const paint = k => {
    const l = lines.get(k), v = sendOf(k), [a] = split(k), bad = S.blocked.has(k), off = v.mute || bad || !(bus(split(k)[1])?.on) || knot(a)?.on === false || !!knot(a)?.mute, w = l.paths[0];
    w.setAttribute('stroke', bad ? 'var(--red)' : `var(--c${v.color < 0 ? from(a).color : v.color})`); w.setAttribute('stroke-width', v.width);
    w.setAttribute('stroke-dasharray', { dash: `${v.width * 3} ${v.width * 2.2}`, dot: `.1 ${v.width * 2.2}` }[v.dash] || 'none'); w.setAttribute('stroke-linecap', v.dash === 'dot' ? 'round' : 'butt');
    l.g.classList.toggle('off', off); l.text.textContent = [v.label, v.mute ? 'coupée' : v.gain ? dB(v.gain) + (v.gain > -60 ? ' dB' : '') : ''].filter(Boolean).join('  ');
  };
  function arrow(s, b) {
    const k = key(s.id, b.id), g = sv('g', { tabindex: 0, role: 'button', 'aria-label': `${s.name} vers ${b.name}`, 'data-link': k });
    const halo = sv('path', { class: 'halo' }), w = sv('path', { class: 'wire', 'marker-end': 'url(#tip)' }), f = sv('path', { class: 'flow' }), hit = sv('path', { class: 'hit' }), text = sv('text', { class: 'tag' });
    g.append(halo, w, f, text, hit); wires.append(g); lines.set(k, { g, s, paths: [w, halo, f, hit], text }); paint(k);
    g.addEventListener('pointerdown', e => {
      if (e.button === 1) { e.preventDefault(); return e.stopPropagation(); }
      if (e.button) return; e.preventDefault(); e.stopPropagation(); area.focus({ preventScroll: true });
      if (e.shiftKey || e.ctrlKey) return toggle(pickL, k);
      if (!pickL.has(k)) only(null, k);
      const v = sendOf(k), p = at(e), end = inP(b.id), from = [...v.bend]; let moved = false;
      // Près de la pointe : on rebranche ailleurs. Au milieu : on plie la flèche.
      if (Math.hypot(end.x - p.x, end.y - p.y) < 46) return wire(e, s.id, false, b.id);
      hold(hit, e, m => { const q = at(m); if (!moved && Math.hypot(q.x - p.x, q.y - p.y) < 4) return; moved = true; set([...base(s.id), 'sends', b.id, 'bend'], [Math.round(from[0] + q.x - p.x), Math.round(from[1] + q.y - p.y)]); lay(); }, () => { flush(); });
    });
    g.addEventListener('auxclick', e => { if (e.button !== 1) return; e.preventDefault(); many({ cut: [[s.id, b.id]] }); toast('Flèche enlevée. Ctrl + Z pour annuler.'); });
    g.addEventListener('wheel', e => { if (!e.altKey) return; e.preventDefault(); const v = sendOf(k); set([...base(s.id), 'sends', b.id, 'gain'], +Math.min(12, Math.max(-60, v.gain - Math.sign(e.deltaY || e.deltaX) * (e.shiftKey ? .1 : S.cfg.settings.look.wheel))).toFixed(1)); paint(k); lay(); }, { passive: false });
    g.addEventListener('dblclick', e => { e.stopPropagation(); only(null, k); wireMenu(e); });
    g.addEventListener('contextmenu', e => { e.preventDefault(); e.stopPropagation(); if (!pickL.has(k)) only(null, k); wireMenu(e); });
    g.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); only(null, k); wireMenu({ clientX: 0, target: g }); } });
  }
  /** Tire une flèche neuve, ou déplace la pointe de celle qui va vers `old`. */
  function wire(e, id, rev, old) {
    if (e.button) return; e.preventDefault(); e.stopPropagation();
    const t = e.currentTarget, live = sv('path', { class: 'wire', 'marker-end': 'url(#tip)', 'stroke-width': 5, stroke: `var(--c${(rev ? bus(id) : from(id)).color})` }), goal = (rev ? '[data-strip]' : '[data-bus]') + (knot(id) ? ':not(.knot)' : ''); let over = null, moved = false;
    hold(t, e, m => {
      if (!moved && Math.hypot(m.clientX - e.clientX, m.clientY - e.clientY) < 5) return;
      if (!moved) { moved = true; wires.append(live); root.classList.add(rev ? 'aimrev' : 'aim'); root.classList.toggle('fromnode', !!knot(id)); if (old) lines.get(key(id, old)).g.style.opacity = .25; }
      const q = at(m); live.setAttribute('d', rev ? trace(q, inP(id), {}) : trace(outP(id), q, {}));
      const x = document.elementFromPoint(m.clientX, m.clientY)?.closest(goal); if (x !== over) { over?.classList.remove('drop'); over = x; over?.classList.add('drop'); }
    }, m => {
      live.remove(); root.classList.remove('aim', 'aimrev'); over?.classList.remove('drop'); if (old) lines.get(key(id, old)).g.style.opacity = '';
      if (m.type !== 'pointerup') return;
      if (!moved) { if (!old && !rev) linkMenu(t, id); return; }
      if (old) {
        const to = over?.dataset.bus; if (to === old) return;
        if (!to) return many({ cut: [[id, old]] }); // lâchée dans le vide : débranchée
        if (S.blocked.has(key(id, to))) return toast(why, 'warn');
        return many({ set: [[[...base(id), 'sends', to], { ...sendOf(key(id, old)), on: true }]], cut: [[id, old]] });
      }
      if (over) rev ? link(over.dataset.strip, id, true) : link(id, over.dataset.bus, true);
    });
  }

  // --- menus
  const names = k => { const [a, b] = split(k); return `${from(a).name} → ${bus(b).name}`; };
  function wireMenu(e) {
    const ks = [...pickL], p = (k, f) => { const [a, b] = split(k); return [...base(a), 'sends', b, f]; };
    const box = h('div', { className: 'pop wide' });
    // Un changement immédiat à l'écran, envoyé en une seule étape d'annulation.
    const all = f => { const l = ks.flatMap(k => Object.entries(f(sendOf(k), k)).map(([x, v]) => { put(p(k, x), v); return [p(k, x), v]; })); ks.forEach(paint); lay(); many({ set: l }); fill(); };
    const same = f => { const v = ks.map(k => sendOf(k)[f]); return v.every(x => x === v[0]) ? v[0] : null; };
    const opt = (o, f) => h('div', { className: 'seg' }, Object.entries(o).map(([v, n]) => press(n, same(f) === v, () => all(() => ({ [f]: v })))));
    const fill = () => box.replaceChildren(
      h('div', { className: 'links' }, ks.map(k => { const v = sendOf(k), bad = S.blocked.has(k), [a] = split(k); return h('div', { className: 'link', c: v.color < 0 ? from(a).color : v.color }, h('i', { className: 'dot', style: 'background:var(--c)' }), h('b', { className: 'cut grow', title: names(k) }, names(k)),
        bad ? h('span', { style: 'color:var(--red)' }, 'Larsen') : [knob('Niveau', p(k, 'gain'), { min: -60, max: 12, def: 0, small: true, fmt: x => x <= -60 ? 'coupé' : dB(x) + ' dB' }, () => paint(k)), knob('Balance', p(k, 'pan'), { min: -1, max: 1, def: 0, step: .02, small: true, fmt: x => Math.abs(x) < .01 ? 'centre' : `${Math.round(Math.abs(x) * 100)} ${x < 0 ? 'G' : 'D'}` }), press('Muet', v.mute, () => { const n = !v.mute; put(p(k, 'mute'), n); many({ set: [[p(k, 'mute'), n]] }); paint(k); fill(); }, { className: 'mute' })],
        h('button', { className: 'bare danger', title: 'Enlever cette flèche', 'aria-label': 'Enlever ' + names(k), onclick: () => { ks.splice(ks.indexOf(k), 1); pickL.delete(k); many({ cut: [split(k)] }); ks.length ? fill() : panel.close(); } }, '✕')); })),
      ks.length > 1 ? h('div', { className: 'row wrap' }, h('span', { className: 'dim', style: 'width:78px' }, 'Ensemble'), [[-3, '−3 dB'], [3, '+3 dB']].map(([d, n]) => h('button', { onclick: () => all(v => ({ gain: Math.min(12, Math.max(-60, v.gain + d)) })) }, n)), h('button', { onclick: () => all(() => ({ gain: 0, pan: 0 })) }, 'À zéro'), h('button', { onclick: () => { const m = !ks.every(k => sendOf(k).mute); all(() => ({ mute: m })); } }, ks.every(k => sendOf(k).mute) ? 'Rétablir' : 'Couper')) : field('Texte sur la flèche', h('input', { type: 'text', maxLength: 40, value: sendOf(ks[0]).label, placeholder: 'Par exemple « voix pour Discord »', onchange: x => all(() => ({ label: x.target.value })) })),
      h('div', { className: 'row' }, h('span', { className: 'dim', style: 'width:78px' }, 'Couleur'), h('div', { className: 'pal' }, h('button', { className: 'auto', title: 'Couleur de l’entrée', 'aria-label': 'Couleur de l’entrée', 'aria-pressed': String(same('color') === -1), onclick: () => all(() => ({ color: -1 })) }, 'A'), PALETTE.map(i => h('button', { c: i, 'aria-label': 'Couleur ' + (i + 1), 'aria-pressed': String(same('color') === i), onclick: () => all(() => ({ color: i })) })))),
      h('div', { className: 'row' }, h('span', { className: 'dim', style: 'width:78px' }, 'Trait'), opt(DASH, 'dash')), h('div', { className: 'row' }, h('span', { className: 'dim', style: 'width:78px' }, 'Forme'), opt(SHAPE, 'shape')),
      h('div', { className: 'row' }, h('span', { className: 'dim', style: 'width:78px' }, 'Épaisseur'), h('input', { type: 'range', min: 2, max: 12, step: 1, value: same('width') ?? 4, 'aria-label': 'Épaisseur', className: 'grow', oninput: x => { ks.forEach(k => { put(p(k, 'width'), +x.target.value); paint(k); }); lay(); }, onchange: x => all(() => ({ width: +x.target.value })) }), h('button', { onclick: () => all(() => ({ bend: [0, 0] })) }, 'Redresser')),
      h('button', { className: 'danger', onclick: () => { panel.close(); remove(); } }, ks.length > 1 ? `Enlever les ${ks.length} flèches` : 'Enlever la flèche'));
    fill(); panel = menu(e.clientX ? { x: e.clientX, y: e.clientY } : e.target, [box]);
  }
  function nodeMenu(e, id) {
    const ids = [...pickN], c = strip(id) || bus(id), out = isOut(id), one = ids.length === 1, off = ids.every(i => (strip(i) || bus(i)).mute);
    const each = (f, v) => many({ set: ids.map(i => [[...base(i), f], v]) });
    const m = menu({ x: e.clientX, y: e.clientY }, [!one && h('div', { className: 'pop' }, h('b', {}, `${ids.length} blocs`)),
      h('div', { className: 'pal' }, PALETTE.map(i => h('button', { c: i, 'aria-label': 'Couleur ' + (i + 1), onclick: () => { m.close(); each('color', i); } }))),
      one && ['Ouvrir ses réglages', () => openMixer(id)], one && ['Renommer', () => ask('Renommer', 'Nom', c.name, 'Renommer', n => each('name', n))],
      [ids.every(i => folded('n:' + i)) ? 'Agrandir' : 'Réduire', () => { const on = !ids.every(i => folded('n:' + i)), l = S.cfg.settings.look.folded.filter(k => !ids.some(i => k === 'n:' + i)); set(['settings', 'look', 'folded'], on ? [...l, ...ids.map(i => 'n:' + i)] : l); hooks.render(); }],
      ids.every(isOut) && [ids.every(i => bus(i).on && !S.asleep[i]) ? 'Éteindre' : 'Allumer', () => { const on = !ids.every(i => bus(i).on && !S.asleep[i]); ids.forEach(i => send({ c: 'power', id: i, on })); }],
      one && knot(id) && ['Allumer toutes ses sorties', () => send({ c: 'powerAll', id, on: true })], one && knot(id) && ['Éteindre toutes ses sorties', () => send({ c: 'powerAll', id, on: false })],
      [off ? 'Rétablir' : 'Couper le son', () => each('mute', !off)], one && !out && [c.solo ? 'Arrêter le solo' : 'Écouter seul (solo)', () => each('solo', !c.solo)],
      one && !knot(id) && [out ? 'Changer la sortie' : 'Changer la source', () => hooks.pickFor(id)], one && from(id) && ['Relier à…', () => linkMenu({ x: e.clientX, y: e.clientY }, id)], one && !out && ['Dupliquer', () => send({ c: 'duplicate', id })],
      ['Entourer d’un cadre', () => frameUp({ ...surround(ids), ids })],
      ids.length > 1 && ['Aligner en colonne', () => { const l = ids.map(i => [i, P.get(i)]).sort((a, b) => a[1][1] - b[1][1]), x = Math.min(...l.map(q => q[1][0])), y = l[0][1][1]; many({ set: l.map(([i], n) => [[...base(i), 'pos'], [x, y + n * 96]]) }); }],
      ['Sélectionner ses flèches', () => { pickL.clear(); for (const k of lines.keys()) if (split(k).some(i => ids.includes(i))) pickL.add(k); pickN.clear(); mark(); }],
      ['Enlever ses flèches', () => many({ cut: [...lines.keys()].filter(k => split(k).some(i => ids.includes(i))).map(split) })],
      [one ? 'Supprimer' : `Supprimer les ${ids.length} blocs`, remove, 'danger']]);
  }
  function remove() {
    if (!pickN.size && !pickL.size) return;
    const n = pickN.size, a = pickL.size; many({ cut: [...pickL].map(split), remove: [...pickN] }); pickN.clear(); pickL.clear();
    toast(`${[n && `${n} bloc${n > 1 ? 's' : ''}`, a && `${a} flèche${a > 1 ? 's' : ''}`].filter(Boolean).join(' et ')} : supprimé. Ctrl + Z pour annuler.`);
  }
  const everything = () => { el.forEach((_, i) => pickN.add(i)); lines.forEach((_, k) => pickL.add(k)); mark(); };
  const tidy = () => many({ set: [...[...el.keys()].map(i => [[...base(i), 'pos'], null]), ...[...lines.keys()].map(k => { const [a, b] = split(k); return [[...base(a), 'sends', b, 'bend'], [0, 0]]; })] });
  const addNode = pos => send({ c: 'addBus', pos, name: 'Réseau', output: { kind: 'node', name: 'Nœud' } });
  area.addEventListener('contextmenu', e => { e.preventDefault(); const q = at(e), pos = [snap(q.x), snap(q.y)]; menu({ x: e.clientX, y: e.clientY }, [['Ajouter une entrée ici', () => hooks.addSource(pos)], ['Ajouter une sortie ici', () => hooks.addOutput(pos)], ['Ajouter un nœud ici', () => addNode(pos)], ['Créer une zone ici', () => frameUp({ pos, size: [340, 240] })], ['Tout sélectionner', everything], ['Ranger automatiquement', tidy]]); });

  area.addEventListener('dblclick', e => { if (justOpened() || e.target.closest('.node,g,button,.zone > *')) return; const q = at(e), pos = [snap(q.x), snap(q.y)]; menu({ x: e.clientX, y: e.clientY }, [['Ajouter une entrée ici', () => hooks.addSource(pos)], ['Ajouter une sortie ici', () => hooks.addOutput(pos)]]); });

  // --- sélection au rectangle, déplacement du plan au clic molette
  area.addEventListener('pointerdown', e => {
    if (e.button === 1) { e.preventDefault(); const x = e.clientX + area.scrollLeft, y = e.clientY + area.scrollTop; return hold(area, e, m => { area.scrollLeft = x - m.clientX; area.scrollTop = y - m.clientY; }, () => { }); }
    if (e.target.closest('button,.node')) return; // sinon le plan retient la souris et le bouton ne reçoit pas le clic
    const r = area.getBoundingClientRect(); if (e.button || e.clientX > r.left + area.clientWidth || e.clientY > r.top + area.clientHeight) return;
    e.preventDefault(); area.focus({ preventScroll: true });
    const add = e.shiftKey || e.ctrlKey, N0 = add ? [...pickN] : [], L0 = add ? [...pickL] : [], a = at(e); if (!add) only();
    const pts = new Map([...lines].filter(([, l]) => l.paths[0].getAttribute('d')).map(([k, l]) => { const w = l.paths[0], n = w.getTotalLength(); return [k, Array.from({ length: 25 }, (_, i) => w.getPointAtLength(n * i / 24))]; }));
    hold(area, e, m => {
      const b = at(m), x0 = Math.min(a.x, b.x), x1 = Math.max(a.x, b.x), y0 = Math.min(a.y, b.y), y1 = Math.max(a.y, b.y);
      if (lasso.hidden && x1 - x0 + y1 - y0 < 5) return; lasso.hidden = false;
      Object.assign(lasso.style, { left: x0 * zoom + 'px', top: y0 * zoom + 'px', width: (x1 - x0) * zoom + 'px', height: (y1 - y0) * zoom + 'px' });
      pickN.clear(); pickL.clear(); N0.forEach(i => pickN.add(i)); L0.forEach(k => pickL.add(k));
      for (const [i, p] of P) { const d = dim(i); if (p[0] < x1 && p[0] + d[0] > x0 && p[1] < y1 && p[1] + d[1] > y0) pickN.add(i); }
      for (const [k, q] of pts) if (q.some(p => p.x > x0 && p.x < x1 && p.y > y0 && p.y < y1)) pickL.add(k);
      mark();
    }, () => { lasso.hidden = true; });
  });
  area.addEventListener('wheel', e => { if (!e.ctrlKey) return; e.preventDefault(); scale(zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1)); }, { passive: false });
  const scale = z => { zoom = Math.min(1.6, Math.max(.4, Math.abs(z - 1) < .04 ? 1 : z)); P = place(area.clientWidth); lay(); bar(); };
  area.addEventListener('keydown', e => {
    if (e.target.matches('input')) return;
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (e.key === 'Delete' || e.key === 'Backspace') remove();
    else if (e.key === 'Escape') only();
    else if (e.ctrlKey && e.key.toLowerCase() === 'a') everything();
    else if (e.ctrlKey && /^(Digit|Numpad)0$/.test(e.code)) scale(1);
    else if (d && pickN.size) many({ set: [...pickN].map(i => { const p = P.get(i); return [[...base(i), 'pos'], [Math.max(0, p[0] + d[0] * GRID), Math.max(0, p[1] + d[1] * GRID)]]; }) });
    else return; e.preventDefault();
  });
  function bar() {
    const n = pickN.size, a = pickL.size, t = [n && `${n} bloc${n > 1 ? 's' : ''}`, a && `${a} flèche${a > 1 ? 's' : ''}`].filter(Boolean).join(', ');
    const air = S.cfg.buses.filter(b => b.output.kind === 'net' || b.output.kind === 'group' || S.dev.some(d => d.kind === 'bluetooth' && d.id === b.output.id)), lit = air.some(b => b.on && !S.asleep[b.id]);
    tools.replaceChildren(h('button', { className: 'main', onclick: () => hooks.add() }, 'Ajouter'), air.length ? h('button', { className: 'airb', 'aria-pressed': String(lit), title: `${air.map(b => b.name).join(', ')} : ${lit ? 'tout éteindre' : 'tout allumer'} d’un coup`, onclick: () => send({ c: 'powerAll', id: '', on: !lit }) }, lit ? 'Éteindre le sans-fil' : 'Allumer le sans-fil') : '',
      ...(t ? [h('b', { style: 'margin-left:10px' }, t), a ? h('button', { onclick: e => { const r = e.currentTarget.getBoundingClientRect(); wireMenu({ clientX: r.left, clientY: r.bottom }); } }, a > 1 ? 'Régler les flèches' : 'Régler la flèche') : '', n ? h('button', { onclick: () => { const ids = [...pickN]; frameUp({ ...surround(ids), ids }); } }, 'Entourer d’un cadre') : '', h('button', { className: 'danger', onclick: remove }, 'Supprimer')] : [h('span', { className: 'dim', style: 'margin-left:10px' }, 'Glisse dans le vide pour sélectionner. Clic droit pour modifier.')]),
      h('span', { className: 'grow' }), h('button', { onclick: tidy }, 'Ranger'), h('div', { className: 'seg' }, h('button', { 'aria-label': 'Dézoomer', onclick: () => scale(zoom / 1.15) }, '−'), h('button', { title: 'Revenir à 100 %', onclick: () => scale(1) }, Math.round(zoom * 100) + ' %'), h('button', { 'aria-label': 'Zoomer', onclick: () => scale(zoom * 1.15) }, '+')));
  }

  S.cfg.frames.forEach(zone); S.cfg.strips.forEach(s => node(s, false)); S.cfg.buses.forEach(b => node(b, true));
  for (const s of origins()) for (const b of S.cfg.buses) if (s.sends[b.id]?.on) arrow(s, b);
  let wide = 0; new ResizeObserver(() => { if (area.clientWidth === wide || S.drag) return; wide = area.clientWidth; P = place(wide); lay(); }).observe(area);
  mark(); requestAnimationFrame(() => { P = place(area.clientWidth || innerWidth); lay(); });
  const loud = id => { const n = el.get(id); if (n && S.m.s[id]) flag(n, id); const m = S.m.s[id]; if (m) return Math.max(m[2], m[3]); const b = S.m.b[id]; return b ? Math.max(b[0], b[1]) : -99; };
  root.tick = () => {
    for (const [id, n] of el) (n.lvl ||= n.querySelector('.bar i')).style.transform = `scaleX(${toPos(loud(id)).toFixed(3)})`;
    for (const l of lines.values()) { const hot = !l.g.classList.contains('off') && loud(l.s.id) > -50; if (hot !== l.hot) l.g.classList.toggle('hot', l.hot = hot); }
  };
  return root;
}
