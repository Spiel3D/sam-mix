// Banque de sons. Deux gestes seulement : « Écouter » pour toi, « Envoyer » pour les autres.
import { PALETTE, S, h, send, set, get, knob, K, num, dB, clock, choose, check, confirm, ask, menu, toast, canvas, color, gesture, clamp, hooks, dragging, dialog, flush, eatClick } from './core.js';
import { capture, icon } from './panels.js';
import { editSound, edited } from './editor.js';
import { edge, sizeOf, keepSize, folded, fold } from './layout.js';

let cur = null, q = '', cat = null, target = -18, fresh = [];
const waves = new Map(), queue = [], own = new Set();
let busy = null;
const ICO = {
  ear: '<svg viewBox="0 0 18 18" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><path d="M2.5 11.5V9a6.5 6.5 0 0 1 13 0v2.5"/><rect x="1.8" y="10.3" width="3.6" height="5.7" rx="1.5" fill="currentColor"/><rect x="12.6" y="10.3" width="3.6" height="5.7" rx="1.5" fill="currentColor"/></svg>',
  out: '<svg viewBox="0 0 18 18" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M2 7.2v3.6h2.6L12 14.5v-11L4.6 7.2z" fill="currentColor"/><path d="M14.8 6.2a4 4 0 0 1 0 5.6"/></svg>',
  stop: '<svg viewBox="0 0 18 18" width="17" height="17"><rect x="4" y="4" width="10" height="10" rx="1.5" fill="currentColor"/></svg>',
};
const ico = (k, t) => h('span', { className: 'ico', html: ICO[k] }, t);
const listenOn = () => S.cfg.settings.listen.on;
const listen = id => send({ c: 'listen', id });
const cable = d => /cable|voicemeeter|virtual/i.test(d.name);

// Les formes des sons arrivent une par une, seulement pour ceux qu'on voit.
function ask1() { if (busy || !queue.length) return; busy = queue.shift(); if (waves.has(busy)) { busy = null; return ask1(); } send({ c: 'wave', id: busy }); setTimeout(() => { if (busy) { busy = null; ask1(); } }, 6000); }
function want(id, first) { if (waves.has(id) || busy === id) return; const i = queue.indexOf(id); if (i >= 0) queue.splice(i, 1); first ? queue.unshift(id) : queue.push(id); ask1(); }
hooks.wave = m => { waves.set(m.id, m); if (busy === m.id) busy = null; document.getElementById('p-' + m.id)?.wave?.(); if (m.id === cur) document.getElementById('edit')?.draw?.(); ask1(); };
hooks.shape = id => { want(id, true); return waves.get(id); };
/** Sons tout juste ajoutés : on les montre, et un son seul se fait entendre. */
hooks.added = ids => {
  if (!ids.length) return; fresh = ids; setTimeout(() => fresh = [], 1700); if (S.view !== 'sounds' || document.hidden) return;
  cur = ids[0]; q = ''; cat = null; want(cur, true); hooks.render(); document.getElementById('p-' + cur)?.scrollIntoView({ block: 'center' });
  if (ids.length === 1 && listenOn() && S.cfg.settings.listen.auto) listen(cur);
};

