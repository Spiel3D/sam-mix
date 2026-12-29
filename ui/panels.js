// Chaîne de traitement du canal choisi, puis les pages Sauvegardes, Raccourcis et Réglages.
import { PALETTE, COLORS, THEMES, applyLook, S, h, send, set, get, chan, strip, bus, voice, listOf, knob, K, num, dB, hz, ms, press, check, choose, field, dialog, ask, confirm, menu, toast, canvas, color, clamp, hooks, refresh, flush, dragging, gesture, WELL, tune, eatClick } from './core.js';
import { eqPanel } from './eq.js';
import { cards, fold, shrink, folded, keepSize } from './layout.js';
import { PRESETS, OFF } from './presets.js';
import { trial, autoMic } from './voix.js';

const pct = (def, max) => K.pct(def, max);
// Chaque traitement : libellé, explication, boutons, indice du vumètre de réduction.
const FX = {
  aec: ['Anti-écho', 'Pour ceux qui écoutent sur des enceintes : retire de ton micro ce qu’elles jouent. Il apprend ta pièce en une demi-minute. Inutile avec un casque.', [['amount', 'Force', pct(70)]]],
  howl: ['Anti-larsen', 'Repère un sifflement qui s’installe et le coupe avec un filtre très étroit. La coupure s’efface après 45 s de calme.', [['sense', 'Réactivité', pct(50)]]],
  denoise: ['Bruit', 'Enlève ventilateur, clavier et souffle grâce à un petit réseau de neurones. Ajoute 20 ms.', [['amount', 'Force', pct(100)]]],
  gate: ['Porte', 'Coupe le micro quand tu ne parles pas.', [['threshold', 'Seuil', K.db(-80, 0, -45)], ['range', 'Atténuation', K.db(-80, 0, -40)], ['attack', 'Ouverture', K.ms(.1, 100, 2)], ['hold', 'Maintien', K.ms(0, 2000, 120)], ['release', 'Fermeture', K.ms(5, 3000, 150)]], 4],
  pitch: ['Hauteur', 'Change la hauteur d’une musique. Pour un micro, prends plutôt « Voix ».', [['semis', 'Demi-tons', { min: -12, max: 12, def: 0, step: .5, fmt: v => (v > 0 ? '+' : '') + num(v) }]]],
  eq: ['Égaliseur'],
  deess: ['Dé-esseur', 'Adoucit les « s » et les « ch » qui sifflent.', [['threshold', 'Seuil', K.db(-60, 0, -32)], ['freq', 'Fréquence', K.hz(2000, 12000, 6000)], ['range', 'Maximum', K.db(-24, 0, -10)]], 6],
  comp: ['Compresseur', 'Rapproche les passages forts et les passages faibles.', [['threshold', 'Seuil', K.db(-60, 0, -22)], ['ratio', 'Rapport', { min: 1, max: 20, def: 3, log: true, fmt: v => num(v) + ':1' }], ['knee', 'Douceur', K.db(0, 24, 6)], ['attack', 'Attaque', K.ms(.1, 200, 8)], ['release', 'Retour', K.ms(5, 2000, 120)], ['makeup', 'Gain final', K.db(0, 24, 0)], ['mix', 'Dosage', pct(100)]], 5],
  level: ['Niveau auto', 'Suit ta voix et la garde au même volume, que tu sois près ou loin du micro.', [['target', 'Cible', K.db(-40, -6, -20)], ['max', 'Correction', K.db(0, 24, 12)], ['speed', 'Vitesse', K.ms(100, 10000, 1500)]], 8],
  sat: ['Saturation', 'Ajoute du grain et de la chaleur, sans monter le volume.', [['drive', 'Grain', pct(25)]]],
  width: ['Largeur', '0 % : mono. 100 % : intact. 200 % : très large.', [['amount', 'Largeur', pct(100, 200)]]],
  echo: ['Écho', 'Répète le son.', [['mix', 'Dosage', pct(25)], ['time', 'Temps', K.ms(1, 1900, 320)], ['feedback', 'Répétitions', pct(30, 95)], ['tone', 'Clarté', K.hz(200, 20000, 6000)]]],
  reverb: ['Réverb', 'Place le son dans une pièce, petite ou immense.', [['mix', 'Dosage', pct(20)], ['size', 'Taille', pct(50)], ['damp', 'Étouffement', pct(40)], ['pre', 'Pré-retard', K.ms(0, 190, 15)]]],
  delay: ['Retard', 'Fait patienter cette sortie pour l’accorder à une autre : enceintes et casque Bluetooth, son et image.'],
  limiter: ['Limiteur', 'Le son ne dépasse jamais ce plafond. Protège tes oreilles et évite la saturation sur Discord.', [['ceiling', 'Plafond', K.db(-24, 0, -1)], ['release', 'Retour', K.ms(5, 1000, 80)]], 2],
};
const CH_OPT = [['stereo', 'Stéréo'], ['mono', 'Mono (gauche + droite)'], ['left', 'Gauche seule, des deux côtés'], ['right', 'Droite seule, des deux côtés'], ['swap', 'Gauche et droite inversées']];
// Voix et anti-larsen concernent les micros, Hauteur la musique : on n'affiche que l'utile.
const mic = c => ['device', 'vban'].includes(c.source.kind);
// Les effets d'un canal, une petite page par famille. Les voix ne concernent que les micros, la hauteur que le reste.
const FAMILIES = [['Nettoyage', ['howl', 'aec', 'denoise', 'gate']], ['Voix et couleur', ['voice', 'pitch', 'deess', 'sat']], ['Volume', ['comp', 'level', 'duck', 'limiter']], ['Espace', ['width', 'delay', 'echo', 'reverb']]];
const ROUTE = ['input', 'output', 'sends', 'recv'];
let page = 'Nettoyage';
const shown = (c, t) => { const st = !!strip(c.id); return { input: st, sends: st, output: !st, recv: !st, voice: st && (mic(c) || !!c.voice), howl: st && (mic(c) || c.howl.on), aec: st && (mic(c) || c.aec.on), pitch: st && (!mic(c) || c.pitch.on), duck: st }[t] ?? t in c; };
const isOn = (c, t) => t === 'voice' ? !!c.voice : t === 'duck' ? c.duck.on && !c.duckKey && S.cfg.settings.ducking : t === 'delay' ? c.delay > 0 : c[t]?.on;
/** Allume un effet. L'anti-écho ne sert qu'une entrée à la fois : il quitte les autres. */
function light(c, base, t, v) { if (t === 'aec' && v) for (const o of S.cfg.strips) if (o.id !== c.id && o.aec.on) { set(['strips', o.id, 'aec', 'on'], false); toast(`L’anti-écho sert une seule entrée à la fois : il quitte ${o.name}`, 'warn'); } set([...base, t, 'on'], v); }
const NAME = t => FX[t]?.[0] || { voice: 'Voix', input: 'Entrée', sends: 'Envois', duck: 'Baisse auto', output: 'Sortie', recv: 'Reçoit' }[t];

