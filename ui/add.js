// « Ajouter » : deux panneaux, ce qui rentre et là où ça sort. Une couleur par catégorie.
import { S, h, send, strip, dialog, toast, hooks, clamp, dragging } from './core.js';
import { sortApps, icon } from './panels.js';

const D = {
  pc: 'M2 3h14v9.500H2zM6.500 15.500h5M9 12.500v3', apps: 'M2.500 2.500h5v5h-5zM10.500 2.500h5v5h-5zM2.500 10.500h5v5h-5zM10.500 10.500h5v5h-5z', app: 'M2 3.500h14v11H2zM2 6.800h14M4.300 5.200v.1M6.500 5.200v.1', mic: 'M9 2a2.500 2.500 0 0 1 2.500 2.500v4a2.500 2.500 0 0 1-5 0v-4A2.500 2.500 0 0 1 9 2zM4 9a5 5 0 0 0 10 0M9 14v2',
  card: 'M2 7v4h3l4 3.500v-11L5 7zM12 6.500a3.500 3.500 0 0 1 0 5M14.200 4.300a6.600 6.600 0 0 1 0 9.400', play: 'M5 3l10 6-10 6z', node: 'M2 4.500h3.500c3 0 3 4.500 6 4.500M2 13.500h3.500c3 0 3-4.500 6-4.500M11.500 9H16M13.500 6.500L16 9l-2.500 2.500', head: 'M2.500 11.500V9a6.500 6.500 0 0 1 13 0v2.500M2.500 11h3v4.500h-3zM12.500 11h3v4.500h-3z',
  bt: 'M5 5.500l8 7L9 16V2l4 3.500-8 7', net: 'M1.500 7a10.600 10.600 0 0 1 15 0M4.200 9.900a6.800 6.800 0 0 1 9.600 0M6.900 12.700a3 3 0 0 1 4.200 0M9 15.400v.1', cable: 'M6 2v4M12 2v4M4 6h10v3a5 5 0 0 1-10 0zM9 14v2.500', tv: 'M1.500 3.500h15v9.500h-15zM6 15.800h6', speaker: 'M4.500 1.500h9v15h-9zM9 4.800v.1M9 14a2.700 2.700 0 1 0 0-5.400A2.700 2.700 0 0 0 9 14z',
};
const svg = k => `<svg viewBox="0 0 18 18" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="${D[k]}"/></svg>`;
/** Nom court. « Haut-parleurs (Echo Dot) » devient « Echo Dot » : le premier mot ne dit rien. */
const short = n => { const m = n.match(/^(.*?)\s*\((?:\d+-\s*)?(.+)\)$/); return (m && /^(haut-parleurs?|speakers?|casque.*|headphones?|headset|écouteurs?|micro(phone)?|numérique.*|digital.*|line.*|entrée.*)$/i.test(m[1]) ? m[2] : m?.[1] || n).slice(0, 24); };
const isCable = d => d.kind === 'cable';

/** Appareils vus sur le réseau. Une réponse peut se perdre : chacun reste affiché pendant quelques recherches. */
const seen = new Map(); let paired = [], notes = [], round = 0, live = null;
hooks.net = m => { if (m.one) { for (const d of m.net) seen.set(d.id, { ...d, at: round + 99 }); return live?.(); } if (m.deep) notes = m.notes; round++; for (const d of m.net) seen.set(d.id, { ...d, at: round }); for (const [k, d] of seen) if (round - d.at > 6) seen.delete(k); paired = m.paired; live?.(true); };
hooks.state = () => live?.();