const dur = ms => ms < 59500 ? num(ms / 1000, ms < 9950 ? 1 : 0) + ' s' : clock(ms / 1000);
const L = k => ['settings', 'listen', k];
/** Les deux chemins du son, côte à côte : ce que j'entends, ce que les autres entendent. */
function ways() {
  const s = S.cfg.settings.listen, board = S.cfg.strips.find(x => x.source.kind === 'sounds'), short = n => n.replace(/\s*\(.*$/, '') || n;
  const has = d => s.outs.some(o => o.id === d.id || (o.id !== 'default' && o.name === d.name)), flip = d => { set(L('outs'), has(d) ? s.outs.filter(o => !(o.id === d.id || (o.id !== 'default' && o.name === d.name))) : [...s.outs, { id: d.id, name: d.name }]); };
  const devs = [{ id: 'default', name: 'Sortie par défaut de Windows' }, ...S.dev.filter(d => d.output && !cable(d))];
  const pick = e => menu(e.currentTarget, [h('div', { className: 'pop' }, h('b', {}, 'Où veux-tu écouter ?'), h('span', { className: 'dim' }, 'Coche autant d’appareils que tu veux. Ils jouent ensemble.'), devs.map(d => h('label', { className: 'check' }, h('input', { type: 'checkbox', checked: has(d), onchange: () => flip(d) }), d.name)), h('hr'), check('Écouter tout seul un son que j’ajoute', L('auto')))]);
  const vol = (path, label, off) => { const out = h('output', {}, dB(get(path))), i = h('input', { type: 'range', min: -60, max: 12, step: .5, value: get(path), 'aria-label': label, disabled: off, oninput: e => { set(path, +e.target.value); out.textContent = dB(+e.target.value); }, ondblclick: () => { i.value = 0; set(path, 0); out.textContent = dB(0); } }); return h('label', { className: 'vol', title: label + '. Double-clic : 0 dB.' }, i, out); };
  return h('div', { className: 'ways' },
    h('section', { className: 'way' + (s.on ? '' : ' off') }, h('header', {}, ico('ear'), h('b', {}, 'Écouter'), h('span', { className: 'dim grow cut' }, s.on ? 'Toi seulement' : 'Éteint'), vol(L('volume'), 'Volume de la pré-écoute', !s.on), h('button', { className: 'sw1', role: 'switch', 'aria-checked': String(s.on), 'aria-label': 'Pré-écoute', onclick: () => { set(L('on'), !s.on); if (s.on) send({ c: 'listenStop' }); } })),
      h('div', { className: 'chipz' }, s.outs.map(o => h('button', { 'aria-pressed': 'true', title: `${o.name}. Clique pour l’enlever.`, disabled: !s.on, onclick: () => flip(o) }, o.id === 'default' ? 'Sortie Windows' : short(o.name))), h('button', { className: 'pick', disabled: !s.on, onclick: pick }, s.outs.length ? 'Choisir' : 'Choisir où écouter'))),
    h('section', { className: 'way go' }, h('header', {}, ico('out'), h('b', {}, 'Envoyer'), h('span', { className: 'dim grow cut' }, 'Ce que les autres entendent'), board && vol(['strips', board.id, 'fader'], 'Volume des sons envoyés')),
      h('div', { className: 'chipz' }, board ? S.cfg.buses.map(b => { const on = !!board.sends[b.id]?.on && !board.sends[b.id].mute; return h('button', { c: b.color, 'aria-pressed': String(on), title: on ? 'Les sons partent dans cette sortie. Clique pour arrêter.' : 'Clique pour y envoyer les sons', onclick: () => send({ c: 'link', from: board.id, to: b.id, on: !on }) }, b.name); }) : h('span', { className: 'dim' }, 'Se règle dès ton premier son.'))));
}

export function soundsPage() {
  const all = S.cfg.sounds; if (!all.some(s => s.id === cur)) cur = null;
  const names = [...new Set([...all.map(s => s.group), ...own])].filter(Boolean).sort((a, b) => a.localeCompare(b, 'fr')), loose = all.some(s => !s.group);
  if (cat !== null && cat !== '' && !names.includes(cat)) cat = null;
  const pads = h('div', { id: 'pads', style: `--pw:${sizeOf('pad')?.[0] || 196}px` }), eye = new IntersectionObserver(l => l.forEach(x => { if (x.isIntersecting) { want(x.target.id.slice(2)); eye.unobserve(x.target); } }), { root: pads });
  const fill = () => {
    const f = all.filter(s => (q ? (s.name + ' ' + s.group).toLowerCase().includes(q.toLowerCase()) : cat === null || s.group === cat)), g = new Map();
    for (const s of f) (g.get(s.group) || g.set(s.group, []).get(s.group)).push(s);
    const order = [...g].sort(([a], [b]) => (a === '') - (b === '') || a.localeCompare(b, 'fr')), many = order.length > 1;
    pads.replaceChildren(...order.map(([n, l]) => { const k = 'k:' + n, shut = many && folded(k); return h('section', {}, many && h('button', { className: 'gt', 'aria-expanded': String(!shut), title: shut ? 'Déplier' : 'Replier', onclick: () => fold(k) }, h('i', {}), n || 'Sans catégorie', h('span', { className: 'dim' }, l.length)), !shut && h('div', { className: 'pads' }, l.map(pad))); }),
      ...(f.length ? [] : [h('div', { className: 'empty' }, h('p', {}, q ? `Aucun son ne contient « ${q} ».` : 'Aucun son ici. Glisse-en un depuis une autre catégorie.'))]));
    pads.querySelectorAll('.pad').forEach(e => { e.wave(); eye.observe(e); });
  };
  const select = id => { cur = id; want(id, true); hooks.render(); };
  const pad = s => {
    const key = S.cfg.hotkeys.find(x => x.action === 'sound' && x.target === s.id), lost = S.missing?.includes(s.id), cv = h('canvas'), time = h('span'), a = h('button', { className: 'ear1', title: 'Toi seulement', onclick: e => { e.stopPropagation(); listen(s.id); } }), b = h('button', { className: 'out1', title: 'Pour les autres' });
    // Appuyer envoie tout de suite ; relâcher arrête un son en mode « tant que j'appuie ».
    b.addEventListener('pointerdown', e => { if (e.button) return; e.stopPropagation(); send({ c: 'sound', id: s.id, down: true }); if (s.mode === 'hold') addEventListener('pointerup', () => send({ c: 'sound', id: s.id, down: false }), { once: true }); });
    b.addEventListener('click', e => { e.stopPropagation(); if (!e.detail) send({ c: 'sound', id: s.id, down: true }); });
    const el = h('article', { className: 'pad' + (s.id === cur ? ' cur' : '') + (fresh.includes(s.id) ? ' new' : '') + (lost ? ' lost' : ''), c: s.color, id: 'p-' + s.id, tabIndex: 0, 'aria-label': s.name, title: 'Clique pour régler. Tire vers une catégorie pour ranger.', onclick: () => cur === s.id ? (cur = null, hooks.render()) : select(s.id), onkeydown: e => { if (e.target !== el) return; if (e.key === 'Enter') { e.preventDefault(); select(s.id); } if (e.key === ' ') { e.preventDefault(); listen(s.id); } if (e.key === 'Delete') kill(s); }, oncontextmenu: e => { e.preventDefault(); padMenu(e, s); }, onpointerdown: e => haul(e, el, s) },
      h('header', {}, h('b', { className: 'cut' }, s.name), key && h('kbd', {}, key.label), !lost && h('button', { className: 'edb' + (edited(s) ? ' lit' : ''), title: edited(s) ? `Modifié${s.fx.name ? ' : ' + s.fx.name : ''}. Clique pour éditer.` : 'Éditer : effets, vitesse, hauteur, écho…', 'aria-label': 'Éditer ' + s.name, html: icon('eq'), onclick: e => { e.stopPropagation(); editSound(s.id); } })), h('div', { className: 'wv' }, cv, time),
      lost ? h('div', { className: 'two one' }, h('button', { onclick: e => { e.stopPropagation(); send({ c: 'relinkSound', id: s.id }); } }, 'Fichier perdu : le retrouver')) : h('div', { className: 'two' + (listenOn() ? '' : ' one') }, listenOn() && a, b));
    el.addEventListener('wheel', e => { if (!e.altKey) return; e.preventDefault(); set(['sounds', s.id, 'gain'], +clamp(s.gain - Math.sign(e.deltaY || e.deltaX) * (e.shiftKey ? .1 : 1), -40, 24).toFixed(1)); toast(`${s.name} : ${s.gain > 0 ? '+' : ''}${num(s.gain)} dB`); }, { passive: false });
    let was = '';
    el.wave = (p, r) => {
      const w = waves.get(s.id), st = `${p ?? ''}|${r ?? ''}`; if (p == null && r == null && was === st && el.done) return; was = st;
      const on = p != null, live = r != null; if (el.a !== on) { el.a = on; a.replaceChildren(ico(on ? 'stop' : 'ear', on ? 'Arrêter' : 'Écouter')); a.classList.toggle('live', on); } if (el.b !== live) { el.b = live; b.replaceChildren(ico('out', live ? 'En cours' : 'Envoyer')); b.classList.toggle('live', live); }
      const [x, W, H] = canvas(cv); if (!W || !w) return; el.done = true; x.clearRect(0, 0, W, H);
      const len = w.ms || 1, A = s.start / len, E = (s.end || len) / len, n = Math.floor(W / 4), at = (p ?? r) / len, col = color(s.color), top = w.top ||= Math.max(20, ...w.w);
      for (let i = 0; i < n; i++) { const f = i / n; let m = 0; for (let k = Math.floor(f * w.w.length); k < (i + 1) / n * w.w.length; k++) m = Math.max(m, w.w[k] || 0); const t = Math.max(2, m / top * (H - 2)); x.globalAlpha = f < A || f > E ? .16 : (on || live) && f > at ? .4 : 1; x.fillStyle = col; x.fillRect(i * 4, (H - t) / 2, 2.5, t); } x.globalAlpha = 1;
      const d = (s.end || len) - s.start, tx = w.ms ? dur(d) : ''; if (time.textContent !== tx) time.textContent = tx;
    };
    el.a = el.b = undefined; return el;
  };
  const kill = s => confirm('Enlever ce son ?', s.origin ? `« ${s.name} » quitte ta banque. Ton fichier d’origine n’est pas touché.` : `« ${s.name} » a été enregistré dans Sam Mix : il sera effacé pour de bon.`, 'Enlever', () => send({ c: 'removeSound', id: s.id }));
  const move = (s, g) => { set(['sounds', s.id, 'group'], g); const o = all.find(x => x !== s && x.group === g); if (o) set(['sounds', s.id, 'color'], o.color); flush(); hooks.render(); };
  const padMenu = (e, s) => { const m = menu({ x: e.clientX, y: e.clientY }, [h('div', { className: 'pal' }, PALETTE.map(i => h('button', { c: i, 'aria-label': 'Couleur ' + (i + 1), onclick: () => { m.close(); set(['sounds', s.id, 'color'], i); hooks.render(); } }))),
    ['Éditer', () => editSound(s.id)], ['Régler', () => select(s.id)], ['Renommer', () => ask('Renommer', 'Nom', s.name, 'Renommer', n => { set(['sounds', s.id, 'name'], n); hooks.render(); })], ['Associer une touche', () => bind(s)], ['Volume auto', () => send({ c: 'levelSounds', id: s.id, target })], ['Dupliquer', () => send({ c: 'dupSound', id: s.id })],
    ...names.filter(n => n !== s.group).slice(0, 8).map(n => ['Ranger dans ' + n, () => move(s, n)]), ['Ranger dans une nouvelle catégorie', () => ask('Nouvelle catégorie', 'Nom', '', 'Créer', n => move(s, n))], ['Enlever', () => kill(s), 'danger']]); };
  /** Tire un son vers une catégorie, ou devant un autre son pour changer l'ordre. */
  function haul(e, el, s) {
    if (e.button || e.target.closest('button')) return; const x0 = e.clientX, y0 = e.clientY; let ghost = null, over = null;
    const mv = m => { if (!ghost) { if (Math.hypot(m.clientX - x0, m.clientY - y0) < 8) return; dragging(true); ghost = h('div', { className: 'ghost', c: s.color }, s.name); document.body.append(ghost); el.classList.add('lift'); } ghost.style.left = m.clientX + 12 + 'px'; ghost.style.top = m.clientY + 8 + 'px'; const t = document.elementFromPoint(m.clientX, m.clientY)?.closest('[data-cat],.pad'); if (t !== over) { over?.classList.remove('drop'); over = t === el ? null : t; over?.classList.add('drop'); } };
    const up = m => { removeEventListener('pointermove', mv); removeEventListener('pointerup', up); removeEventListener('pointercancel', up); if (!ghost) return; ghost.remove(); el.classList.remove('lift'); over?.classList.remove('drop'); eatClick(); setTimeout(() => dragging(false));
      if (!over || m.type !== 'pointerup') return; if (over.dataset.cat != null) return move(s, over.dataset.cat); const to = all.findIndex(x => 'p-' + x.id === over.id), from = all.indexOf(s); set(['sounds', s.id, 'group'], all[to].group); set(['sounds', s.id, 'color'], all[to].color); flush(); send({ c: 'moveSound', id: s.id, to: to > from ? to - 1 : to }); };
    addEventListener('pointermove', mv); addEventListener('pointerup', up); addEventListener('pointercancel', up);
  }
  const catMenu = (e, n) => { e.preventDefault(); const l = all.filter(s => s.group === n), m = menu({ x: e.clientX, y: e.clientY }, [h('div', { className: 'pal' }, PALETTE.map(i => h('button', { c: i, 'aria-label': 'Couleur ' + (i + 1), onclick: () => { m.close(); l.forEach(s => set(['sounds', s.id, 'color'], i)); flush(); hooks.render(); } }))), ['Renommer', () => ask('Renommer la catégorie', 'Nom', n, 'Renommer', v => { l.forEach(s => set(['sounds', s.id, 'group'], v)); own.delete(n); if (!l.length) own.add(v); cat = v; flush(); hooks.render(); })], ['Supprimer la catégorie', () => { l.forEach(s => set(['sounds', s.id, 'group'], '')); own.delete(n); cat = null; flush(); hooks.render(); toast('Les sons sont gardés, sans catégorie'); }, 'danger']]); };
  const side = (k, n, c, count) => h('button', { 'aria-current': String(!q && cat === k), 'data-cat': k === null ? null : k, c, onclick: () => { cat = k; q = ''; hooks.render(); }, oncontextmenu: k ? e => catMenu(e, k) : null }, k !== null && h('i', { className: 'dot', style: 'background:var(--c)' }), h('span', { className: 'cut grow' }, n), h('span', { className: 'dim' }, count));
  const left = h('aside', { className: 'cats', style: `width:${sizeOf('sl')?.[0] || 190}px` }, side(null, 'Tous les sons', null, all.length), names.map(n => side(n, n, all.find(s => s.group === n)?.color ?? 11, all.filter(s => s.group === n).length)), loose && names.length ? side('', 'Sans catégorie', 11, all.filter(s => !s.group).length) : null,
    h('button', { className: 'plus', onclick: () => ask('Nouvelle catégorie', 'Nom', '', 'Créer', n => { own.add(n); cat = n; hooks.render(); }) }, 'Nouvelle catégorie'), h('span', { className: 'grow' }), h('label', { className: 'psize dim' }, 'Taille des sons', h('input', { type: 'range', min: 150, max: 340, step: 2, value: sizeOf('pad')?.[0] || 196, oninput: e => { pads.style.setProperty('--pw', e.target.value + 'px'); pads.querySelectorAll('.pad').forEach(p => { p.done = false; p.wave(); }); }, onchange: e => keepSize({ pad: [+e.target.value, 0] }) })));
  const add = () => send({ c: 'addSounds' });
  const none = h('div', { className: 'empty drop0' }, h('h2', {}, 'Ta banque de sons est vide'), h('p', {}, 'Ajoute un fichier : il est copié ici. Ensuite, « Écouter » te le joue à toi seul, « Envoyer » le joue aux autres.'), h('div', { className: 'row' }, h('button', { className: 'main', onclick: add }, 'Ajouter des sons'), h('button', { onclick: () => send({ c: 'addSounds', folder: true }) }, 'Ajouter un dossier'), h('button', { onclick: record }, 'Enregistrer un son')), h('p', {}, 'Tu peux aussi glisser tes fichiers dans la fenêtre.'));
  if (all.length) fill();
  const ed = cur && editor(all.find(s => s.id === cur), names, bind, kill, move);
  const R = S.cfg.settings.replay;
  const root = h('div', { id: 'sounds' }, h('div', { className: 'bar' }, h('button', { className: 'main', onclick: add }, 'Ajouter des sons'), h('button', { onclick: () => send({ c: 'addSounds', folder: true }) }, 'Ajouter un dossier'), h('button', { onclick: record }, h('i', { className: 'recd' }), 'Enregistrer un son'),
    h('div', { className: 'split' }, h('button', { disabled: !R.on, title: 'Garde ce qui vient de se passer', onclick: () => send({ c: 'replay' }) }, 'Garder 30 secondes'), h('button', { 'aria-label': 'Régler les 30 dernières secondes', onclick: replayMenu }, '⋯')), h('span', { className: 'grow' }),
    h('input', { type: 'search', placeholder: 'Chercher un son', value: q, 'data-k': 'q', oninput: e => { q = e.target.value; if (all.length) fill(); } }), h('button', { onclick: e => menu(e.currentTarget, [[-23, 'Doux'], [-18, 'Normal'], [-14, 'Fort']].map(([v, n]) => [n, () => { target = v; send({ c: 'levelSounds', id: '', target }); }])), title: 'Règle chaque son pour qu’ils sonnent tous aussi fort' }, 'Même volume partout'), h('button', { onclick: () => { send({ c: 'soundStop', id: '' }); send({ c: 'listenStop' }); } }, 'Tout arrêter')),
    ways(), all.length ? h('div', { className: 'work' }, left, edge({ className: 'col', title: 'Tire pour changer la largeur' }, () => left.offsetWidth, (x, _, w) => left.style.width = clamp(w + x, 120, 420) + 'px', () => keepSize({ sl: [left.offsetWidth, 0] }), () => keepSize({ sl: null })), pads,
      ed && edge({ className: 'col', title: 'Tire pour changer la largeur' }, () => ed.offsetWidth, (x, _, w) => ed.style.width = clamp(w - x, 280, 760) + 'px', () => keepSize({ sr: [ed.offsetWidth, 0] }), () => keepSize({ sr: null })), ed) : none);
  root.tick = () => {
    const pre = new Map(S.m.pp), out = new Map(S.m.pl);
    for (const s of all) { const e = document.getElementById('p-' + s.id); if (e) e.wave(pre.get(s.id), out.get(s.id)); }
    ed?.tick(pre.get(cur), out.get(cur));
  };
  requestAnimationFrame(() => root.tick()); return root;
}
const bind = s => capture((keys, label) => { set(['hotkeys'], [...S.cfg.hotkeys.filter(x => !(x.action === 'sound' && x.target === s.id)), { id: '', keys, label, action: 'sound', target: s.id, bus: '', value: 3 }]); });
const srcs = () => [...S.cfg.strips, ...S.cfg.buses];
function replayMenu(e) {
  const p = ['settings', 'replay'], r = get(p), auto = !r.from.length;
  menu(e.currentTarget, [h('div', { className: 'pop' }, check('Garder les 30 dernières secondes en mémoire', [...p, 'on']), h('span', { className: 'dim' }, 'Rien n’est écrit sur le disque tant que tu ne cliques pas.'), h('b', {}, 'Ce qui est gardé'), h('label', { className: 'check' }, h('input', { type: 'checkbox', checked: auto, onchange: () => set([...p, 'from'], []) }), 'Ce que j’entends et mon micro'),
    srcs().map(c => h('label', { className: 'check' }, h('input', { type: 'checkbox', checked: r.from.includes(c.id), onchange: x => set([...p, 'from'], x.target.checked ? [...get(p).from, c.id] : get(p).from.filter(i => i !== c.id)) }), c.name)))]);
}
/** Enregistre un son depuis le micro, une appli ou une sortie. */
export function record() {
  let src = S.cfg.strips.find(s => s.source.kind === 'device')?.id || srcs()[0]?.id, t0 = 0, timer = 0;
  const list = h('div', { className: 'chipz' }), time = h('b', { className: 'big' }, '0:00'), lvl = h('i'), go = h('button', { className: 'recb', onclick: () => t0 ? stop(false) : start() }), hint = h('p', { className: 'dim' });
  const draw = () => { list.replaceChildren(...srcs().map(c => h('button', { c: c.color, 'aria-pressed': String(c.id === src), disabled: !!t0, onclick: () => { src = c.id; draw(); } }, c.name))); go.replaceChildren(h('i'), t0 ? 'Arrêter et garder' : 'Enregistrer'); go.classList.toggle('live', !!t0); hint.textContent = t0 ? 'Le silence au début et à la fin sera coupé.' : 'Choisis ce que tu veux enregistrer. Les effets de ce canal sont compris.'; };
  const start = () => { send({ c: 'capStart', src }); t0 = performance.now(); draw(); };
  const stop = drop => { if (!t0) return; t0 = 0; send({ c: 'capStop', drop }); d.close(); };
  const d = dialog('Enregistrer un son', h('div', { className: 'recbox' }, list, time, h('div', { className: 'load' }, lvl), go, hint), c => h('button', { onclick: c }, 'Annuler'));
  timer = setInterval(() => { const v = S.m.s[src] || S.m.b[src], p = v ? Math.max(v[0], v[1]) : -60; lvl.style.width = clamp((p + 60) / 60, 0, 1) * 100 + '%'; if (t0) time.textContent = clock((performance.now() - t0) / 1000); }, 60);
  d.addEventListener('close', () => { clearInterval(timer); if (t0) { t0 = 0; send({ c: 'capStop', drop: true }); } }); draw();
}
function editor(s, names, bind, kill, move) {
  const p = k => ['sounds', s.id, k], cv = h('canvas', { 'aria-label': 'Forme du son. Tire les bords pour couper le début ou la fin, les ronds pour le fondu.', title: 'Bords : couper. Ronds : fondu au début et à la fin.' }), info = h('span', { className: 'dim' });
  const len = () => waves.get(s.id)?.ms || 0; let W = 1, which = null;
  const draw = (a1, b1) => {
    const [x, w, t] = canvas(cv), v = waves.get(s.id), all = len(); W = w; x.clearRect(0, 0, w, t); if (!all) { x.fillStyle = '#a3adbb'; x.font = '500 14px Sofia'; x.fillText(v ? 'Fichier illisible' : 'Lecture du fichier…', 12, t / 2); return; }
    const a = get(p('start')) / all * w, e = (get(p('end')) || all) / all * w, fi = get(p('fadeIn')) / all * w, fo = get(p('looped')) ? 0 : get(p('fadeOut')) / all * w, bell = v => (v = clamp(v, 0, 1)) * v * (3 - 2 * v), env = X => (fi ? bell((X - a) / fi) : 1) * (fo ? bell((e - X) / fo) : 1), col = color(s.color), n = v.w.length;
    v.w.forEach((q, i) => { const X = i / n * w, H = Math.max(1, q / 254 * (t - 12) * (X >= a && X <= e ? env(X) : 1)); x.fillStyle = X >= a && X <= e ? col : '#4b5563'; x.fillRect(X, (t - H) / 2, w / n + .4, H); });
    x.fillStyle = '#ffffff14'; x.fillRect(0, 0, a, t); x.fillRect(e, 0, w - e, t); x.fillStyle = '#fff';
    for (const [X, d] of [[a, 1], [e, -1]]) { x.fillRect(clamp(X - 1.5, 0, w - 3), 0, 3, t); x.beginPath(); x.moveTo(X, t); x.lineTo(X + 11 * d, t); x.lineTo(X, t - 13); x.fill(); }
    // Fondus : la courbe, et le rond à tirer en haut.
    x.strokeStyle = '#f3efe4'; x.lineWidth = 1.5; for (const [z, f, d] of [[a, fi, 1], [e, fo, -1]]) if (f) { x.beginPath(); for (let i = 0; i <= 24; i++) x.lineTo(z + d * f * i / 24, t - 3 - bell(i / 24) * (t - 14)); x.stroke(); }
    for (const X of dots()) { x.beginPath(); x.arc(X, 11, 7, 0, 7); x.fillStyle = '#f3efe4'; x.fill(); x.beginPath(); x.arc(X, 11, 3, 0, 7); x.fillStyle = col; x.fill(); }
    for (const pos of [a1, b1]) if (pos != null) x.fillRect(pos / all * w, 0, 2, t);
    info.textContent = `Joue ${dur((get(p('end')) || all) - get(p('start')))} sur ${dur(all)}`;
  };
  const dots = () => { const all = len(), a = get(p('start')) / all * W, e = (get(p('end')) || all) / all * W, m = (a + e) / 2; return [clamp(a + Math.max(12, get(p('fadeIn')) / all * W), Math.min(9, m), Math.max(m - 8, 9)), clamp(e - Math.max(12, get(p('fadeOut')) / all * W), Math.min(m + 8, W - 9), W - 9)]; };
  const grab = e => { const r = cv.getBoundingClientRect(), X = e.clientX - r.left, d = dots().map(q => Math.abs(q - X)); return e.clientY - r.top < 26 && Math.min(...d) < 15 ? (d[0] < d[1] ? 'fadeIn' : 'fadeOut') : null; };
  cv.addEventListener('pointermove', e => { cv.style.cursor = grab(e) ? 'grab' : 'ew-resize'; });
  const to = e => { const all = len(), X = clamp((e.clientX - cv.getBoundingClientRect().left) / W * all, 0, all); const from = get(p('start')), till = get(p('end')) || all;
    if (which === 'fadeIn' || which === 'fadeOut') { const v = which === 'fadeIn' ? X - from : till - X, px = all / W; set(p(which), v < 13 * px ? 0 : Math.round(Math.min(v, 5000, (till - from) / 2) / 10) * 10); fades.forEach(k => k.draw()); } else if (which === 'start') set(p('start'), Math.round(Math.min(X, (s.end || all) - 30))); else set(p('end'), X > all - 5 ? 0 : Math.round(Math.max(X, s.start + 30))); draw(); };
  gesture(cv, e => { const all = len(); if (!all) return false; const X = (e.clientX - cv.getBoundingClientRect().left) / W * all; which = grab(e) || (Math.abs(X - s.start) < Math.abs(X - (s.end || all)) ? 'start' : 'end'); to(e); }, to);
  const fades = [knob('Fondu début', p('fadeIn'), { ...K.ms(0, 5000, 0), step: 10, small: true }, () => draw()), knob('Fondu fin', p('fadeOut'), { ...K.ms(0, 5000, 0), step: 10, small: true }, () => draw())];
  const key = S.cfg.hotkeys.find(x => x.action === 'sound' && x.target === s.id), field = (n, ...k) => h('div', { className: 'field' }, h('span', {}, n), ...k);
  const box = h('aside', { id: 'edit', c: s.color, style: `width:${sizeOf('sr')?.[0] || 360}px` },
    h('div', { className: 'row' }, h('input', { type: 'text', value: s.name, 'aria-label': 'Nom', className: 'grow name', maxLength: 60, onchange: e => { set(p('name'), e.target.value); hooks.render(); } }), h('button', { className: 'bare', 'aria-label': 'Fermer les réglages du son', title: 'Fermer', onclick: () => { cur = null; hooks.render(); } }, '✕')),
    cv, h('div', { className: 'row' }, info, h('span', { className: 'grow' }), h('button', { onclick: () => { set(p('start'), 0); set(p('end'), 0); draw(); } }, 'Tout reprendre')),
    h('button', { className: 'edc', onclick: () => editSound(s.id) }, h('span', { html: icon('eq') }), h('b', {}, 'Éditer'), h('span', { className: 'dim' }, edited(s) ? s.fx.name || 'Son modifié' : 'Effets, vitesse, hauteur, écho')),
    h('div', { className: 'knobs' }, knob('Volume', p('gain'), { ...K.db(-40, 24), small: true }), fades, h('button', { title: 'Le met au même volume que les autres', onclick: () => send({ c: 'levelSounds', id: s.id, target }) }, 'Volume auto')),
    field('Si je rappuie pendant qu’il joue', choose([['restart', 'Il recommence'], ['toggle', 'Il s’arrête'], ['overlap', 'Il se superpose'], ['hold', 'Il joue tant que j’appuie']], s.mode, v => { set(p('mode'), v); })),
    h('div', { className: 'row wrap', style: 'gap:8px 20px' }, check('En boucle', p('looped')), check('Coupe les autres sons', p('alone'))),
    field('Catégorie', choose([['', 'Aucune'], ...names.map(n => [n, n]), ['\n', 'Nouvelle…']], s.group, v => v === '\n' ? ask('Nouvelle catégorie', 'Nom', '', 'Créer', n => move(s, n)) : move(s, v))),
    field('Touche du clavier', h('div', { className: 'row' }, h('button', { className: 'grow', onclick: () => bind(s) }, key ? key.label : 'Associer une touche'), key && h('button', { className: 'bare', onclick: () => { set(['hotkeys'], S.cfg.hotkeys.filter(x => x !== key)); } }, 'Enlever'))),
    field('Couleur', h('div', { className: 'pal' }, PALETTE.map(i => h('button', { c: i, 'aria-label': 'Couleur ' + (i + 1), 'aria-pressed': String(s.color === i), onclick: () => { set(p('color'), i); hooks.render(); } })))),
    h('div', { className: 'row' }, h('button', { onclick: () => send({ c: 'dupSound', id: s.id }) }, 'Dupliquer'), h('button', { className: 'danger', onclick: () => kill(s) }, 'Enlever de la banque')));
  let last = ''; box.tick = (a, b) => { const k = `${a}|${b}|${cv.clientWidth}`; if (k !== last) { last = k; draw(a, b); } }; box.draw = () => draw(); want(s.id, true);
  return box;
}