export function selected() {
  const c = chan(S.sel); if (!c) return h('section', { id: 'sel' });
  const look = S.cfg.settings.look, rank = n => { const i = look.rack.indexOf(n); return i < 0 ? 99 : i; }, isMic = strip(c.id) && mic(c);
  const base = [listOf(c.id), c.id], fam = [...FAMILIES].sort((a, b) => rank(a[0]) - rank(b[0])).map(([n, l]) => [n, l.filter(t => shown(c, t) && !look.hiddenMods.includes(t))]).filter(f => f[1].length);
  // Quatre vues : l'égaliseur, une page d'effets, un seul effet en grand, où va le son.
  if (S.focus) { if (ROUTE.includes(S.focus)) S.tab = 'route'; else { const f = FAMILIES.find(f => f[1].includes(S.focus)); if (f) { S.tab = 'rack'; page = f[0]; } } }
  if (!['eq', 'route'].includes(S.tab) && !(canOpen(S.tab) && shown(c, S.tab))) S.tab = 'rack';
  const t = S.tab, go = n => { S.tab = n; hooks.panel(); }, open = canOpen(t) && FAMILIES.find(f => f[1].includes(t))?.[0];
  if (open) page = open; const cur = fam.find(f => f[0] === page) || fam[0];
  let body;
  if (t === 'eq') body = eqPanel(c.id);
  else if (t === 'route') body = routeView(c, base);
  else if (open) body = panel(c, base, t, go, true);
  else {
    const list = cur?.[1] || [], live = [];
    body = list.length ? cards(list.map(t => { const el = folded('m:' + t) ? null : panel(c, base, t, go); if (el) live.push(el); return { key: 'm:' + t, id: t, name: NAME(t), w: room(t), on: isOn(c, t), icon: icon(t), el }; }), 170) : h('div', { className: 'empty' }, h('p', {}, 'Tous les effets de cette page sont masqués.'), h('button', { onclick: e => rackMenu(e.currentTarget) }, 'Choisir les effets affichés'));
    body.tick = () => { for (const m of live) m.tick?.(); };
    if (S.focus) { const f = S.focus; requestAnimationFrame(() => { const m = body.querySelector(`[data-fx="${f}"]`); if (m) { m.scrollIntoView({ block: 'nearest', inline: 'nearest' }); m.classList.add('look'); setTimeout(() => m.classList.remove('look'), 1500); } }); }
  }
  S.focus = null;
  const tab = (k, n) => h('button', { className: 'fam', 'aria-current': String(k === 'rack' ? t !== 'eq' && t !== 'route' : t === k), onclick: () => go(k) }, n);
  setTimeout(quiet);
  const root = h('section', { id: 'sel', c: c.color, 'aria-label': `Réglages de ${c.name}` },
    h('div', { id: 'chain' }, h('div', { className: 'who' }, h('span', { className: 'cut' }, c.name)), tab('eq', 'Égaliseur'), tab('rack', 'Effets'), tab('route', 'Où va le son'), h('span', { className: 'grow' }),
      t === 'eq' && press(c.eq.on ? 'Égaliseur allumé' : 'Égaliseur éteint', c.eq.on, () => { set([...base, 'eq', 'on'], !c.eq.on); hooks.panel(); }, { className: 'ear eqon' }),
      isMic && h('button', { className: 'fam', title: 'Tu parles 10 secondes, Sam Mix règle le gain, le bruit, la porte, l’égaliseur et le compresseur', onclick: () => autoMic(c) }, 'Réglage auto'),
      isMic && h('button', { className: 'fam', title: 'T’enregistre 5 secondes, puis te les rejoue en boucle pendant que tu règles tes effets', onclick: () => trial(c) }, 'Tester ma voix'),
      h('button', { className: 'fam', onclick: () => gallery(c) }, 'Préréglages'),
      h('button', { className: 'fam', 'aria-pressed': String(!!S.full), title: S.full ? 'Remontrer les tranches (Échap)' : 'Cacher les tranches pour voir en grand', onclick: () => { S.full = !S.full; document.getElementById('mix')?.classList.toggle('full', S.full); hooks.panel(); } }, S.full ? 'Quitter le plein écran' : 'Plein écran')),
    h('div', { id: 'body', className: t === 'eq' ? '' : 'paged' }, t !== 'eq' && t !== 'route' && h('nav', { className: 'pages', 'aria-label': 'Pages d’effets' }, fam.map(([n, l]) => h('button', { 'aria-current': String(n === cur?.[0]), title: 'Tire pour déplacer cette page', 'data-fam': n, onpointerdown: slideFamily, onclick: () => { page = n; go('rack'); } }, n, l.some(t => isOn(c, t)) && h('i', { className: 'lit', title: l.filter(t => isOn(c, t)).map(NAME).join(', ') + (l.filter(t => isOn(c, t)).length > 1 ? ' allumés' : ' allumé') }))), h('span', { className: 'grow' }), h('button', { className: 'more', title: 'Choisir les effets affichés', onclick: e => rackMenu(e.currentTarget) }, 'Effets affichés')), body));
  root.tick = () => body.tick?.();
  return root;
}
const canOpen = t => (!!FX[t] && t !== 'eq') || t === 'voice' || t === 'duck';
/** Place de départ d'une carte, selon son nombre de boutons. */
const room = t => ({ input: 560, output: 560, sends: 480, recv: 480, voice: 430, duck: 330, delay: 440, aec: 300, howl: 250, denoise: 260, gate: 430 })[t] || [0, 210, 240, 280, 340, 380, 430, 480][FX[t][2].length];
/** Tire l'onglet d'une page d'effets pour la ranger ailleurs. */
function slideFamily(e) {
  if (e.button) return; const me = e.currentTarget, all = [...me.parentNode.querySelectorAll('[data-fam]')], x0 = e.clientX; let at = null, on = false;
  const clear = () => all.forEach(n => n.classList.remove('left', 'right'));
  const mv = m => { if (!on && Math.abs(m.clientX - x0) < 7) return; if (!on) { on = true; me.setPointerCapture(e.pointerId); dragging(true); me.classList.add('lift'); } me.style.transform = `translateX(${m.clientX - x0}px)`; clear(); at = null;
    for (const n of all) { if (n === me) continue; const r = n.getBoundingClientRect(); if (m.clientX > r.left && m.clientX < r.right) { const after = m.clientX > r.left + r.width / 2; n.classList.add(after ? 'right' : 'left'); at = [n.dataset.fam, after]; } } };
  const up = m => { removeEventListener('pointermove', mv); removeEventListener('pointerup', up); removeEventListener('pointercancel', up); if (!on) return; clear(); me.classList.remove('lift'); me.style.transform = ''; eatClick();
    if (at && m.type === 'pointerup') { const l = S.cfg.settings.look.rack.filter(n => FAMILIES.some(f => f[0] === n)); for (const [n] of FAMILIES) if (!l.includes(n)) l.push(n); const mine = me.dataset.fam, r = l.filter(n => n !== mine); r.splice(r.indexOf(at[0]) + (at[1] ? 1 : 0), 0, mine); set(['settings', 'look', 'rack'], r); hooks.panel(); }
    dragging(false); };
  addEventListener('pointermove', mv); addEventListener('pointerup', up); addEventListener('pointercancel', up);
}
function rackMenu(at) {
  const p = ['settings', 'look', 'hiddenMods'];
  menu(at, [h('div', { className: 'pop' }, h('b', {}, 'Effets affichés'), h('span', { className: 'dim' }, 'Un effet masqué garde son réglage.'), FAMILIES.flatMap(f => f[1]).map(t => h('label', { className: 'check' }, h('input', { type: 'checkbox', checked: !get(p).includes(t), onchange: e => { set(p, e.target.checked ? get(p).filter(x => x !== t) : [...get(p), t]); hooks.panel(); } }), NAME(t)))),
    ['Remettre tailles et ordre d’origine', () => { set(p, []); set(['settings', 'look', 'rack'], []); set(['settings', 'look', 'folded'], S.cfg.settings.look.folded.filter(k => !k.startsWith('m:'))); keepSize(Object.fromEntries(Object.keys(S.cfg.settings.look.sizes).filter(k => k.startsWith('m:')).map(k => [k, null]))); hooks.panel(); }]]);
}
const kindOf = c => !strip(c.id) ? 'out' : mic(c) ? 'mic' : 'app';
/** Tous les préréglages. Un clic l'applique : la fenêtre reste ouverte pour en essayer plusieurs. */
export function gallery(c) {
  const k = kindOf(c), sets = k === 'out' ? ['out'] : k === 'mic' ? ['mic', 'app'] : ['app', 'mic'], keys = Object.keys(OFF[k]);
  const before = structuredClone(Object.fromEntries([...keys, 'howl', 'voice', 'compFirst'].filter(x => x in c).map(x => [x, c[x]])));
  let cat = Object.keys(PRESETS[k])[0], used = null, find = '';
  const cats = h('nav', { className: 'side' }), list = h('div', { className: 'tiles' }), put = (v, id) => { used = id; send({ c: 'merge', id: c.id, v }); draw(); };
  const tile = (id, n, d, v, own) => h('button', { 'aria-pressed': String(used === id), onclick: () => put(own ? v : { ...OFF[k], ...v }, id) }, h('b', {}, n), h('span', { className: 'dim' }, d), own && h('span', { className: 'kill', role: 'button', title: 'Supprimer ce préréglage', onclick: e => { e.stopPropagation(); set(['presets'], S.cfg.presets.filter(p => p.id !== own)); flush(); draw(); } }, '✕'));
  const mine = () => S.cfg.presets.filter(p => (p.kind === 'out') === (k === 'out'));
  const draw = () => {
    cats.replaceChildren(...[['Les miens', mine().length], ...sets.flatMap(s => Object.keys(PRESETS[s]))].flat().filter(x => typeof x === 'string').map(n => h('button', { 'aria-current': String(!find && n === cat), onclick: () => { cat = n; find = q.value = ''; draw(); } }, n)));
    const all = sets.flatMap(s => Object.entries(PRESETS[s]).flatMap(([g, l]) => l.map(p => [g, ...p]))), hit = find ? all.filter(p => (p[0] + p[1] + p[2]).toLowerCase().includes(find)) : all.filter(p => p[0] === cat), own = mine().filter(p => find ? p.name.toLowerCase().includes(find) : cat === 'Les miens');
    list.replaceChildren(...own.map(p => tile(p.id, p.name, 'Mon préréglage', p.v, p.id)), ...hit.map(([g, n, d, v]) => tile(g + n, n, d, v)), ...(own.length + hit.length ? [] : [h('p', { className: 'dim' }, find ? `Rien pour « ${find} ».` : 'Règle tes effets comme tu veux, puis clique « Enregistrer mes réglages actuels ».')]));
  };
  const q = h('input', { type: 'search', placeholder: 'Chercher', oninput: e => { find = e.target.value.trim().toLowerCase(); draw(); } });
  const save = () => { const cur = chan(c.id), v = structuredClone(Object.fromEntries(keys.filter(x => x in cur).map(x => [x, cur[x]]))); ask('Enregistrer mes réglages', 'Nom du préréglage', '', 'Enregistrer', name => { set(['presets'], [...S.cfg.presets, { id: '', name, kind: k, v }]); flush(); cat = 'Les miens'; setTimeout(draw, 250); }); };
  const d = dialog('Préréglages pour ' + c.name, h('div', { className: 'gallery' }, h('div', { className: 'left' }, q, cats), list), x => [h('button', { onclick: save }, 'Enregistrer mes réglages actuels'), h('span', { className: 'grow' }), h('button', { onclick: () => put(OFF[k], 'off') }, 'Tout éteindre'), h('button', { onclick: () => put(before, null) }, 'Revenir comme avant'), h('button', { className: 'main', onclick: x }, 'Garder')]);
  d.classList.add('large'); draw(); q.blur();
}
// Un dessin par effet, pour le reconnaître d'un coup d'œil.
const ICONS = {
  eq: 'M4 2.500v5M4 11.500v4M9 2.500v2M9 8.500v7M14 2.500v7M14 13.500v2M2.300 9.500h3.400M7.300 6.500h3.400M12.300 11.500h3.400',
  aec: 'M3 7v4h2.500L9 14V4L5.500 7zM12 7c.9 1.200.9 2.800 0 4M1.500 16.500l15-15', delay: 'M9 5v4.300l3 1.700M15.500 9a6.500 6.500 0 1 1-13 0 6.500 6.500 0 0 1 13 0z',
  howl: 'M1.5 9h3.7L7.4 3l3.2 12 2.2-6h3.7', denoise: 'M2.5 8v2M5.7 5.5v7M9 2.5v13M12.3 5.5v7M15.5 8v2', gate: 'M4.5 15.5v-13h9v13M2 15.5h14M10.6 8.7v1.2', deess: 'M12.8 5.4C12.1 3.9 10.7 3 9 3 6.900 3 5.300 4.200 5.300 5.900c0 3.900 7.600 2.300 7.600 6.200C12.900 13.900 11.200 15 9.100 15c-1.900 0-3.500-.9-4.100-2.500',
  voice: 'M9 2a2.600 2.600 0 0 1 2.600 2.600v4a2.600 2.600 0 0 1-5.200 0v-4A2.600 2.600 0 0 1 9 2zM3.900 8.700a5.100 5.100 0 0 0 10.200 0M9 13.800V16', pitch: 'M6.500 13.500V4.200l8-1.700v9.300M6.500 13.500a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM14.500 11.800a2 2 0 1 1-4 0 2 2 0 0 1 4 0z', sat: 'M1.500 14.500c5 0 4.500-11 9-11h6',
  comp: 'M9 1.500v5M6.800 4.500L9 6.700l2.200-2.200M9 16.500v-5M6.800 13.500L9 11.300l2.200 2.200M2.500 9h13', level: 'M2 3h14M4 15V7M9 15V7M14 15V7', duck: 'M2 4.500h4l3 8 3-8h4M7 15.500h4', limiter: 'M2 3.500h14M9 15.500v-8M5.800 10.700L9 7.500l3.200 3.200', width: 'M1.500 9h15M4.800 5.700L1.500 9l3.300 3.300M13.200 5.700L16.500 9l-3.300 3.300',
  echo: 'M3 3v12M7 5.500v7M11 7v4M15 8.300v1.400', reverb: 'M2 14.500a7 7 0 0 1 14 0M5.500 14.500a3.500 3.500 0 0 1 7 0M9 14.500v.1', input: 'M1.500 9h9M7.300 5.800L10.500 9l-3.200 3.200M14.500 2.500v13', output: 'M3.500 2.500v13M7 9h9M12.800 5.800L16 9l-3.200 3.200', sends: 'M2 9h5l4-5h5M7 9l4 5h5', recv: 'M16 9h-5L7 4H2M11 9l-4 5H2',
};
export const icon = t => `<svg viewBox="0 0 18 18" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="${ICONS[t]}"/></svg>`;
const ABOUT = t => FX[t]?.[1] || { duck: 'Baisse tout seul quand quelqu’un parle.', voice: 'Change ta voix.', input: 'D’où vient le son.', output: 'L’appareil qui joue le son.', sends: 'Vers quelles sorties part ce canal.', recv: 'Quelles entrées arrivent ici.' }[t] || '';
let fxClip = null, lastDelay = 40, ticking = null;
/** En-tête d'un module : voyant, nom, et de quoi l'ouvrir en grand. */
function head(c, base, t, big, small) {
  const can = FX[t] || t === 'voice' || t === 'duck', on = isOn(c, t);
  const flip = () => { if (t === 'delay') { if (c.delay) lastDelay = c.delay; set([...base, 'delay'], c.delay ? 0 : lastDelay); return hooks.panel(); } if (t === 'voice') { const last = c.voice ? '' : lastVoice; if (!c.voice && !last) return big(); return useVoice(c, last); } if (t === 'duck' && !S.cfg.settings.ducking) return toast('La baisse auto est coupée partout, dans la page Effets actifs', 'warn'); light(c, base, t, !c[t].on); hooks.panel(); };
  const all = FX[t]?.[2], ctx = e => { e.preventDefault(); e.stopPropagation(); menu(e.type === 'click' ? e.currentTarget : { x: e.clientX, y: e.clientY }, [
    small && ['Réduire', () => fold('m:' + t)], can && [on ? 'Éteindre' : 'Allumer', flip], big && ['Ouvrir en grand', big], all && ['Remettre les réglages d’origine', () => merge(c.id, { [t]: Object.fromEntries(all.map(([k, , o]) => [k, o.def])) })],
    all && ['Copier ce réglage', () => { fxClip = { t, v: structuredClone(c[t]) }; toast(NAME(t) + ' : réglage copié'); }], fxClip?.t === t && ['Coller le réglage copié', () => merge(c.id, { [t]: fxClip.v })],
    big && ['Masquer cet effet', () => { const p = ['settings', 'look', 'hiddenMods']; set(p, [...get(p), t]); hooks.panel(); toast('Masqué. « Effets affichés » le fait revenir.'); }]]); };
  return h('header', { oncontextmenu: ctx, title: ABOUT(t) + (small ? '\nDouble-clic : réduire.' : ''), ondblclick: e => { if (e.target.closest('button')) return; if (small) shrink('m:' + t); } }, h('span', { className: 'gly', html: icon(t) }), h('b', { className: 'cut' }, NAME(t)), h('span', { className: 'now' }), h('span', { className: 'dim grow what' }, small ? '' : ABOUT(t)), big && h('button', { className: 'bare', title: 'Ouvrir en grand', 'aria-label': `Ouvrir ${NAME(t)} en grand`, onclick: big }, h('span', { html: '<svg viewBox="0 0 14 14" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M8.5 1.5h4v4M12.5 1.5L8 6M5.5 12.5h-4v-4M1.5 12.5L6 8"/></svg>' })), small && h('button', { className: 'bare', title: 'Réduire, copier, masquer', 'aria-label': 'Menu de ' + NAME(t), onclick: ctx }, '⋯'), can && !(t === 'duck' && c.duckKey) && h('button', { className: 'tg', role: 'switch', 'aria-checked': String(!!on), 'aria-label': NAME(t), title: on ? 'Éteindre' : 'Allumer', onclick: flip }));
}
const tiny = o => ({ ...o, small: true });
const bits = (c, base, t, small) => { const o = v => small ? tiny(v) : v, ks = l => { l[0]?.classList.add('lead'); return l; }; return [
  t === 'duck' ? (c.duckKey ? [h('p', { className: 'dim' }, 'Quand ce canal parle, les autres baissent.')] : ks([knob('De combien', [...base, 'duck', 'amount'], o(K.db(-60, 0, -12))), knob('Seuil', ['duck', 'threshold'], o(K.db(-70, 0, -38))), knob('Remontée', ['duck', 'release'], o(K.ms(10, 5000, 500)))])) : ks(FX[t][2].map(([k, l, v]) => knob(l, [...base, t, k], o(v)))),
  t === 'aec' && h('div', { className: 'field spk' }, h('span', {}, 'Mes enceintes'), choose([['', `Auto (${S.cfg.buses.find(b => b.listen)?.name || 'aucune'})`], ...S.cfg.buses.map(b => [b.id, b.name])], c.aec.from, v => { set([...base, 'aec', 'from'], v); hooks.panel(); })),
  t === 'echo' && check('Rebondit', [...base, 'echo', 'ping']),
  t === 'comp' && strip(c.id) && h('label', { className: 'check' }, h('input', { type: 'checkbox', checked: c.compFirst, onchange: e => set([...base, 'compFirst'], e.target.checked) }), 'Avant l’EQ'),
  t === 'duck' && h('label', { className: 'check', title: 'Quand ce canal parle, les autres baissent' }, h('input', { type: 'checkbox', checked: c.duckKey, onchange: e => { set([...base, 'duckKey'], e.target.checked); hooks.panel(); } }), 'C’est une voix'),
]; };
// Effets qui réagissent au volume : seuil à dessiner, puis indice de ce qu'ils retirent (tranche, sortie).
const LIVE = { aec: [null, 10], gate: ['threshold', 4], level: ['target', 8], duck: [null, 7] };
/** Un effet : dessin, dix secondes d'historique, seuil à tirer. En carte dans sa page, ou seul en grand. */
function panel(c, base, t, go, full) {
  const top = head(c, base, t, !full && canOpen(t) ? () => go(t) : null, !full); if (full) top.append(h('button', { onclick: () => go('rack'), title: 'Échap' }, 'Retour à la page'));
  const wrap = (...k) => h('div', { className: 'mod ' + (full ? 'big' : '') + (isOn(c, t) || !canOpen(t) ? ' on' : '') + (t === 'voice' || !canOpen(t) ? ' v' : ''), 'data-fx': t }, top, ...k);
  if (t === 'voice') return wrap(full ? voicePanel(c) : h('div', { className: 'chips scroll' }, [...S.cfg.voices, ...S.voices].map(v => press(v.name, c.voice === v.id, () => useVoice(c, c.voice === v.id ? '' : v.id), { c: v.color }))));
  if (t === 'delay') return delayPanel(c, base, wrap, full, top);
  const L = LIVE[t], st = !!strip(c.id), hand = HAND[t], fig = !L && h('canvas', { className: 'viz' + (hand ? ' hand' : ''), title: hand?.tip || '' }), log = L && h('canvas', { className: 'viz log' + (L[0] ? ' pull' : ''), title: L[0] ? 'Tire la ligne claire pour changer le seuil' : '' });
  const parts = [h('div', { className: 'figs' }, fig, log && h('div', { className: 'logb' }, log)), h('div', { className: 'ks' }, bits(c, base, t, !full))], root = !full && (t === 'comp' || t === 'limiter') ? wrap(h('div', { className: 'duo ' + t }, parts)) : wrap(...parts), now = top.querySelector('.now');
  if (t === 'aec') { const o = S.cfg.buses.find(b => b.id === c.aec.from) || S.cfg.buses.find(b => b.listen), q = o && c.sends[o.id]; if (c.aec.on && q?.on && !q.mute) root.querySelector('.figs').append(h('p', { className: 'warnp' }, `Ton micro part aussi dans ${o.name} : enlève cette flèche, sinon ta voix sera abîmée.`)); }
  const LO = -66, Y = (d, H) => (1 - clamp((d - LO) / -LO, 0, 1)) * H, lim = L?.[0] && FX[t][2].find(k => k[0] === L[0])[2];
  if (lim) gesture(log, () => true, e => { const r = log.getBoundingClientRect(), v = clamp(LO + (1 - (e.clientY - r.top) / r.height) * -LO, lim.min, lim.max); set([...base, t, L[0]], Math.round(v * 2) / 2); root.querySelectorAll('.knob').forEach(k => k.draw()); });
  const redraw = () => root.querySelectorAll('.knob').forEach(k => k.draw());
  if (hand) { let grip; const at = e => { const r = fig.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top, r.width, r.height]; }; gesture(fig, e => { grip = hand.grip(c[t], ...at(e)); }, e => { for (const [k, v] of Object.entries(hand.move(c[t], grip, ...at(e)))) set([...base, t, k], v); redraw(); }); fig.addEventListener('pointermove', e => { fig.style.cursor = hand.cursor(hand.grip(c[t], ...at(e))); }); }
  let ink; const say = (s, act) => { if (now.textContent !== s) now.textContent = s; now.classList.toggle('act', !!act && !!s); };
  root.tick = () => {
    const v = (st ? S.m.s : S.m.b)[c.id]; if (!v) return; ink ||= color(c.color); const on = isOn(c, t), col = on ? ink : '#7d8797';
    if (t === 'howl') { const n = on && S.st.cuts?.[c.id]?.length; say(n ? n + (n > 1 ? ' coupures' : ' coupure') : full && on ? 'Rien à couper pour le moment' : '', n); }
    if (fig) draw(t, fig, c, col, v, full);
    if (hand) { const cut = on ? v[t === 'deess' ? 6 : t === 'limiter' ? 2 : st ? 5 : 3] || 0 : 0; say(cut > .2 ? (full ? 'Retire ' + num(cut) : '−' + num(cut)) + ' dB' : full && on ? 'Ne retire rien' : '', cut > .2); }
    if (!log) return;
    const cut = v[st ? L[1] : L[2]] || 0, line = S.hist[c.id] || [], [x, w, H] = canvas(log); if (!w) return; const X = i => w - (line.length - 1 - i) / 299 * w, y0 = L[0] ? Y(c[t][L[0]], H) : -99;
    x.fillStyle = WELL.c; x.fillRect(0, 0, w, H); x.font = '500 12px Sofia'; x.lineWidth = 1; x.textBaseline = 'middle'; x.textAlign = 'left';
    for (const d of H < 80 ? [-30] : [-20, -40, -60]) { const y = Math.round(Y(d, H)) + .5; x.strokeStyle = '#ffffff0f'; x.beginPath(); x.moveTo(0, y); x.lineTo(w, y); x.stroke(); }
    const path = () => line.forEach((l, i) => x.lineTo(X(i), Y(Math.max(l[0], l[1]), H))), g = x.createLinearGradient(0, H * .1, 0, H); g.addColorStop(0, col + '99'); g.addColorStop(1, col + '14');
    x.beginPath(); x.moveTo(X(0), H); path(); x.lineTo(w, H); x.fillStyle = g; x.fill(); x.beginPath(); path(); x.strokeStyle = col; x.lineWidth = 1.6; x.lineJoin = 'round'; x.stroke();
    for (const d of H < 80 ? [-30] : [-20, -40, -60]) if (Math.abs(Y(d, H) - y0) > 11) { x.fillStyle = '#ffffff80'; x.fillText('−' + -d, 8, Y(d, H) - 7); }
    // Ce que l'effet retire descend du haut, en jaune.
    if (on && t !== 'level') { x.beginPath(); x.moveTo(X(0), 0); line.forEach((l, i) => x.lineTo(X(i), clamp((l[st ? L[1] : L[2]] || 0) / -LO, 0, 1) * H)); x.lineTo(w, 0); x.fillStyle = '#ebb84ac0'; x.fill(); }
    if (L[0]) { const y = clamp(y0, 1, H - 1), k = clamp(y0, 11, H - 11), s = num(c[t][L[0]], 0).replace('-', '−'), z = x.measureText(s).width + 16; x.fillStyle = on ? '#f3efe4' : '#aab2be'; x.fillRect(0, y - .75, w, 1.5); x.beginPath(); x.roundRect(w - z - 8, k - 10, z, 20, 5); x.fill(); x.font = '650 13px Sofia'; x.textAlign = 'center'; x.fillStyle = '#1b1e23'; x.fillText(s, w - z / 2 - 8, k + .5); }
    say(!on ? '' : t === 'level' ? (full ? 'Correction ' : '') + dB(cut) + ' dB' : cut > .2 ? (full ? 'Retire ' + num(cut) : '−' + num(cut)) + ' dB' : full ? 'Ne retire rien' : '', t !== 'level' && cut > .2);
  };
  return root;
}
/** Retard : chaque sortie sur sa ligne, le trait à tirer montre quand le son en sort. */
function delayPanel(c, base, wrap, full, top) {
  const cv = h('canvas', { className: 'viz pullx', title: 'Tire le trait pour régler le retard' }), rows = () => { const l = S.cfg.buses.filter(b => b.id !== c.id && b.output.kind !== 'none' && (b.listen || full)); return [c, ...l]; };
  const near = () => S.cfg.buses.filter(b => b.listen && b.output.kind !== 'none').length, k = knob('Retard', [...base, 'delay'], { ...K.ms(0, 490, 0), small: !full }, () => hooks.led?.());
  const tick = h('button', { 'aria-pressed': String(ticking === c.id), title: 'Joue un petit tic en même temps dans toutes tes sorties d’écoute', onclick: () => { const on = ticking !== c.id; if (on && near() < 2) return toast('Il faut au moins deux sorties en mode Écoute pour les accorder.', 'warn'); ticking = on ? c.id : null; send({ c: 'ticks', on }); tick.setAttribute('aria-pressed', String(on)); tick.textContent = on ? 'Arrêter les tics' : 'Caler à l’oreille'; } }, ticking === c.id ? 'Arrêter les tics' : 'Caler à l’oreille');
  const root = wrap(h('div', { className: 'figs' }, cv), h('div', { className: 'ks' }, k, h('div', { className: 'tickb' }, tick, h('span', { className: 'dim' }, 'Tourne jusqu’à n’entendre qu’un seul tic.')))); root.classList.toggle('on', c.delay > 0);
  let span = 100; const L = () => Math.min(130, cv.clientWidth * .3); const now = top.querySelector('.now');
  gesture(cv, () => cv.clientWidth > 40, e => { const r = cv.getBoundingClientRect(); set([...base, 'delay'], Math.round(clamp((e.clientX - r.left - L()) / (r.width - L() - 14) * span, 0, 490))); k.draw(); });
  root.tick = () => {
    const [x, w, H] = canvas(cv); if (!w) return; const l = rows().slice(0, Math.max(1, Math.floor(H / 22))), top = Math.max(...l.map(b => b.delay)); if (!S.drag) span = [50, 100, 200, 500].find(v => top <= v * .85) || 500; const x0 = L(), X = d => x0 + clamp(d / span, 0, 1) * (w - x0 - 14), rh = (H - 16) / l.length;
    x.fillStyle = WELL.c; x.fillRect(0, 0, w, H); x.font = '500 12px Sofia'; x.textBaseline = 'middle';
    for (let i = 0; i <= 4; i++) { const v = span * i / 4; x.fillStyle = '#ffffff0f'; x.fillRect(X(v), 0, 1, H - 16); x.fillStyle = '#7d8797'; x.textAlign = i === 4 ? 'right' : i ? 'center' : 'left'; if (i % 2 === 0 || w > 420) x.fillText(num(v, 0) + (i === 4 ? ' ms' : ''), i === 4 ? w - 6 : X(v), H - 8); }
    l.forEach((b, i) => { const y = i * rh + rh / 2, me = b.id === c.id, col = color(b.color), d = b.delay; x.font = (me ? '650' : '500') + ' 13px Sofia'; x.textAlign = 'left'; x.fillStyle = me ? '#eef1f5' : '#a3adbb'; let s = b.name; while (s.length > 2 && x.measureText(s).width > x0 - 18) s = s.slice(0, -2) + '…'; x.fillText(s, 9, y);
      x.globalAlpha = me ? 1 : .6; x.fillStyle = col + '40'; x.fillRect(x0, y - 1.5, X(d) - x0, 3); x.fillStyle = col; const q = Math.min(rh * .36, 15); for (let j = 0; j < 7; j++) { const z = q * Math.exp(-j / 2.2); x.fillRect(X(d) + j * 3, y - z, 2, z * 2); } if (me) { x.fillStyle = '#f3efe4'; x.fillRect(X(d) - 1.5, y - q - 3, 3, q * 2 + 6); } x.globalAlpha = 1; });
    const t = c.delay ? num(c.delay, 0) + ' ms' : ''; if (now.textContent !== t) { now.textContent = t; root.classList.toggle('on', c.delay > 0); }
  };
  return root;
}
/** Quitter la page des retards arrête les tics. */
export const quiet = () => { if (ticking && !document.querySelector('.tickb')) { ticking = null; send({ c: 'ticks', on: false }); } };
// ---- courbes : compresseur, limiteur, dé-esseur ----
/** Niveau de sortie en dB pour un niveau d'entrée : le même calcul que le moteur. */
const bend = (p, i) => { const s = 1 / p.ratio - 1, d = i - p.threshold, k = Math.max(.01, p.knee), q = 2 * d < -k ? 0 : 2 * d > k ? s * d : s * (d + k / 2) ** 2 / (2 * k); return i + blend(p, q); };
/** Gain réel, une fois le gain final et le dosage appliqués à une réduction donnée. */
const blend = (p, q) => 20 * Math.log10(Math.max(1e-4, 1 + (10 ** ((q + p.makeup) / 20) - 1) * p.mix / 100));
/** Place de la courbe dans son dessin : à gauche les dB de sortie, en bas ceux d'entrée, à droite la réduction. */
function plot(t, w, H) {
  const lo = t === 'limiter' ? -30 : -60, hi = t === 'limiter' ? 12 : 0, big = H > 230, bars = w > 620 ? 210 : 36, L = 32, T = 12, B = H > 110 ? 22 : 8, W = Math.min(w - L - bars, big ? (H - T - B) * 1.75 : 1e4), x0 = L + Math.max(0, (w - L - bars - W) / 2), hh = H - T - B;
  return { lo, hi, x0, W, T, hh, big, right: x0 + W, X: d => x0 + (clamp(d, lo, hi) - lo) / (hi - lo) * W, Y: d => T + (hi - clamp(d, lo, hi)) / (hi - lo) * hh, dx: x => lo + (x - x0) / W * (hi - lo), dy: y => hi - (y - T) / hh * (hi - lo) };
}
const half = v => Math.round(v * 2) / 2, SF = [600, 20000], sx = (f, w) => Math.log(f / SF[0]) / Math.log(SF[1] / SF[0]) * w;
const HAND = {
  comp: { tip: 'Tire le point clair pour le seuil, le bout de la courbe pour le rapport',
    grip: (p, x, y, w, H) => { const g = plot('comp', w, H); return Math.abs(x - g.right) < Math.min(46, g.W * .16) && Math.abs(x - g.X(p.threshold)) > 16 ? 'ratio' : 'threshold'; }, cursor: k => k === 'ratio' ? 'ns-resize' : 'ew-resize',
    move: (p, k, x, y, w, H) => { const g = plot('comp', w, H); if (k === 'threshold') return { threshold: half(clamp(g.dx(x), -60, 0)) };
      const want = g.dy(y); let best = 1, gap = 1e9; for (let i = 0; i <= 160; i++) { const r = 20 ** (i / 160), e = Math.abs(bend({ ...p, ratio: r }, 0) - want); if (e < gap) { gap = e; best = r; } } return { ratio: +best.toFixed(best < 10 ? 1 : 0) }; } },
  limiter: { tip: 'Tire la courbe pour changer le plafond', grip: () => 'ceiling', cursor: () => 'ns-resize', move: (p, k, x, y, w, H) => ({ ceiling: half(clamp(plot('limiter', w, H).dy(y), -24, 0)) }) },
  deess: { tip: 'Tire le point : à gauche ou à droite pour la fréquence, en bas pour couper plus', grip: () => 'both', cursor: () => 'move',
    move: (p, k, x, y, w, H) => ({ freq: Math.round(clamp(SF[0] * (SF[1] / SF[0]) ** (x / w), 2000, 12000) / 50) * 50, range: half(clamp(-(y - H * .22) / (H * .56) * 24, -24, 0)) }) },
};
const pill = (x, s, cx, cy, w, on) => { x.font = '650 13px Sofia'; const z = x.measureText(s).width + 14; cx = clamp(cx, z / 2 + 2, w - z / 2 - 2); x.beginPath(); x.roundRect(cx - z / 2, cy - 10, z, 20, 5); x.fillStyle = on ? '#f3efe4' : '#aab2be'; x.fill(); x.fillStyle = '#1b1e23'; x.textAlign = 'center'; x.textBaseline = 'middle'; x.fillText(s, cx, cy + .5); };
const dot = (x, cx, cy, col, on) => { x.beginPath(); x.arc(cx, cy, 8, 0, 7); x.fillStyle = on ? '#f3efe4' : '#aab2be'; x.fill(); x.beginPath(); x.arc(cx, cy, 3.5, 0, 7); x.fillStyle = col; x.fill(); };
function curve(t, x, w, H, c, col, v, full) {
  const p = c[t], st = !!strip(c.id), on = p.on, g = plot(t, w, H), { X, Y, lo, hi } = g, lim = t === 'limiter', f = lim ? i => Math.min(i, p.ceiling) : i => bend(p, i), step = g.hh > 210 ? 12 : lim ? 12 : 20, foot = g.T + g.hh;
  x.fillStyle = WELL.c; x.fillRect(0, 0, w, H); x.font = '500 12px Sofia'; x.lineWidth = 1; x.textBaseline = 'middle';
  for (let d = lim ? 0 : -step; d > lo; d -= step) {
    const y = Math.round(Y(d)) + .5, i = Math.round(X(d)) + .5; x.strokeStyle = lim && !d ? '#ffffff2e' : '#ffffff0f'; x.beginPath(); x.moveTo(g.x0, y); x.lineTo(g.right, y); x.moveTo(i, g.T); x.lineTo(i, foot); x.stroke();
    x.fillStyle = '#7d8797'; x.textAlign = 'right'; x.fillText(String(d).replace('-', '−'), g.x0 - 7, y); x.textAlign = 'center'; if (H > 110) x.fillText(String(d).replace('-', '−'), i, foot + 13);
  }
  const path = fn => { for (let i = 0; i <= 120; i++) { const d = lo + (hi - lo) * i / 120; x.lineTo(X(d), Y(fn(d))); } };
  // Ce que la courbe enlève : l'écart avec la ligne droite « rien ne change ».
  x.beginPath(); path(d => d); for (let i = 120; i >= 0; i--) { const d = lo + (hi - lo) * i / 120; x.lineTo(X(d), Y(Math.min(d, f(d)))); } x.fillStyle = on ? '#ebb84a26' : '#ffffff0d'; x.fill();
  x.setLineDash([3, 5]); x.strokeStyle = '#ffffff40'; x.beginPath(); x.moveTo(X(lo), Y(lo)); x.lineTo(X(hi), Y(hi)); x.stroke(); x.setLineDash([]);
  const fill = x.createLinearGradient(0, g.T, 0, foot); fill.addColorStop(0, col + '4d'); fill.addColorStop(1, col + '0a'); x.beginPath(); x.moveTo(X(lo), foot); path(f); x.lineTo(X(hi), foot); x.fillStyle = fill; x.fill();
  x.beginPath(); path(f); x.strokeStyle = col; x.lineWidth = 3; x.lineJoin = x.lineCap = 'round'; x.stroke();
  // Le son en direct : le point suit la courbe, avec sa traîne.
  const gr = i => i[lim ? 2 : st ? 5 : 3] || 0, inn = i => lim ? Math.max(i[0], i[1]) + gr(i) : i[st ? 9 : 5] ?? -99, out = i => lim ? Math.max(i[0], i[1]) : inn(i) + blend(p, -gr(i)), a = inn(v), o = out(v);
  if (on) {
    (S.hist[c.id] || []).slice(-14).forEach((i, n, l) => { if (inn(i) <= lo) return; x.globalAlpha = (n + 1) / l.length * .3; x.beginPath(); x.arc(X(inn(i)), Y(out(i)), 3, 0, 7); x.fillStyle = '#fff'; x.fill(); }); x.globalAlpha = 1;
    if (a > lo) { if (gr(v) > .3) { x.strokeStyle = '#ebb84a'; x.lineWidth = 2; x.beginPath(); x.moveTo(X(a), Y(a)); x.lineTo(X(a), Y(o)); x.stroke(); } x.beginPath(); x.arc(X(a), Y(o), 5.5, 0, 7); x.fillStyle = '#fff'; x.fill(); }
  }
  // Poignées
  if (lim) pill(x, num(p.ceiling) + ' dB', g.x0 + g.W * .16, Y(p.ceiling), w, on);
  else { const tx = X(p.threshold), ty = Y(f(p.threshold)), ry = Y(f(0)); x.strokeStyle = '#f3efe455'; x.lineWidth = 1; x.setLineDash([2, 4]); x.beginPath(); x.moveTo(tx, ty); x.lineTo(tx, foot); x.stroke(); x.setLineDash([]); dot(x, tx, ty, col, on); dot(x, g.right, ry, col, on); pill(x, num(p.threshold, 0) + ' dB', tx, ty + (ty > foot - 40 ? -22 : 24), w, on); if (g.W > 170) pill(x, num(p.ratio) + ':1', g.right - 34, ry + (ry > foot - 34 ? -22 : 23), w, on); }
  // Réduction en cours, de haut en bas. En grand : entrée, réduction, sortie.
  const bar = (bx, bw, n, k, from, name, val) => { x.fillStyle = '#ffffff12'; x.beginPath(); x.roundRect(bx, g.T, bw, g.hh, 3); x.fill(); const q = clamp(n, 0, 1) * g.hh; if (q > .5) { x.fillStyle = k; x.beginPath(); x.roundRect(bx, from ? g.T : foot - q, bw, q, 3); x.fill(); } if (name) { x.font = '500 13px Sofia'; x.fillStyle = '#a3adbb'; x.textAlign = 'center'; x.fillText(name, bx + bw / 2, foot + 13); x.font = '650 13px Sofia'; x.fillStyle = '#1b1e23'; } };
  const n = d => (d - lo) / (hi - lo), cut = on ? gr(v) : 0;
  if (w > 620) { const z = g.right + 40; bar(z, 24, n(a), '#aab2be', false, 'Entrée'); bar(z + 62, 24, cut / 24, '#ebb84a', true, 'Retiré'); bar(z + 124, 24, n(on ? o : a), col, false, 'Sortie'); }
  else bar(g.right + 20, 10, cut / 24, '#ebb84a', true);
}
/** Dé-esseur : les aigus de la voix, et le creux qui s'y creuse quand un « s » dépasse. */
function hiss(x, w, H, c, col, v) {
  const p = c.deess, on = p.on, X = f => sx(f, w), y0 = H * .22, Y = d => y0 - d / 24 * H * .56, shelf = (d, f) => d / (1 + (p.freq * .8 / f) ** 4), F = n => SF[0] * (SF[1] / SF[0]) ** n;
  x.fillStyle = WELL.c; x.fillRect(0, 0, w, H); x.font = '500 12px Sofia'; x.lineWidth = 1; x.textAlign = 'center'; x.textBaseline = 'middle';
  for (const f of [1000, 2000, 5000, 10000]) { x.strokeStyle = '#ffffff0f'; x.beginPath(); x.moveTo(X(f), 0); x.lineTo(X(f), H - 20); x.stroke(); x.fillStyle = '#7d8797'; if (H > 60) x.fillText(f / 1000 + 'k', X(f), H - 10); }
  const s = S.fft?.id === c.id ? S.fft.pre : null;
  if (s) { x.beginPath(); x.moveTo(0, H); s.forEach((d, i) => { const f = 20 * 1000 ** (i / 119); if (f > 480) x.lineTo(X(f), H - clamp((d + 95) / 80, 0, 1) * H * .85); }); x.lineTo(w, H); const g = x.createLinearGradient(0, 0, 0, H); g.addColorStop(0, col + '80'); g.addColorStop(1, col + '14'); x.fillStyle = g; x.fill(); }
  const draw = d => { for (let i = 0; i <= 80; i++) x.lineTo(i / 80 * w, Y(shelf(d, F(i / 80)))); }, cut = on ? -(v[6] || 0) : 0;
  x.beginPath(); draw(p.range); x.setLineDash([4, 4]); x.strokeStyle = '#ffffff66'; x.lineWidth = 1.5; x.stroke(); x.setLineDash([]);
  if (cut < -.2) { x.beginPath(); draw(0); for (let i = 80; i >= 0; i--) x.lineTo(i / 80 * w, Y(shelf(cut, F(i / 80)))); x.fillStyle = '#ebb84a59'; x.fill(); }
  x.beginPath(); draw(cut); x.strokeStyle = col; x.lineWidth = 3; x.lineJoin = 'round'; x.stroke();
  const hx = X(p.freq), hy = Y(shelf(p.range, p.freq)); dot(x, hx, hy, col, on); pill(x, hz(p.freq), hx, hy + (hy > H * .6 ? -23 : 23), w, on);
}
/** Petit dessin de ce que fait l'effet, avec son action en direct. */
function draw(t, cv, c, col, v, full) {
  const [x, w, H] = canvas(cv); if (!w) return; const p = c[t], g = '#ffffff1c';
  if (t === 'comp' || t === 'limiter') return curve(t, x, w, H, c, col, v, full); if (t === 'deess') return hiss(x, w, H, c, col, v);
  x.clearRect(0, 0, w, H); x.lineWidth = 2; x.strokeStyle = x.fillStyle = col; x.lineJoin = x.lineCap = 'round';
  const line = f => { x.beginPath(); for (let i = 0; i <= w; i += 2) x.lineTo(i, clamp(f(i / w), 1.5, H - 1.5)); x.stroke(); };
  if (t === 'howl') {
    // Les fréquences coupées, comme des trous dans une ligne droite.
    const l = p.on && S.st.cuts?.[c.id] || [], at = f => Math.log(f / 60) / Math.log(16000 / 60) * w, top = H * .34; x.font = '500 12px Sofia'; x.textAlign = 'center'; x.strokeStyle = '#ffffff0f'; x.lineWidth = 1;
    for (const f of [100, 1000, 10000]) { x.beginPath(); x.moveTo(at(f), 0); x.lineTo(at(f), H - 20); x.stroke(); x.fillStyle = '#7d8797'; if (H > 60) x.fillText(f < 1000 ? f : f / 1000 + 'k', at(f), H - 7); }
    x.strokeStyle = col; x.lineWidth = 2; line(n => top + l.reduce((a, [f, d]) => a + Math.exp(-(((n * w - at(f)) / 9) ** 2)) * Math.min(1, (Math.abs(d) || 12) / 18) * H * .5, 0));
    x.fillStyle = '#ebb84a'; for (const [f] of l) x.fillText(hz(f), clamp(at(f), 24, w - 24), top - 9);
  }
  else if (t === 'denoise') { const a = p.on ? 1 - p.amount / 100 : 1, r = i => Math.sin(i * 91.7) * Math.cos(i * 37.3); x.lineWidth = 1.5; line(n => H / 2 + Math.sin(n * 26) * Math.exp(-((n - .5) ** 2) * 14) * H * .36 + r(n * 60) * H * .17 * a); }
  else if (t === 'sat') { const k = 1 + p.drive / 100 * 12; x.strokeStyle = g; x.lineWidth = 1; line(n => H - n * H); x.strokeStyle = col; x.lineWidth = 2.5; line(n => H / 2 - Math.tanh((n * 2 - 1) * k) / Math.tanh(k) * H * .36); }
  else if (t === 'width') { const a = p.amount / 200 * (w / 2 - 4); x.globalAlpha = .3; x.beginPath(); x.moveTo(w / 2, H - 2); x.lineTo(w / 2 - a, 3); x.lineTo(w / 2 + a, 3); x.fill(); x.globalAlpha = 1; x.beginPath(); x.moveTo(w / 2 - a, 3); x.lineTo(w / 2, H - 2); x.lineTo(w / 2 + a, 3); x.stroke(); }
  else if (t === 'echo') { const n = p.time / 1900 * w * .5 + 9; x.fillStyle = '#fff'; x.fillRect(0, 2, 4, H - 4); x.fillStyle = col; let a = Math.max(.12, p.mix / 100); for (let i = 1; i * n < w && a > .02; i++, a *= p.feedback / 100) { const q = a * (H - 4); x.fillRect(i * n, p.ping ? (i % 2 ? 2 : H - 2 - q) : H - 2 - q, 4, q); } }
  else if (t === 'reverb') { const d = 9 - p.size / 100 * 7.5, z = p.pre / 190 * .2; x.beginPath(); x.moveTo(0, H); for (let i = 0; i <= w; i += 2) { const n = i / w; x.lineTo(i, H - 1 - (n < z ? 0 : Math.exp(-(n - z) * d) * (H - 5) * (.35 + p.mix / 155) * (.86 + .14 * Math.sin(i * 1.9)))); } x.lineTo(w, H); x.globalAlpha = .55; x.fill(); x.globalAlpha = 1; }
  else if (t === 'pitch') { const q = 2 ** (p.semis / 12); x.strokeStyle = g; line(n => H / 2 + Math.sin(n * 25) * H * .32); x.strokeStyle = col; line(n => H / 2 + Math.sin(n * 25 * q) * H * .4); }
}
// ---- où va le son ----
/** Une ligne par sortie (ou par entrée, vu d'une sortie) : interrupteur, nom, niveau, et ce qui passe en direct. */
function lane(s, b, other) {
  const bad = S.blocked.has(s.id + '>' + b.id), v = s.sends[b.id], on = !!v?.on && !v.mute && !bad, p = ['strips', s.id, 'sends', b.id, 'gain'], io = other.source || other.output, flow = h('i', { className: 'lvl' }), out = h('output', { title: 'Clique pour taper le niveau' }, on ? dB(v.gain) : '');
  const flip = () => bad ? toast('Cette entrée réécoute déjà cette sortie : ça ferait un larsen.', 'warn') : send({ c: 'link', from: s.id, to: b.id });
  const r = h('input', { type: 'range', min: -60, max: 12, step: .5, value: v?.gain ?? 0, disabled: !on, 'aria-label': 'Niveau vers ' + other.name, title: 'Double-clic : taper. Ctrl + clic : 0 dB.' }), fill = () => r.style.setProperty('--p', (r.value - -60) / 72 * 100 + '%'), put = g => { g = +clamp(g, -60, 12).toFixed(1); set(p, g); r.value = g; fill(); out.textContent = dB(g); };
  fill(); r.addEventListener('input', () => put(+r.value)); if (on) { tune(r, out, { val: () => get(p) ?? 0, apply: put, def: 0, fmt: dB, unit: 'db', label: 'Niveau vers ' + other.name }); r.addEventListener('wheel', e => { e.preventDefault(); put((get(p) ?? 0) - Math.sign(e.deltaY || e.deltaX) * (e.shiftKey ? .1 : S.cfg.settings.look.wheel)); }, { passive: false }); }
  const el = h('div', { className: 'lane' + (on ? ' on' : ''), c: other.color, 'data-lane': other.id, onclick: e => { if (!on && !e.target.closest('button')) flip(); } }, h('button', { className: 'tg', role: 'switch', 'aria-checked': String(on), 'aria-label': other.name, title: on ? 'Débrancher' : 'Relier', onclick: flip }),
    h('div', { className: 'nm' }, h('b', { className: 'cut' }, other.name), h('span', { className: 'cut dim' }, bad ? 'Impossible : ferait un larsen' : io.kind === 'none' ? 'Rien de branché' : io.name || io.id)), on ? r : h('span', { className: 'dim off' }, bad ? '' : 'Clique pour relier'), out, flow);
  el.on = on; el.col = other.color; el.tick = () => { const m = S.m.s[s.id], d = on && m ? Math.max(m[2], m[3]) + (get(p) ?? 0) : -60; el.lvl = clamp((d + 60) / 60, 0, 1); flow.style.transform = `scaleX(${el.lvl})`; };
  return el;
}
/** À gauche d'où vient le son, à droite où il part. Les traits s'épaississent avec le niveau et s'allument quand du son passe. */
function routeView(c, base) {
  const st = !!strip(c.id), io = st ? c.source : c.output, bits = (st ? inputBits : outputBits)(c, base).slice(1), knobs = bits.filter(b => b.classList.contains('knob')), rest = bits.filter(b => !b.classList.contains('knob'));
  const lanes = st ? S.cfg.buses.map(b => lane(c, b, b)) : S.cfg.strips.map(s => lane(s, c, s)), flow = h('i', { className: 'lvl' }), n = lanes.filter(l => l.on).length;
  const end = h('section', { className: 'end' }, h('div', { className: 'who2' }, h('span', { className: 'gly', html: icon(st ? 'input' : 'output') }), h('div', { className: 'nm grow' }, h('b', { className: 'cut', title: io.name }, io.kind === 'none' ? 'Rien de branché' : io.name || io.id), h('span', { className: 'dim' }, st ? 'D’où vient le son' : 'L’appareil qui joue le son')),
    !st && h('button', { onclick: () => send({ c: 'tone', id: c.id }) }, 'Tester'), h('button', { onclick: () => hooks.pickFor(c.id) }, 'Changer')), h('div', { className: 'track2' }, flow), h('div', { className: 'set' }, knobs, rest.filter(b => b.classList.contains('field'))), h('div', { className: 'sec', style: 'gap:9px' }, rest.filter(b => !b.classList.contains('field'))));
  const NS = 'http://www.w3.org/2000/svg', svg = document.createElementNS(NS, 'svg'), wires = lanes.map(l => { const w = document.createElementNS(NS, 'path'); w.style.setProperty('--c', `var(--c${l.col})`); svg.append(w); return w; }); svg.setAttribute('class', 'rwires');
  const list = h('section', { className: 'lanes' }, h('div', { className: 'cap2 dim' }, st ? (n ? `Part vers ${n} sortie${n > 1 ? 's' : ''}` : 'Ne part nulle part') : (n ? `Reçoit ${n} entrée${n > 1 ? 's' : ''}` : 'Ne reçoit rien')), lanes, h('button', { className: 'addl', onclick: () => st ? hooks.addOutput() : hooks.addSource() }, st ? 'Ajouter une sortie' : 'Ajouter une entrée'));
  const root = h('div', { className: 'route' + (st ? '' : ' back') }, st ? [end, svg, list] : [list, svg, end]);
  const lay = () => { const z = svg.getBoundingClientRect(), k = z.width / svg.clientWidth || 1, e = end.getBoundingClientRect(), W = svg.clientWidth, y0 = (e.top + Math.min(e.height, 120) / 2 - z.top) / k;
    lanes.forEach((l, i) => { const q = l.getBoundingClientRect(), y = (q.top + q.height / 2 - z.top) / k, a = st ? y0 : y, b = st ? y : y0; wires[i].setAttribute('d', `M0 ${a}C${W * .55} ${a} ${W * .45} ${b} ${W} ${b}`); }); };
  new ResizeObserver(lay).observe(root); list.addEventListener('scroll', lay, { passive: true }); end.addEventListener('scroll', lay, { passive: true });
  root.tick = () => {
    const v = (st ? S.m.s : S.m.b)[c.id]; if (v) flow.style.transform = `scaleX(${clamp((Math.max(v[0], v[1]) + 60) / 60, 0, 1)})`;
    lanes.forEach((l, i) => { l.tick(); const s = st ? c : strip(l.dataset.lane), g = l.on ? s?.sends[st ? l.dataset.lane : c.id]?.gain ?? 0 : 0; wires[i].style.strokeWidth = l.on ? 2 + (g + 60) / 72 * 7 : 1.5; wires[i].style.strokeOpacity = l.on ? .3 + .7 * l.lvl : .5; wires[i].classList.toggle('no', !l.on); });
  };
  return root;
}