/** Ce qui peut entrer : [titre, dessin, couleur, éléments, note]. Un élément : [nom, réglage, détail, déjà là, dessin]. */
function inputs(used) {
  const has = f => used && S.cfg.strips.some(s => f(s.source)), group = id => has(s => s.kind === 'group' && s.id === id), dev = (d, kind) => has(s => s.kind === kind && (s.id === d.id || s.name === d.name));
  const what = { games: 'Tous les jeux que tu lances', chat: 'Discord, Teams, WhatsApp…', music: 'Spotify, Deezer…', web: 'Chrome, Edge, Firefox…', video: 'VLC, OBS, montage…' };
  return [
    ['Micros et entrées', 'mic', 0, [['Micro par défaut', { kind: 'device', id: 'default', name: 'Micro par défaut de Windows' }, 'Suit le choix de Windows', has(s => s.kind === 'device' && s.id === 'default')], ...S.dev.filter(d => !d.output).map(d => [d.name, { kind: 'device', id: d.id, name: d.name }, '', dev(d, 'device')])]],
    ['Applis par type', 'apps', 5, [['Son du PC', { kind: 'group', id: 'other', name: 'Son du PC' }, 'Tout, sauf ce qui a déjà son entrée', group('other')], ...S.types.filter(([k]) => k !== 'other').map(([k, n]) => [n, { kind: 'group', id: k, name: n }, S.cfg.apps.filter(a => a.kind === k).map(a => a.name || a.exe).join(', ') || what[k], group(k)])], null, ['Classer mes applis', sortApps]],
    ['Une appli précise', 'app', 4, S.apps.map(a => [a.name, { kind: 'app', id: a.exe, name: a.name }, a.exe, has(s => s.kind === 'app' && s.id === a.exe)]), S.apps.length ? '' : 'Fais-lui jouer un son, elle apparaîtra ici.'],
    ['Tout ce qui sort d’une carte son', 'card', 1, S.dev.filter(d => d.output).map(d => [d.name, { kind: 'loopback', id: d.id, name: d.name }, '', dev(d, 'loopback')])],
    ['Sons, musique et autre PC', 'play', 6, [['Lanceur de sons', { kind: 'sounds', name: 'Lanceur de sons' }, 'Ta page Sons', has(s => s.kind === 'sounds')], ['Musique ou fichier audio', { kind: 'file', name: '' }, 'Lecteur avec pause et avance'], ['Générateur', { kind: 'gen', name: 'Générateur', wave: 'sine', freq: 440 }, 'Sinus, bruit rose, balayage']], null, null, ['Un autre PC (VBAN)', 'Nom du flux', v => [{ kind: 'vban', id: v, name: 'VBAN ' + v }, v]]],
  ];
}
const FORM = { headphones: 'Casque', screen: 'Écran ou télé branchée en HDMI', speakers: '' };
function outputs(used) {
  const has = f => used && S.cfg.buses.some(b => f(b.output)), dev = d => has(o => o.kind === 'device' && (o.id === d.id || o.name === d.name)), it = (d, sub, draw) => [d.name, { kind: 'device', id: d.id, name: d.name }, sub, dev(d), draw];
  const outs = S.dev.filter(d => d.output), bt = outs.filter(d => d.kind === 'bluetooth'), off = paired.filter(d => !bt.some(b => b.id === d.id || b.name === d.name)), net = [...seen.values()];
  return [
    ['Casque et enceintes', 'head', 5, [['Sortie par défaut', { kind: 'device', id: 'default', name: 'Sortie par défaut de Windows' }, 'Suit le choix de Windows', has(o => o.kind === 'device' && o.id === 'default')], ...outs.filter(d => !isCable(d) && d.kind !== 'bluetooth').map(d => it(d, FORM[d.kind], { headphones: 'head', screen: 'tv' }[d.kind] || 'speaker'))]],
    ['Bluetooth', 'bt', 4, [['Toutes les enceintes Bluetooth', { kind: 'group', id: 'bluetooth', name: 'Toutes les enceintes Bluetooth' }, 'Chaque enceinte joue dès qu’elle se connecte', has(o => o.kind === 'group' && o.id === 'bluetooth')], ...bt.map(d => it(d, 'Connectée', 'speaker')), ...off.map(d => it(d, 'Déjà jumelée, pas connectée', 'speaker'))], 'Une enceinte jamais utilisée se jumelle d’abord dans les réglages Bluetooth de Windows.'],
    ['Télé et enceintes du réseau', 'net', 1, net.map(d => [d.name, { kind: 'net', id: d.id, name: d.name, url: d.url }, d.model || (d.kind === 'tv' ? 'Télé' : 'Enceinte'), has(o => o.kind === 'net' && o.id === d.id), d.kind === 'tv' ? 'tv' : 'speaker']), notes.length && !net.length ? notes.join('. ') + '.' : round < 1 ? 'Je cherche…' : net.length ? 'Le son arrive avec 1 à 5 secondes de retard : parfait pour la musique, pas pour un jeu ou une vidéo.' : 'Rien trouvé pour l’instant, je continue. Allume l’appareil et mets-le sur le même réseau que ce PC. Tu peux aussi taper son adresse.', null, ['Adresse de la télé ou de l’enceinte', '192.168.1.30', v => { send({ c: 'probe', host: v }); toast('Je cherche à cette adresse…'); }, 'Chercher'], ['Un autre PC (VBAN)', '192.168.1.20', v => [{ kind: 'vban', id: v, name: 'VBAN vers ' + v, stream: 'SamMix' }, 'Autre PC']]],
    ['Discord et logiciels', 'cable', 7, outs.filter(isCable).map(d => it(d, /cable input/i.test(d.name) ? 'À choisir comme micro dans Discord : ' + d.name.replace(/input/i, 'Output') : 'Câble virtuel', 'cable')), outs.some(isCable) ? '' : 'Installe un câble virtuel (VB-Cable) pour envoyer ton micro sur Discord.'],
    used && ['Nœud', 'node', 6, [['Nouveau nœud', { kind: 'node', name: 'Nœud' }, 'Rassemble plusieurs sorties derrière un seul bouton']]],
  ].filter(Boolean);
}