const merge = (id, v) => send({ c: 'merge', id, v });

// ---- modificateur de voix ----
let lastVoice = '';
const useVoice = (c, id) => { if (id) lastVoice = id; set(['strips', c.id, 'voice'], id); flush(); hooks.panel(); };
const semi = (min, max, def = 0) => ({ min, max, def, step: .5, small: true, fmt: v => (v > 0 ? '+' : '') + num(v) });
const sp = def => ({ ...pct(def), small: true });
function voicePanel(c) {
  const cur = voice(c.voice), mine = cur && S.cfg.voices.includes(cur), p = k => ['voices', cur.id, k];
  const btn = v => press(v.name, c.voice === v.id, () => useVoice(c, c.voice === v.id ? '' : v.id), { c: v.color, className: 'cut', title: v.name });
  const V = [['semis', 'Hauteur', semi(-24, 24)], ['formant', 'Timbre', semi(-12, 12)], ['mono', 'Note fixe', { min: 0, max: 400, def: 0, step: 5, small: true, fmt: v => v ? num(v, 0) + ' Hz' : 'non' }], ['double', '2e voix', semi(-24, 24)], ['doubleMix', 'Dosage 2e', sp(0)],
    ['vib', 'Ondulation', { min: 0, max: 4, def: 0, step: .05, small: true, fmt: v => num(v, 2) }], ['vibRate', 'Vitesse', { ...K.hz(.1, 12, 5), small: true }], ['ring', 'Métal', { ...K.hz(5, 2000, 60), small: true }], ['ringMix', 'Dosage métal', sp(0)], ['crush', '8 bits', sp(0)], ['chorus', 'Chœur', sp(0)],
    ['low', 'Coupe-bas', { ...K.hz(20, 2000, 20), small: true }], ['high', 'Coupe-haut', { ...K.hz(200, 20000, 20000), small: true }], ['presence', 'Présence', { ...K.db(-12, 12), small: true }], ['drive', 'Grain', sp(0)],
    ['echoTime', 'Temps écho', { ...K.ms(1, 1900, 250), small: true }], ['echoBack', 'Répétitions', { ...pct(30, 95), small: true }], ['echoMix', 'Écho', sp(0)], ['verbSize', 'Taille pièce', sp(50)], ['verbMix', 'Réverb', sp(0)], ['gain', 'Volume', { ...K.db(-24, 24), small: true }]];
  const side = !cur ? [h('h3', {}, 'Ta voix normale'), h('p', { className: 'dim' }, 'Choisis une voix : elle s’ajoute à tes réglages de micro sans les changer. Reclique dessus pour l’éteindre. Chaque voix peut aller sur une touche du Stream Deck ou du clavier.'), h('div', {}, h('button', { onclick: () => send({ c: 'copyVoice', id: '', name: 'Ma voix', strip: c.id }) }, 'Créer une voix de zéro'))]
    : mine ? [h('div', { className: 'row' }, h('input', { type: 'text', value: cur.name, maxLength: 40, 'aria-label': 'Nom de la voix', className: 'grow', 'data-k': 'vname', onchange: e => { set(p('name'), e.target.value); hooks.panel(); } }), h('button', { onclick: () => send({ c: 'copyVoice', id: cur.id, strip: c.id }) }, 'Dupliquer'), h('button', { className: 'bare danger', onclick: () => confirm('Supprimer cette voix ?', `« ${cur.name} » sera retirée, avec ses raccourcis.`, 'Supprimer', () => send({ c: 'removeVoice', id: cur.id })) }, 'Supprimer')), h('div', { className: 'knobs', c: cur.color }, V.map(([k, l, o]) => knob(l, p(k), o)))]
      : [h('div', { className: 'row' }, h('h3', { className: 'grow' }, cur.name), h('button', { onclick: () => useVoice(c, '') }, 'Revenir à ma voix'), h('button', { className: 'main', onclick: () => send({ c: 'copyVoice', id: cur.id, strip: c.id }) }, 'Modifier cette voix')), h('p', { className: 'dim' }, 'Une copie est créée, l’originale reste intacte.')];
  return h('div', { id: 'voice' }, h('div', { className: 'pick' }, S.cfg.voices.map(btn), S.voices.map(btn)), h('div', { className: 'side' }, side));
}

// ---- effets actifs ----
const COLS = [['howl', 'Anti-larsen'], ['aec', 'Anti-écho'], ['denoise', 'Bruit'], ['gate', 'Porte'], ['voice', 'Voix'], ['pitch', 'Hauteur'], ['eq', 'Égaliseur'], ['deess', 'Dé-esseur'], ['comp', 'Compres.'], ['level', 'Niveau auto'], ['sat', 'Saturation'], ['width', 'Largeur'], ['echo', 'Écho'], ['reverb', 'Réverb'], ['limiter', 'Limiteur'], ['duck', 'Baisse auto']];
const flat = e => !e.bands.some(b => b.on && (['lowCut', 'highCut', 'notch', 'bandPass'].includes(b.kind) || b.gain || b.dynamic));
export function fxPage() {
  const s = S.cfg.settings, all = [...S.cfg.strips, ...S.cfg.buses], live = [];
  const open = (c, t) => { S.sel = c.id; S.tab = t === 'eq' ? t : 'rack'; S.focus = t === 'eq' || t === 'rack' ? null : t; S.view = 'mix'; send({ c: 'tap', id: c.id }); hooks.render(); };
  const cell = (c, k, n) => {
    if (k === 'voice' ? !strip(c.id) : !(k in c)) return h('td');
    const p = [listOf(c.id), c.id], on = k === 'voice' ? !!c.voice : c[k].on, idle = on && k === 'eq' && flat(c.eq);
    const tip = `${n} de ${c.name} : ${idle ? 'allumé, mais sans effet (courbe plate)' : on ? 'actif' : 'éteint'}. Double-clic pour régler.`;
    return h('td', {}, h('button', { className: 'cell' + (idle ? ' idle' : ''), c: c.color, 'aria-pressed': String(on), 'aria-label': tip, title: tip, ondblclick: () => open(c, k), onclick: e => { if (e.detail > 1) return; if (k === 'voice') { if (!c.voice && !lastVoice) return open(c, 'voice'); if (c.voice) lastVoice = c.voice; set([...p, 'voice'], c.voice ? '' : lastVoice); } else light(c, p, k, !on); hooks.render(); } }, h('i')));
  };
  const row = c => h('tr', {}, h('th', { c: c.color }, h('button', { className: 'bare cut', title: 'Ouvrir ses réglages', onclick: () => open(c, 'rack') }, h('i', { className: 'dot', style: 'background:var(--c)' }), c.name)), COLS.map(([k, n]) => cell(c, k, n)),
    h('td', {}, h('button', { onclick: () => send({ c: 'many', set: COLS.filter(([k]) => k === 'voice' ? c.voice : k !== 'limiter' && c[k]?.on).map(([k]) => k === 'voice' ? [['strips', c.id, 'voice'], ''] : [[listOf(c.id), c.id, k, 'on'], false]) }) }, 'Tout éteindre')));
  const sw = (label, text, k, v = s[k]) => h('label', { className: 'item check' }, h('input', { type: 'checkbox', checked: v, onchange: e => { set(['settings', k], e.target.checked); hooks.render(); } }), h('div', { className: 'grow' }, h('b', {}, label), h('p', { className: 'dim' }, text)));
  const lower = S.cfg.strips.filter(c => c.duck.on && !c.duckKey).map(c => c.name), key = S.cfg.strips.filter(c => c.duckKey).map(c => c.name);
  const now = h('span', { className: 'dim' });
  const root = h('div', { className: 'page' }, h('div', { className: 'in', style: 'max-width:1280px' },
    h('section', { className: 'sec' }, h('h2', {}, 'Interrupteurs généraux'),
      sw('Son brut', 'Coupe tous les effets d’un coup, sans perdre tes réglages. Seuls les volumes, les flèches et le limiteur restent.', 'raw'),
      h('div', { className: 'item check', style: 'align-items:flex-start' }, h('input', { type: 'checkbox', checked: s.ducking, 'aria-label': 'Baisse automatique', onchange: e => { set(['settings', 'ducking'], e.target.checked); hooks.render(); } }), h('div', { className: 'grow sec', style: 'gap:8px' }, h('div', {}, h('b', {}, 'Baisse automatique '), now, h('p', { className: 'dim' }, !s.ducking ? 'Coupée partout : rien ne baisse tout seul.' : lower.length ? `Quand on parle dans ${key.join(' ou ') || '(aucun canal choisi)'}, le volume baisse sur : ${lower.join(', ')}.` : 'Autorisée, mais aucune entrée ne l’utilise.')),
        s.ducking && h('div', { className: 'row wrap', style: 'gap:6px 16px' }, h('span', { style: 'width:150px' }, 'Qui déclenche ?'), S.cfg.strips.map(c => h('label', { className: 'check' }, h('input', { type: 'checkbox', checked: c.duckKey, onchange: e => { set(['strips', c.id, 'duckKey'], e.target.checked); hooks.render(); } }), c.name))),
        s.ducking && h('div', { className: 'row wrap', style: 'gap:6px 16px' }, h('span', { style: 'width:150px' }, 'Qui baisse ?'), S.cfg.strips.filter(c => !c.duckKey).map(c => h('label', { className: 'check' }, h('input', { type: 'checkbox', checked: c.duck.on, onchange: e => { set(['strips', c.id, 'duck', 'on'], e.target.checked); hooks.render(); } }), c.name))),
        s.ducking && lower.length ? h('div', { className: 'knobs' }, knob('Seuil de voix', ['duck', 'threshold'], { ...K.db(-70, 0, -38), small: true }), S.cfg.strips.filter(c => c.duck.on && !c.duckKey).map(c => h('div', { c: c.color }, knob(c.name, ['strips', c.id, 'duck', 'amount'], { ...K.db(-60, 0, -12), small: true })))) : null))),
    h('section', { className: 'sec' }, h('h2', {}, 'Ce qui agit sur chaque canal'), h('p', { className: 'dim' }, s.raw ? 'Son brut est allumé : ces effets sont tous en pause.' : 'Un clic allume ou éteint. Double-clic pour ouvrir les réglages. Une pastille vide veut dire allumé mais sans effet.'),
      h('div', { style: 'overflow-x:auto' }, h('table', { className: 'fxt' + (s.raw ? ' paused' : '') }, h('thead', {}, h('tr', {}, h('th'), COLS.map(([, n]) => h('th', {}, n)), h('th'))), h('tbody', {}, all.map(row)))))));
  root.tick = () => { const l = S.cfg.strips.filter(c => (S.m.s[c.id]?.[7] || 0) > .5).map(c => c.name), t = l.length ? `En cours sur ${l.join(', ')}` : ''; if (now.textContent !== t) now.textContent = t; };
  return root;
}