/** `sides` : 'in', 'out' ou les deux. `done(réglage, nom)` reçoit le choix. `stay` : la fenêtre reste ouverte. */
function open(sides, title, done, stay, used) {
  let d, box, timer = 0, sig = '';
  const choose = (side, v, name) => { done(side, v, name); if (stay) toast(`${name} ajouté`); else d.close(); };
  const typed = (side, [label, ph, make, act = 'Utiliser']) => { const i = h('input', { type: 'text', placeholder: ph, 'aria-label': label, 'data-k': label }), go = () => { const v = i.value.trim(); if (v) { const r = make(v); if (r) { choose(side, r[0], r[1]); i.value = ''; } } }; i.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); go(); } }; return h('div', { className: 'typed' }, h('span', { className: 'grow' }, label), i, h('button', { onclick: go }, act)); };
  const cat = side => ([name, draw, c, list, note, extra, ...texts]) => h('section', { className: 'acat', c }, h('header', {}, h('span', { className: 'agly', html: svg(draw) }), h('h3', { className: 'grow' }, name), extra && h('button', { className: 'bare', onclick: () => { d.close(); extra[1](); } }, extra[0])),
    list.length ? h('div', { className: 'alist' }, list.map(([n, v, sub, here, pic]) => h('button', { className: here ? 'here' : '', title: here ? 'Déjà dans le mixeur' : n, onclick: () => here ? toast(`${n} est déjà dans le mixeur`, 'warn') : choose(side, v, n) }, pic && h('span', { className: 'apic', html: svg(pic) }), h('span', { className: 'nm grow' }, h('b', { className: 'cut' }, n), sub && h('span', { className: 'cut dim' }, sub)), here && h('span', { className: 'tick', html: '<svg viewBox="0 0 14 14" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.500 7.500l3 3 6-7"/></svg>' })))) : null,
    note && h('p', { className: 'dim' + (note === 'Je cherche…' ? ' look1' : '') }, note), texts.filter(Boolean).map(t => typed(side, t)));
  const col = side => h('div', { className: 'acol', 'data-side': side }, sides.length > 1 && h('h2', {}, side === 'in' ? 'Entrées' : 'Sorties', h('small', { className: 'dim' }, side === 'in' ? 'Ce qui rentre' : 'Là où ça sort')), h('div', { className: 'ascroll' }, (side === 'in' ? inputs : outputs)(used).map(cat(side))));
  const draw = force => {
    // On ne redessine que si la liste a changé : un clic ou un défilement en cours n'est pas perdu.
    const s = JSON.stringify([sides.map(k => (k === 'in' ? inputs : outputs)(used)), paired, notes]); if (s === sig) return; sig = s;
    const at = [...box.querySelectorAll('.ascroll')].map(e => e.scrollTop), f = document.activeElement, k = f?.dataset?.k, val = f?.value; box.replaceChildren(...sides.map(col)); box.querySelectorAll('.ascroll').forEach((e, i) => e.scrollTop = at[i] || 0);
    if (k && box.contains(f) === false) { const i = box.querySelector(`[data-k="${CSS.escape(k)}"]`); if (i) { i.value = val; i.focus(); } }
  };
  box = h('div', { className: 'addp' + (sides.length > 1 ? ' both' : '') }); draw();
  d = dialog(title, box, c => h('button', { className: stay ? 'main' : '', onclick: c }, stay ? 'Terminé' : 'Annuler')); d.classList.add('large', 'adder'); if (sides.length < 2) d.classList.add('narrow');
  if (sides.includes('out')) { round = 0; notes = []; let turn = 0; const scan = () => { if (!document.hidden) send({ c: 'scan', deep: turn++ % 4 === 0 }); }; scan(); timer = setInterval(scan, 5000); }
  live = draw; d.addEventListener('close', () => { clearInterval(timer); if (live === draw) live = null; });
  d.querySelector('.foot button').focus({ preventScroll: true });
}
const addTo = pos => (side, v, name) => side === 'in' ? send({ c: 'addStrip', pos, source: v, name: v.kind === 'file' ? 'Musique' : v.kind === 'device' || v.kind === 'loopback' ? short(name) : name }) : send({ c: 'addBus', pos, output: v, name: v.kind === 'node' ? 'Réseau' : v.kind === 'group' ? 'Bluetooth' : short(name) });
hooks.add = () => open(['in', 'out'], 'Ajouter', addTo(), true, true);
hooks.addSource = pos => open(['in'], 'Ajouter une entrée', addTo(pos), !pos, true);
hooks.addOutput = pos => open(['out'], 'Ajouter une sortie', addTo(pos), !pos, true);
export const pickSource = done => open(['in'], 'Changer la source', (_, v, n) => done(v, n));
export const pickOutput = done => open(['out'], 'Changer la sortie', (_, v, n) => done(v, n));
hooks.pickFor = id => strip(id) ? pickSource(v => send({ c: 'set', p: ['strips', id, 'source'], v })) : pickOutput(v => send({ c: 'set', p: ['buses', id, 'output'], v }));