// ---- son entendu deux fois ----
/** Applis entendues en direct ET rejouées par Sam Mix dans la même sortie : ça sonne comme une réverb. */
export function doubled() {
  const def = S.dev.find(d => d.output && d.default), same = b => b.output.kind === 'device' && !b.mute && (b.output.id === 'default' || b.output.id === def?.id);
  return S.cfg.strips.filter(s => ['app', 'group'].includes(s.source.kind) && !s.source.silence && !s.mute).map(s => [s, S.cfg.buses.filter(b => same(b) && s.sends[b.id]?.on && !s.sends[b.id].mute)]).filter(x => x[1].length);
}
/** Une carte son captée en entier contient aussi les applis qui ont déjà leur entrée : elles arrivent deux fois. */
export function captured() {
  const def = S.dev.find(d => d.output && d.default), all = S.cfg.strips.filter(s => !s.mute), apps = all.filter(s => ['app', 'group'].includes(s.source.kind));
  return apps.length ? all.filter(s => s.source.kind === 'loopback' && def && (s.source.id === 'default' || s.source.id === def.id || s.source.name === def.name)) : [];
}
export function fixCapture() {
  const l = captured(), has = S.cfg.strips.some(s => s.source.kind === 'group' && s.source.id === 'other');
  l.forEach((s, i) => {
    if (!has && !i) return set(['strips', s.id, 'source'], { ...s.source, kind: 'group', id: 'other', name: 'Son du PC', silence: false });
    // « Autres applis » prend le relais : elle garde toutes les sorties où la carte son arrivait.
    const o = S.cfg.strips.find(x => x.source.kind === 'group' && x.source.id === 'other') || l[0];
    for (const [k, v] of Object.entries(s.sends)) if (v.on && !v.mute && !o.sends[k]?.on) send({ c: 'link', from: o.id, to: k, on: true });
    send({ c: 'remove', id: s.id });
  }); flush();
  toast('Corrigé : chaque appli n’arrive plus qu’une fois. Ctrl + Z pour annuler.');
}
export function fixDouble() {
  const l = doubled(), names = l.map(([s]) => s.name).join(', ');
  const free = S.dev.filter(d => d.output && !d.default && !S.cfg.buses.some(b => b.output.id === d.id || b.output.name === d.name)), best = free.find(d => /hi-?fi cable/i.test(d.name)) || free.find(d => /cable/i.test(d.name));
  let sink = (free.find(d => d.id === S.cfg.settings.sink.id) || best)?.id || '';
  const go = h('button', { className: 'main', disabled: !sink, onclick: () => { const d = free.find(x => x.id === sink); set(['settings', 'sink'], { id: d.id, name: d.name }); flush(); send({ c: 'many', set: l.map(([s]) => [['strips', s.id, 'source', 'silence'], true]) }); w.close(); } }, 'Tout passer par Sam Mix');
  const w = dialog('Son entendu deux fois', h('div', { className: 'sec', style: 'max-width:620px;gap:18px' }, h('p', {}, `${names} : le son sort en direct, puis Sam Mix le rejoue juste après dans la même sortie. C’est ce décalage qui sonne comme une réverb.`),
    h('div', { className: 'item', style: 'background:var(--well);align-items:flex-start' }, h('div', { className: 'grow sec', style: 'gap:8px' }, h('h3', {}, 'Garder le son direct'), h('p', { className: 'dim' }, 'Le plus simple. Sam Mix arrête de les rejouer dans ton casque. Leur volume se règle dans Windows, et tu peux toujours les envoyer sur Discord.'), h('div', {}, h('button', { className: sink ? '' : 'main', onclick: () => { send({ c: 'many', set: l.flatMap(([s, bs]) => bs.map(b => [['strips', s.id, 'sends', b.id, 'on'], false])) }); w.close(); } }, 'Garder le son direct')))),
    h('div', { className: 'item', style: 'background:var(--well);align-items:flex-start' }, h('div', { className: 'grow sec', style: 'gap:8px' }, h('h3', {}, 'Tout passer par Sam Mix'), h('p', { className: 'dim' }, 'Tu gardes volume, EQ et effets sur chaque appli. Leur son direct part dans une « sortie muette » : une sortie que tu n’écoutes pas.'),
      free.length ? h('div', { className: 'row' }, choose([['', 'Choisir la sortie muette'], ...free.map(d => [d.id, d.name])], sink, v => { sink = v; go.disabled = !v; }, { className: 'grow' }), go) : null,
      !best && h('div', { className: 'row' }, h('span', { className: 'dim grow' }, 'Hi-Fi Cable (gratuit) est fait pour ça.'), h('button', { onclick: () => send({ c: 'openUrl', u: 'cable' }) }, 'Télécharger'))))), c => h('button', { onclick: c }, 'Fermer'));
}

// ---- applis par type ----
export function sortApps() {
  const d = dialog('Classer mes applis', h('div', { className: 'sec', style: 'width:640px;max-width:100%' }, h('p', { className: 'dim' }, 'Chaque appli va toute seule dans l’entrée de son type. Une appli apparaît ici dès qu’elle a joué un son. Si elle a déjà sa propre entrée, elle n’est pas prise en double.'),
    h('div', { className: 'list' }, S.cfg.apps.length ? S.cfg.apps.map(a => h('div', { className: 'item', style: 'background:var(--well)' }, h('div', { className: 'grow' }, h('b', { className: 'cut', style: 'display:block' }, a.name || a.exe), h('small', { className: 'dim' }, a.exe, a.chosen ? '' : ' (classée automatiquement)')), choose(S.types, a.kind, v => { set(['apps'], S.cfg.apps.map(x => x.exe === a.exe ? { ...x, kind: v, chosen: true } : x)); flush(); }, { 'aria-label': 'Type de ' + a.name, style: 'width:200px' }))) : h('p', { className: 'dim' }, 'Aucune appli pour l’instant. Lance de la musique ou un jeu, puis reviens.'))), c => h('button', { className: 'main', onclick: c }, 'Terminé'));
  return d;
}

const PAN = { min: -1, max: 1, def: 0, step: .02, small: true, fmt: v => Math.abs(v) < .01 ? 'centre' : `${num(Math.abs(v) * 100, 0)} ${v < 0 ? 'G' : 'D'}` };
function inputBits(c, base) {
  const s = c.source;
  return [h('div', { className: 'field' }, h('span', { className: 'cut', style: 'max-width:190px', title: s.name || s.id }, s.kind === 'none' ? 'Rien de branché' : s.name || s.id), h('button', { onclick: () => hooks.pickFor(c.id) }, 'Changer la source')),
    knob('Gain', [...base, 'trim'], tiny(K.db(-24, 24))), knob('Balance', [...base, 'pan'], PAN), field('Canaux', choose(CH_OPT, c.chan, v => set([...base, 'chan'], v), { style: 'width:150px' })), check('Phase inversée', [...base, 'invert']),
    s.kind === 'gen' && [field('Son', choose([['sine', 'Sinus'], ['square', 'Carré'], ['saw', 'Dent de scie'], ['pink', 'Bruit rose'], ['white', 'Bruit blanc'], ['sweep', 'Balayage 20 Hz à 20 kHz']], s.wave, v => set([...base, 'source', 'wave'], v))), knob('Fréquence', [...base, 'source', 'freq'], tiny(K.hz(20, 20000, 440)))],
    s.kind === 'group' && s.id === 'other' && h('p', { className: 'dim', style: 'max-width:330px;margin:0' }, (l => l.length ? `Tout le son du PC, sauf ce qui a déjà son entrée : ${l.join(', ')}.` : 'Tout le son du PC, sons de Windows compris.')(S.cfg.strips.filter(x => x.id !== c.id && ['app', 'group'].includes(x.source.kind)).map(x => x.name))),
    s.kind === 'group' && s.id !== 'other' && h('div', { className: 'field' }, h('span', { className: 'cut', style: 'max-width:210px' }, S.cfg.apps.filter(a => a.kind === s.id).map(a => a.name || a.exe).join(', ') || 'Aucune appli connue'), h('button', { onclick: sortApps }, 'Classer mes applis')),
    (s.kind === 'app' || s.kind === 'group') && silence(c, base)].flat().filter(Boolean);
}
function silence(c, base) {
  const ok = S.cfg.settings.sink.name;
  return h('label', { className: 'check', style: 'max-width:300px' }, h('input', { type: 'checkbox', checked: c.source.silence, onchange: e => { if (e.target.checked && !ok) { e.target.checked = false; toast('Choisis d’abord une « sortie muette » dans Réglages', 'warn'); return; } set([...base, 'source', 'silence'], e.target.checked); } }), h('span', {}, c.source.kind === 'group' ? 'Couper le son direct de ces applis' : 'Couper le son direct de l’appli', h('br'), h('small', { className: 'dim' }, 'Tu ne l’entends plus qu’à travers le mixeur.')));
}
function outputBits(c, base) {
  return [h('div', { className: 'field' }, h('span', { className: 'cut', style: 'max-width:200px', title: c.output.name }, c.output.kind === 'none' ? 'Rien de branché' : c.output.name || c.output.id), h('div', { className: 'row' }, h('button', { onclick: () => hooks.pickFor(c.id) }, 'Changer'), h('button', { onclick: () => send({ c: 'tone', id: c.id }) }, 'Tester'))),
    knob('Balance', [...base, 'pan'], PAN), field('Canaux', choose(CH_OPT, c.chan, v => set([...base, 'chan'], v), { style: 'width:150px' })),
    h('label', { className: 'check', title: 'Le bouton Solo ne change que ces sorties. Discord continue de tout recevoir.' }, h('input', { type: 'checkbox', checked: c.listen, onchange: e => { set([...base, 'listen'], e.target.checked); refresh(); } }), 'Sortie d’écoute'),
    c.output.kind === 'vban' && field('Nom du flux', h('input', { type: 'text', value: c.output.stream, maxLength: 16, onchange: e => set([...base, 'output', 'stream'], e.target.value) }))].filter(Boolean);
}

// ---- choix d'une source ou d'une sortie ----
export function pickSource(done, add) {
  let d; const ins = S.dev.filter(x => !x.output), outs = S.dev.filter(x => x.output);
  const b = (name, src, sub) => h('button', { onclick: () => { d.close(); done(src, name); } }, h('b', { className: 'cut', style: 'display:block' }, name), sub && h('small', { className: 'dim cut', style: 'display:block' }, sub));
  const text = (label, ph, fn) => { const i = h('input', { type: 'text', placeholder: ph, className: 'grow' }); const go = () => { if (i.value.trim()) { d.close(); fn(i.value.trim()); } }; i.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); go(); } }; return h('div', { className: 'row' }, h('span', { style: 'width:200px' }, label), i, h('button', { onclick: go }, 'Utiliser')); };
  d = dialog(add ? 'Ajouter une entrée' : 'Changer la source', h('div', { className: 'sec', style: 'width:700px;max-width:100%;gap:18px' },
    !S.cfg.strips.some(s => s.source.kind === 'group' && s.source.id === 'other') && h('div', { className: 'sec' }, h('h3', {}, 'Tout le son du PC'), h('div', { className: 'choices one' }, b('Son du PC', { kind: 'group', id: 'other', name: 'Son du PC' }, 'Toutes les applis, sauf celles qui ont déjà leur entrée. Aucune carte son ni pilote à choisir.'))),
    h('div', { className: 'sec' }, h('div', { className: 'row' }, h('h3', { className: 'grow' }, 'Un type d’applis'), h('button', { onclick: () => { d.close(); sortApps(); } }, 'Classer mes applis')), h('div', { className: 'choices' }, S.types.filter(([k]) => k !== 'other' && !S.cfg.strips.some(s => s.source.kind === 'group' && s.source.id === k)).map(([k, n]) => b(n, { kind: 'group', id: k, name: n }, S.cfg.apps.filter(a => a.kind === k).map(a => a.name || a.exe).join(', ') || { games: 'Tous les jeux que tu lances', chat: 'Discord, Teams, WhatsApp…', music: 'Spotify, Deezer…', web: 'Chrome, Edge, Firefox…', video: 'VLC, OBS, montage…', other: 'Tout le reste' }[k])))),
    h('div', { className: 'sec' }, h('h3', {}, 'Une appli précise'), S.apps.length ? h('div', { className: 'choices' }, S.apps.map(a => b(a.name, { kind: 'app', id: a.exe, name: a.name }, a.exe))) : null, h('p', { className: 'dim' }, 'Ton appli n’est pas là ? Fais-lui jouer un son, elle apparaîtra ici.')),
    h('div', { className: 'sec' }, h('h3', {}, 'Un micro ou une entrée'), h('div', { className: 'choices' }, b('Micro par défaut', { kind: 'device', id: 'default', name: 'Micro par défaut de Windows' }, 'Suit le choix de Windows'), ins.map(x => b(x.name, { kind: 'device', id: x.id, name: x.name })))),
    h('div', { className: 'sec' }, h('h3', {}, 'Tout ce qui sort d’une carte son'), h('div', { className: 'choices' }, outs.map(x => b(x.name, { kind: 'loopback', id: x.id, name: x.name })))),
    h('div', { className: 'sec' }, h('h3', {}, 'Autre'), h('div', { className: 'choices' }, !S.cfg.strips.some(s => s.source.kind === 'sounds') && b('Lanceur de sons', { kind: 'sounds', name: 'Lanceur de sons' }), b('Musique ou fichier audio', { kind: 'file', name: '' }, 'Lecteur avec pause et avance'), b('Générateur', { kind: 'gen', name: 'Générateur', wave: 'sine', freq: 440 }, 'Sinus, bruit rose, balayage')),
      text('Un autre PC (VBAN)', 'Nom du flux', v => done({ kind: 'vban', id: v, name: 'VBAN ' + v }, v)))), c => h('button', { onclick: c }, 'Annuler'));
}
export function pickOutput(done, add) {
  let d; const b = (name, o, sub) => h('button', { onclick: () => { d.close(); done(o, name); } }, h('b', { className: 'cut', style: 'display:block' }, name), sub && h('small', { className: 'dim' }, sub));
  const i = h('input', { type: 'text', placeholder: '192.168.1.20', className: 'grow' });
  d = dialog(add ? 'Ajouter une sortie' : 'Changer la sortie', h('div', { className: 'sec', style: 'width:620px;max-width:100%;gap:18px' },
    h('div', { className: 'choices' }, b('Sortie par défaut', { kind: 'device', id: 'default', name: 'Sortie par défaut de Windows' }, 'Suit le choix de Windows'), S.dev.filter(x => x.output).map(x => b(x.name, { kind: 'device', id: x.id, name: x.name }, /cable input/i.test(x.name) ? 'À choisir comme micro dans Discord : ' + x.name.replace(/input/i, 'Output') : ''))),
    h('div', { className: 'row' }, h('span', { style: 'width:200px' }, 'Un autre PC (VBAN)'), i, h('button', { onclick: () => { if (i.value.trim()) { d.close(); done({ kind: 'vban', id: i.value.trim(), name: 'VBAN vers ' + i.value.trim(), stream: 'SamMix' }, 'Autre PC'); } } }, 'Utiliser'))), c => h('button', { onclick: c }, 'Annuler'));
}
hooks.addSource = pos => pickSource((source, name) => send({ c: 'addStrip', pos, source, name: source.kind === 'file' ? 'Musique' : source.kind === 'device' || source.kind === 'loopback' ? short(name) : name }), true);
hooks.pickFor = id => strip(id) ? pickSource(v => set(['strips', id, 'source'], v)) : pickOutput(v => set(['buses', id, 'output'], v));
hooks.addOutput = pos => pickOutput((output, name) => send({ c: 'addBus', pos, output, name: short(name) }), true);
const short = n => n.replace(/\s*\(.*$/, '').slice(0, 24) || n.slice(0, 24);

// ---- sauvegardes ----
const when = t => { const d = new Date(t); return d.toLocaleDateString('fr-FR', { day: 'numeric', month: 'long' }) + ' à ' + d.toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' }); };
export function savesPage() {
  const mine = S.saves.filter(s => !s.auto), auto = S.saves.filter(s => s.auto);
  const name = h('input', { type: 'text', placeholder: 'Nom, par exemple « Stream »', maxLength: 60, className: 'grow', 'data-k': 'savename' });
  const save = () => { const n = name.value.trim(); if (!n) return name.focus(); const go = () => { flush(); send({ c: 'save', name: n }); }; mine.some(s => s.name.toLowerCase() === n.toLowerCase()) ? confirm('Remplacer la sauvegarde ?', `« ${n} » existe déjà. Son contenu sera remplacé par les réglages actuels.`, 'Remplacer', go) : go(); };
  name.onkeydown = e => { if (e.key === 'Enter') save(); };
  const row = s => h('div', { className: 'item' }, h('div', { className: 'grow' }, h('b', { className: 'cut', style: 'display:block' }, s.auto ? when(s.created) : s.name), h('span', { className: 'dim' }, s.auto ? s.reason : when(s.created), `, ${s.strips} entrée${s.strips > 1 ? 's' : ''} et ${s.buses} sortie${s.buses > 1 ? 's' : ''}`)),
    h('button', { onclick: () => send({ c: 'peek', file: s.file }) }, 'Charger'),
    h('button', { className: 'bare', 'aria-label': 'Autres actions', onclick: e => menu(e.currentTarget, [!s.auto && ['Renommer', () => ask('Renommer', 'Nouveau nom', s.name, 'Renommer', n => send({ c: 'renameSave', file: s.file, name: n }))], ['Exporter vers un fichier', () => send({ c: 'exportSave', file: s.file })], ['Supprimer', () => confirm('Supprimer cette sauvegarde ?', 'Elle ne pourra pas être récupérée.', 'Supprimer', () => send({ c: 'deleteSave', file: s.file })), 'danger']]) }, '⋯'));
  return h('div', { className: 'page' }, h('div', { className: 'in' },
    h('section', { className: 'sec' }, h('h2', {}, 'Sauvegarder les réglages actuels'), h('div', { className: 'row' }, name, h('button', { className: 'main', onclick: save }, 'Sauvegarder'), h('button', { onclick: () => send({ c: 'importSave' }) }, 'Importer un fichier'), h('button', { onclick: () => send({ c: 'openSaves' }) }, 'Ouvrir le dossier')), h('p', { className: 'dim' }, 'Tout est gardé : branchements, EQ, effets, sons, raccourcis. Au chargement, tu peux envoyer chaque entrée et chaque sortie vers un autre périphérique.')),
    h('section', { className: 'sec' }, h('h2', {}, 'Mes sauvegardes'), mine.length ? h('div', { className: 'list' }, mine.map(row)) : h('p', { className: 'dim' }, 'Aucune pour l’instant. Donne un nom ci-dessus pour créer la première.')),
    h('section', { className: 'sec' }, h('h2', {}, 'Sauvegardes automatiques'), h('p', { className: 'dim' }, 'Les 3 dernières seulement : la plus récente remplace la plus ancienne. Tes sauvegardes à toi ne sont jamais effacées.'), h('div', { className: 'list' }, auto.map(row))),
    h('section', { className: 'sec' }, h('h2', {}, 'Tout emporter'), h('p', { className: 'dim' }, 'Un seul fichier avec tes réglages, tes sauvegardes, tes préréglages et tes sons. Pratique pour un autre PC ou avant de réinstaller Windows.'), h('div', { className: 'row' }, h('button', { onclick: () => { flush(); send({ c: 'exportAll' }); } }, 'Tout exporter'), h('button', { onclick: () => confirm('Importer un export complet ?', 'Tes réglages actuels seront remplacés. Ils sont gardés dans les sauvegardes automatiques. Tes sauvegardes manuelles restent.', 'Choisir le fichier', () => send({ c: 'importAll' })) }, 'Tout importer')))));
}
/** Avant de charger : chaque entrée et chaque sortie peut être redirigée. */
hooks.peek = ({ file, cfg }) => {
  const map = {}, info = S.saves.find(s => s.file === file);
  const ins = S.dev.filter(d => !d.output), outs = S.dev.filter(d => d.output);
  const gone = o => (o.kind === 'device' || o.kind === 'loopback') && o.id !== 'default' && !S.dev.some(d => d.id === o.id || d.name === o.name);
  const line = (c, o, isBus) => {
    const list = [['', gone(o) ? `Introuvable : ${o.name}` : `Comme avant : ${o.kind === 'none' ? 'rien' : o.name || o.id}`]];
    const J = JSON.stringify;
    if (isBus) list.push(['Sorties', [J({ kind: 'device', id: 'default', name: 'Sortie par défaut de Windows' }), 'Sortie par défaut'], ...outs.map(d => [J({ kind: 'device', id: d.id, name: d.name }), d.name])]);
    else list.push(['Micros et entrées', [J({ kind: 'device', id: 'default', name: 'Micro par défaut de Windows' }), 'Micro par défaut'], ...ins.map(d => [J({ kind: 'device', id: d.id, name: d.name }), d.name])], ['Applis', ...S.apps.map(a => [J({ kind: 'app', id: a.exe, name: a.name }), a.name])], ['Ce qui sort d’une carte son', ...outs.map(d => [J({ kind: 'loopback', id: d.id, name: d.name }), d.name])]);
    list.push(['Autre', [J({ kind: 'none' }), 'Ne rien brancher']]);
    const opts = list.map((l, i) => i ? { label: l[0], items: l.slice(1) } : l).filter(l => !l.items || l.items.length);
    return h('tr', {}, h('td', { c: c.color }, h('span', { className: 'row' }, h('i', { className: 'dot', style: 'background:var(--c)' }), c.name)), h('td', {}, choose(opts, '', v => { if (v) map[c.id] = JSON.parse(v); else delete map[c.id]; }, { style: `width:340px;${gone(o) ? 'border-color:var(--red)' : ''}`, 'aria-label': c.name })));
  };
  const all = h('input', { type: 'checkbox' });
  dialog(`Charger « ${info?.auto ? when(info.created) : info?.name ?? ''} »`, h('div', { className: 'sec' }, h('table', {}, h('tr', {}, h('th', {}, 'Entrées'), h('th', {}, 'Brancher sur')), cfg.strips.map(s => line(s, s.source)), h('tr', {}, h('th', { style: 'padding-top:14px' }, 'Sorties'), h('th')), cfg.buses.map(b => line(b, b.output, true))),
    h('label', { className: 'check' }, all, 'Reprendre aussi les sons, les raccourcis et les réglages de l’appli')),
    c => [h('button', { onclick: c }, 'Annuler'), h('button', { className: 'main', onclick: () => { c(); send({ c: 'load', file, map, all: all.checked }); } }, 'Charger')]);
};

// ---- raccourcis ----
export const ACT = { mute: 'Couper / rétablir', talk: 'Appuyer pour parler', hush: 'Couper tant que j’appuie', solo: 'Solo', up: 'Monter le volume', down: 'Baisser le volume', send: 'Relier / délier une sortie', sound: 'Jouer un son', dim: 'Baisser tout / revenir', replay: 'Garder les 30 dernières secondes', voice: 'Mettre / enlever une voix', voiceHold: 'Voix tant que j’appuie', soundStop: 'Arrêter tous les sons', play: 'Lancer la musique d’une entrée', load: 'Charger une sauvegarde', record: 'Enregistrer / arrêter', show: 'Afficher Sam Mix' };
const MOD = { ControlLeft: 'Ctrl', ControlRight: 'Ctrl droit', ShiftLeft: 'Maj', ShiftRight: 'Maj droite', AltLeft: 'Alt', AltRight: 'Alt Gr', MetaLeft: 'Windows', MetaRight: 'Windows droit' };
export function capture(done) {
  const held = new Map(), out = h('kbd', { style: 'font-size:22px;padding:10px 20px' }, 'Appuie sur une touche');
  const nm = e => MOD[e.code] || (/^Numpad/.test(e.code) ? 'Pavé ' + (e.key.length < 2 ? e.key : e.code.slice(6)) : e.key === ' ' ? 'Espace' : e.key.length === 1 ? e.key.toUpperCase() : e.key);
  let best = new Map(), end = false;
  const fin = () => { if (end || !best.size) return; end = true; d.close(); done([...best.keys()], [...best.values()].join(' + ')); };
  const down = e => { e.preventDefault(); e.stopPropagation(); if (e.repeat || !e.code) return; held.set(e.code, nm(e)); if (held.size >= best.size) best = new Map(held); out.textContent = [...best.values()].join(' + '); };
  const up = e => { e.preventDefault(); e.stopPropagation(); held.delete(e.code); if (!held.size) fin(); };
  const mouse = e => { if (e.button < 1 || e.button === 2) return; e.preventDefault(); held.set('Mouse' + ({ 1: 3, 3: 4, 4: 5 }[e.button]), 'Souris ' + ({ 1: 'milieu', 3: '4', 4: '5' }[e.button])); best = new Map(held); fin(); };
  const d = dialog('Nouvelle touche', h('div', { style: 'display:grid;justify-items:center;gap:14px;width:380px;padding:14px' }, out, h('p', { className: 'dim' }, 'Une touche, une combinaison ou un bouton latéral de la souris.')), c => h('button', { onclick: c }, 'Annuler'));
  addEventListener('keydown', down, true); addEventListener('keyup', up, true); addEventListener('mousedown', mouse, true);
  d.addEventListener('close', () => { removeEventListener('keydown', down, true); removeEventListener('keyup', up, true); removeEventListener('mousedown', mouse, true); });
}
export const chans = () => [{ label: 'Entrées', items: S.cfg.strips.map(s => [s.id, s.name]) }, { label: 'Sorties', items: S.cfg.buses.map(b => [b.id, b.name]) }];
const HELP = [
  ['Tous les volumes et tous les boutons ronds', [['Double-clic', 'Taper la valeur'], ['Ctrl + clic', 'Remettre d’origine'], ['Clic droit', 'Menu : taper, copier, coller'], ['Molette', 'Un cran, à choisir dans Réglages'], ['Maj', 'Réglage fin']]],
  ['Dans la case où tu tapes', [['−12,5', 'Va à −12,5 dB'], ['50 %', 'Moitié de l’amplitude, soit −6 dB'], ['++3 ou --3', 'Ajoute ou enlève 3 dB'], ['coupé', 'Descend tout en bas'], ['↑ ↓', 'Change d’une unité'], ['Échap', 'Laisse comme avant']]],
  ['Tranches', [['Tirer le titre', 'Déplacer'], ['Tirer entre deux tranches', 'Changer la largeur (Maj : toutes)'], ['Double-clic sur le titre', 'Réduire'], ['Clic droit sur le titre', 'Renommer, couleur, dupliquer…'], ['Ctrl + clic sur le titre', 'Lier plusieurs volumes'], ['Nom rouge qui clignote', 'L’entrée s’est arrêtée. Un clic : vu'], ['Nom jaune qui clignote', 'Le micro sature'], ['Ctrl + clic sur Muet', 'Couper tous les autres'], ['Ctrl + clic sur Solo', 'Garder ce solo seulement'], ['Clic droit sur une sortie', 'Régler le niveau de chaque envoi'], ['Clic sur le vumètre', 'Remettre à zéro le plus fort atteint']]],
  ['Clavier, sur la tranche choisie', [['← →', 'Tranche d’à côté'], ['↑ ↓', 'Volume'], ['V', 'Taper le volume'], ['0', 'Volume à 0 dB'], ['M  /  S', 'Muet, Solo (avec Maj : les autres)'], ['E  /  F  /  P', 'Égaliseur, Effets, Plein écran'], ['G  /  L', 'Lier, Verrouiller le volume'], ['R  /  D', 'Réduire la tranche, Baisser tout'], ['F2  /  Suppr', 'Renommer, Supprimer'], ['Ctrl + C  /  V  /  D', 'Copier, coller les effets, dupliquer']]],
  ['Branchements', [['Clic molette sur une flèche', 'L’enlever'], ['Clic molette sur un bloc', 'Le couper'], ['Double-clic sur un bloc', 'Le réduire'], ['Alt + molette sur une flèche', 'Son volume'], ['Tirer le coin d’un bloc', 'Changer sa taille'], ['Double-clic dans le vide', 'Ajouter une entrée ou une sortie'], ['Ctrl + 0', 'Zoom à 100 %']]],
  ['Effets, égaliseur et sons', [['Clic droit sur un effet', 'Réduire, copier, coller, masquer'], ['Tirer entre deux effets', 'Changer leur largeur'], ['Double-clic sur le titre d’un effet', 'Le réduire'], ['Ctrl + clic sur une bande d’EQ', 'L’allumer ou la couper'], ['Espace sur un son', 'L’écouter'], ['Tirer un rond sur la forme d’un son', 'Fondu au début ou à la fin'], ['Tirer le trait du Retard', 'Changer le retard d’une sortie'], ['Alt + molette sur un son', 'Son volume'], ['Échap, page Sons', 'Tout arrêter']]],
  ['Partout', [['Ctrl + 1 à 7', 'Changer de page'], ['Ctrl + Z  /  Y', 'Annuler, rétablir'], ['Ctrl + S', 'Sauvegarder'], ['? ou F1', 'Cette aide']]],
];
/** « Ctrl + C / V » devient des touches dessinées, « Double-clic sur un bloc » un geste puis sa cible. */
const KEYS = /^(Ctrl|Alt|Maj|Échap|Espace|Suppr|F\d+|[A-Z0-9?]|[←→↑↓]|coupé|[−+-].*|\d+ %)$/, MOUSE = /^(Double-clic|Clic droit|Clic molette|Clic|clic|Molette|molette|Tirer)(?=$|[ ,])/;
function how(t) {
  const out = []; let m;
  const word = w => { w = w.trim(); if (!w) return; if (KEYS.test(w)) out.push(h('kbd', { className: 'kcap' }, w)); else if (m = w.match(MOUSE)) { out.push(h('span', { className: 'act' }, m[1])); if (w.length > m[1].length) out.push(h('span', {}, w.slice(m[1].length).trim())); } else if ((m = w.match(/^(\S+?),? (.+)$/)) && KEYS.test(m[1])) { out.push(h('kbd', { className: 'kcap' }, m[1])); m[2].split(' ').every(x => KEYS.test(x)) ? m[2].split(' ').forEach(word) : out.push(h('span', {}, m[2])); } else out.push(h('span', {}, w)); };
  t.split(/( \+ |\s+\/\s+| ou )/).forEach((p, i) => i % 2 ? out.push(h('i', { className: 'and' }, p.trim())) : word(p));
  return h('div', { className: 'how' }, out);
}
export function helpList() {
  const box = h('div', { className: 'sheets' }), flat = t => t.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '');
  const fill = q => { const l = HELP.map(([t, r]) => [t, flat(t).includes(q) ? r : r.filter(([k, d]) => flat(k + ' ' + d).includes(q))]).filter(([, r]) => r.length);
    box.replaceChildren(...l.length ? l.map(([t, r]) => h('table', { className: 'sheet' }, h('caption', {}, t), h('thead', {}, h('tr', {}, h('th', {}, 'Ce que tu fais'), h('th', {}, 'Ce que ça donne'))), h('tbody', {}, r.map(([k, d]) => h('tr', {}, h('td', {}, how(k)), h('td', {}, d)))))) : [h('p', { className: 'dim' }, 'Aucun geste ne correspond. Essaie un autre mot.')]); };
  fill(''); return h('div', { className: 'sheets' }, h('input', { type: 'search', className: 'finder', placeholder: 'Chercher un geste', 'aria-label': 'Chercher un geste', oninput: e => fill(flat(e.target.value.trim())) }), box);
}
export const helpBox = () => { const d = dialog('Souris et clavier', helpList(), c => [h('button', { className: 'main', onclick: c }, 'Fermer')]); d.classList.add('large'); d.scrollTop = 0; };
// ---- réglages ----
export function guide() {
  const has = re => S.dev.some(d => re.test(d.name)), a = has(/VB-Audio Virtual Cable/i), b = has(/hi-?fi cable/i);
  const step = (ok, t, d, btn) => h('div', { className: 'item', style: 'align-items:flex-start' }, h('i', { className: 'dot ' + (ok ? 's1' : ''), style: 'margin-top:7px' }), h('div', { className: 'grow' }, h('b', {}, t), h('p', { className: 'dim' }, d)), !ok && btn);
  dialog('Mise en route', h('div', { className: 'sec', style: 'max-width:640px' },
    step(a, a ? 'VB-CABLE est installé' : 'Installe VB-CABLE (gratuit)', 'C’est le « micro virtuel » : ce que tu envoies dans « CABLE Input » ressort comme un micro nommé « CABLE Output ».', h('button', { onclick: () => send({ c: 'openUrl', u: 'cable' }) }, 'Télécharger')),
    step(S.cfg.buses.some(x => /cable input/i.test(x.output.name)), 'Relie ta sortie « Micro virtuel » à CABLE Input', 'Dans le mixeur, clique sur le nom du périphérique sous « Micro virtuel ».'),
    step(false, 'Dans Discord, choisis « CABLE Output » comme micro', 'Paramètres > Voix et vidéo > Périphérique d’entrée. Coupe aussi la suppression de bruit de Discord, Sam Mix s’en charge.'),
    step(b, b ? 'Hi-Fi Cable est installé' : 'En option : Hi-Fi Cable (gratuit)', 'Sert de « sortie muette » : tu pourras régler Spotify ou un jeu séparément sans l’entendre en double.', h('button', { onclick: () => send({ c: 'openUrl', u: 'cable' }) }, 'Télécharger'))),
    c => h('button', { className: 'main', onclick: () => { c(); if (!S.cfg.settings.guideSeen) set(['settings', 'guideSeen'], true); } }, 'Fermer'));
}
