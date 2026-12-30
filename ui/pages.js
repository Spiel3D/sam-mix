// Pages Raccourcis et Réglages : un menu à gauche, une rubrique à la fois.
import { PALETTE, COLORS, THEMES, applyLook, S, h, send, set, get, chan, num, choose, toast, hooks, refresh, flush } from './core.js';
import { ACT, capture, chans, helpList, guide, savesPage } from './panels.js';

const svg = d => `<svg viewBox="0 0 18 18" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="${d}"/></svg>`;
const DRAW = {
  keys: 'M1.500 4.500h15v9h-15zM4.500 7.500v.1M7.500 7.500v.1M10.500 7.500v.1M13.500 7.500v.1M5.500 10.700h7', deck: 'M2 2h5.500v5.500H2zM10.500 2H16v5.500h-5.500zM2 10.500h5.500V16H2zM10.500 10.500H16V16h-5.500z', help: 'M9 16.500a7.500 7.500 0 1 0 0-15 7.500 7.500 0 0 0 0 15zM6.900 7a2.100 2.100 0 1 1 3.100 1.900c-.7.4-1 .8-1 1.600M9 12.900v.1',
  sound: 'M2 7v4h3l4 3.500v-11L5 7zM12 6.500a3.500 3.500 0 0 1 0 5M14.200 4.300a6.600 6.600 0 0 1 0 9.400', state: 'M1.500 9h3.700L7.400 3l3.200 12 2.200-6h3.700', comfort: 'M3 5h6M13 5h2M3 13h2M9 13h6M11 3v4M7 11v4', look: 'M9 16.500a7.500 7.500 0 1 1 7.500-7.500c0 2.500-2 3-3.500 3h-1.500c-1.500 0-1.700 1.300-1 2.200.6.900.2 2.300-1.500 2.300zM5.500 9v.1M7.500 5.700v.1M11.500 5.900v.1', app: 'M2 3.500h14v11H2zM2 6.800h14M4.300 5.200v.1M6.500 5.200v.1',
  mute: 'M9 2a2.500 2.500 0 0 1 2.500 2.500v4a2.500 2.500 0 0 1-5 0v-4A2.500 2.500 0 0 1 9 2zM4 9a5 5 0 0 0 10 0M9 14v2M2.500 2.500l13 13', play: 'M5 3l10 6-10 6z', stop: 'M4 4h10v10H4z', voice: 'M9 2a2.500 2.500 0 0 1 2.500 2.500v4a2.500 2.500 0 0 1-5 0v-4A2.500 2.500 0 0 1 9 2zM4 9a5 5 0 0 0 10 0M9 14v2', load: 'M3 2.500h9.500l2.500 2.500v10.500H3zM6 2.500v4h5v-4M6 15.500v-5h6v5', rec: 'M9 14.500a5.500 5.500 0 1 0 0-11 5.500 5.500 0 0 0 0 11zM9 9.200v-.4',
};
/** Page à rubriques. `tabs` : clé → [nom, dessin, contenu]. */
const at = { settings: 'saves' };
export const chapter = k => { at.settings = k; };
function split(page, tabs) {
  if (!tabs[at[page]]) at[page] = Object.keys(tabs)[0]; const [name, , make] = tabs[at[page]];
  return h('div', { className: 'book' }, h('nav', { className: 'menuv', 'aria-label': 'Rubriques' }, Object.entries(tabs).map(([k, [n, d]]) => h('button', { 'aria-current': String(k === at[page]), onclick: () => { at[page] = k; hooks.render(); } }, h('span', { className: 'gly', html: svg(DRAW[d]) }), n))),
    h('div', { className: 'pane', id: 'pane-' + at[page], 'data-keep': 1 }, h('div', { className: 'in' }, h('h2', {}, name), make())));
}
/** Une ligne de réglage : titre et explication à gauche, commande à droite. */
const line = (title, text, ...ctl) => h('div', { className: 'line' }, h('div', { className: 'grow' }, h('b', {}, title), text && h('p', { className: 'dim' }, text)), h('div', { className: 'ctl' }, ctl));
const group = (title, ...l) => h('section', { className: 'group' }, title && h('h3', {}, title), h('div', { className: 'lines' }, l));
const tg = (on, name, fn) => { const b = h('button', { className: 'tg', role: 'switch', 'aria-checked': String(!!on), 'aria-label': name, onclick: () => { on = !on; b.setAttribute('aria-checked', String(on)); fn(on); flush(); } }); return b; };
/** Interrupteur relié à un réglage. Toute la ligne se clique. */
const flip = (title, text, path, after) => { const b = tg(get(path), title, v => { set(path, v); after?.(v); }), l = line(title, text, b); l.classList.add('hit'); l.addEventListener('click', e => { if (!b.contains(e.target)) b.click(); }); return l; };
const caps = t => String(t).split(' + ').flatMap((k, i) => [i ? h('i', { className: 'and' }, '+') : null, h('kbd', { className: 'kcap' }, k)]);

// ---- raccourcis ----
const ON = ['mute', 'talk', 'hush', 'solo', 'up', 'down'];
/** Idées en un clic : il ne reste qu'à appuyer sur la touche. */
const IDEAS = [['Couper mon micro', 'mute', 'mic'], ['Appuyer pour parler', 'talk', 'mic'], ['Baisser tout', 'dim'], ['Garder les 30 dernières secondes', 'replay'], ['Arrêter tous les sons', 'soundStop'], ['Afficher Sam Mix', 'show']];
function board() {
  const l = S.cfg.hotkeys, up = v => { set(['hotkeys'], v); flush(); }, mic = S.cfg.strips.find(s => s.source.kind === 'device')?.id || S.cfg.strips[0]?.id || '';
  const edit = (i, o) => up(l.map((x, j) => j === i ? { ...x, ...o } : x)), add = (action, target) => capture((keys, label) => up([...l, { id: '', keys, label, action, target, bus: '', value: 3 }]));
  const target = (k, i) => {
    const pick = (opts, v = k.target, key = 'target') => choose([['', 'Choisir…'], ...opts], v, x => edit(i, { [key]: x }), { 'aria-label': 'Cible', className: v ? '' : 'todo' });
    if (ON.includes(k.action)) return [pick(chans()), ['up', 'down'].includes(k.action) && choose([1, 2, 3, 6].map(v => [v, v + ' dB']), k.value, v => edit(i, { value: +v }), { style: 'flex:none', 'aria-label': 'Cran' })];
    if (k.action === 'send') return [pick([chans()[0]]), pick([chans()[1]], k.bus, 'bus')];
    if (k.action === 'sound') return pick(S.cfg.sounds.map(s => [s.id, s.name]));
    if (k.action.startsWith('voice')) return pick([...S.cfg.voices, ...S.voices].map(v => [v.id, v.name]));
    if (k.action === 'play') return pick(S.cfg.strips.filter(s => s.source.kind === 'file').map(s => [s.id, s.name]));
    if (k.action === 'load') return pick(S.saves.filter(s => !s.auto).map(s => [s.file, s.name]));
    if (k.action === 'record') return pick(S.cfg.buses.map(b => [b.id, b.name]));
    return null;
  };
  const twice = k => l.filter(x => x.keys.join() === k.keys.join()).length > 1, ideas = IDEAS.filter(([, a]) => !l.some(k => k.action === a));
  return [h('p', { className: 'dim lead' }, 'Ils marchent partout, même en jeu, et la touche garde son effet normal.'),
    l.length ? h('div', { className: 'lines keys' }, l.map((k, i) => h('div', { className: 'line' }, h('button', { className: 'combo', title: twice(k) ? 'Cette touche sert deux fois. Clique pour la changer.' : 'Changer la touche', onclick: () => capture((keys, label) => edit(i, { keys, label })) }, caps(k.label || k.keys.join(' + ')), twice(k) && h('span', { className: 'dbl' }, 'en double')),
      h('div', { className: 'does' }, choose(Object.entries(ACT), k.action, v => edit(i, { action: v, target: [...ON, 'send'].includes(v) && chan(k.target) ? k.target : '' }), { 'aria-label': 'Action' }), target(k, i)), h('button', { className: 'bare x', title: 'Enlever ce raccourci', 'aria-label': 'Enlever ' + k.label, onclick: () => up(l.filter((_, j) => j !== i)) }, '✕')))) : null,
    h('div', { className: 'row' }, h('button', { className: 'main', onclick: () => add('mute', mic) }, 'Ajouter un raccourci')),
    ideas.length ? h('section', { className: 'group' }, h('h3', {}, l.length ? 'Idées' : 'Pour commencer'), h('p', { className: 'dim' }, 'Clique, puis appuie sur la touche de ton choix.'), h('div', { className: 'ideas' }, ideas.map(([n, a, t]) => h('button', { onclick: () => add(a, t ? mic : '') }, n)))) : null,
    deck(), h('p', { className: 'dim' }, 'Un jeu lancé en administrateur ? Lance aussi Sam Mix en administrateur, sinon Windows bloque la touche.')];
}
const DECK = [['Jouer un son', 'play', 5], ['Changer de voix', 'voice', 6], ['Arrêter les sons', 'stop', 8], ['Couper, rétablir', 'mute', 0], ['Volume', 'sound', 4], ['Charger une sauvegarde', 'load', 2], ['Enregistrer', 'rec', 8]];
const deck = () => h('section', { className: 'group' }, h('h3', {}, 'Stream Deck'), h('div', { className: 'lines' }, h('div', { className: 'deck' }, DECK.map(([n, d, c]) => h('div', { c }, h('span', { html: svg(DRAW[d]) }), n))),
  line('Le plugin', 'Déjà installé ? Réinstalle-le après chaque mise à jour, puis relance le logiciel Stream Deck. Tes touches restent.', h('button', { onclick: () => send({ c: 'installDeck' }) }, 'Installer'))));

// ---- réglages ----
const LAT = [['low', 'Faible', 'Pour t’entendre en direct. Demande un PC peu chargé.'], ['balanced', 'Équilibrée', 'Le bon choix dans la plupart des cas.'], ['safe', 'Sûre', 'Si tu entends des craquements.']];
const STATE = ['Éteint', 'En marche', 'En attente', 'Débranché', 'Erreur'];
export function settingsPage() {
  const p = k => ['settings', k], look = k => ['settings', 'look', k], s = S.cfg.settings, outs = S.dev.filter(d => d.output);
  let live = null;
  const sound = () => [
    h('section', { className: 'group' }, h('h3', {}, 'Latence'), h('div', { className: 'trio', role: 'radiogroup', 'aria-label': 'Latence' }, LAT.map(([k, n, d]) => h('button', { role: 'radio', 'aria-checked': String(s.latency === k), onclick: () => set(p('latency'), k) }, h('b', {}, n), h('span', { className: 'dim' }, d))))),
    group('Applis', line('Sortie muette', 'Là où part le son direct des applis que tu coupes. Prends une sortie que tu n’écoutes pas, et jamais celle de ton micro virtuel.',
      choose([['', 'Aucune'], ...outs.map(d => [d.id, d.name])], outs.find(d => d.id === s.sink.id || d.name === s.sink.name)?.id || '', id => { const d = outs.find(x => x.id === id); if (d && S.cfg.buses.some(b => b.output.kind === 'device' && (b.output.id === d.id || b.output.name === d.name))) { toast('Cette sortie sert déjà dans le mixeur : tes applis partiraient dedans.', 'warn'); return refresh(); } set(p('sink'), d ? { id: d.id, name: d.name } : { id: '', name: '' }); }, { style: 'width:280px' })), line('Garder la sortie de Windows', 'Quand une enceinte ou une télé de ton mixeur prend la place toute seule, Sam Mix remet celle-ci.', choose([['', 'Ne rien faire'], ...outs.map(d => [d.id, d.name])], outs.find(d => d.id === s.home.id || d.name === s.home.name)?.id || '', id => { const d = outs.find(x => x.id === id); set(p('home'), d ? { id: d.id, name: d.name } : { id: '', name: '' }); }, { style: 'width:280px' }))),
    ...state(),
    group('En cas de souci', line('Relancer le moteur audio', 'Coupe le son une seconde et rebranche tous les périphériques.', h('button', { onclick: () => send({ c: 'restart' }) }, 'Relancer')), line('Son de Windows', 'Le panneau classique, avec toutes tes sorties et entrées.', h('button', { onclick: () => send({ c: 'openUrl', u: 'sound' }) }, 'Ouvrir')))];
  const state = () => {
    const eng = h('div', { className: 'meters' }), list = h('div', { className: 'lines' });
    live = () => {
      const all = [...S.cfg.strips, ...S.cfg.buses], holes = all.reduce((a, c) => a + (S.st.dev[c.id]?.[2] || 0), 0), bad = all.filter(c => S.st.dev[c.id]?.[0] >= 3).length, load = S.st.load ?? 0;
      const box = (v, t, c) => h('div', { style: `--c:var(--${c})` }, h('b', {}, v), h('span', { className: 'dim' }, t));
      eng.replaceChildren(box(num(load, 0) + ' %', 'du temps de calcul utilisé, au pire', load > 70 ? 'red' : load > 40 ? 'sun' : 'ok'), box(String(holes), holes > 1 ? 'petits trous dans le son' : 'petit trou dans le son', holes > 20 ? 'sun' : 'ok'), box(String(bad), bad > 1 ? 'périphériques en panne' : 'périphérique en panne', bad ? 'red' : 'ok'));
      list.replaceChildren(...all.filter(c => c.output?.kind !== 'node').map(c => { const d = S.st.dev[c.id]; return d && h('div', { className: 'line slim', c: c.color }, h('i', { className: `dot s${d[0]}` }), h('b', { className: 'cut nmx' }, c.name), h('span', { className: 'dim grow cut' }, d[1] || STATE[d[0]]), d[2] > 0 && h('span', { style: 'color:var(--sun)' }, `${d[2]} trou${d[2] > 1 ? 's' : ''}`), d[0] === 1 && d[3] > 0 && h('span', { className: 'dim' }, `${num(d[3], 0)} ms`)); }).filter(Boolean));
    };
    live(); return [h('section', { className: 'group' }, h('h3', {}, 'État du moteur'), eng, list, h('p', { className: 'dim' }, 'Les millisecondes sont le retard ajouté par chaque périphérique. Un trou de temps en temps ne s’entend pas.'))];
  };
  const comfort = () => [
    group('Baisser tout', line('De combien', 'Le bouton en haut, la touche D, ou un raccourci qui marche en jeu.', choose([[-10, '−10 dB, un peu'], [-20, '−20 dB, nettement'], [-30, '−30 dB, presque rien'], [-60, 'Silence']], s.dim.amount, v => set(p('dim').concat('amount'), +v))), flip('Baisser aussi pour Discord', 'Sinon, seules tes sorties d’écoute baissent.', p('dim').concat('all'))),
    group('Gestes', line('Changement de sauvegarde', 'Les volumes et les effets glissent vers les nouveaux réglages au lieu de sauter.', choose([[0, 'Immédiat'], [400, 'En 0,4 s'], [800, 'En 0,8 s'], [1500, 'En 1,5 s'], [3000, 'En 3 s']], s.fade, v => set(p('fade'), +v))), line('Cran de la molette et des flèches', 'Avec Maj, le réglage reste toujours fin.', choose([[.1, '0,1 dB'], [.5, '0,5 dB'], [1, '1 dB'], [2, '2 dB'], [3, '3 dB']], s.look.wheel, v => set(look('wheel'), +v))))];
  const looks = () => { const wide = h('span', { className: 'dim', style: 'width:52px;text-align:right' }, s.look.stripWidth + ' px'); return [
    h('section', { className: 'group' }, h('h3', {}, 'Fond'), h('div', { className: 'sw', role: 'radiogroup', 'aria-label': 'Fond' }, Object.entries(THEMES).map(([k, t]) => h('button', { role: 'radio', 'aria-checked': String(s.look.theme === k), onclick: () => { set(look('theme'), k); hooks.render(); } }, h('span', { className: 'bars' }, [5, 1, 2, 3, 4].map(i => h('i', { style: 'background:' + t[i] }))), t[0])))),
    h('section', { className: 'group' }, h('div', { className: 'row' }, h('h3', { className: 'grow' }, 'Mes 12 couleurs'), h('button', { className: 'bare', onclick: () => { set(look('palette'), []); hooks.render(); } }, 'Couleurs d’origine')), h('div', { className: 'paint' }, PALETTE.map(i => h('input', { type: 'color', value: s.look.palette[i] || COLORS[i], 'aria-label': 'Couleur ' + (i + 1), oninput: e => { const l = PALETTE.map(j => s.look.palette[j] || COLORS[j]); l[i] = e.target.value; s.look.palette = l; applyLook(); }, onchange: () => set(look('palette'), s.look.palette) }))), h('p', { className: 'dim' }, 'Clique sur une couleur pour la changer. Elle change partout : tranches, flèches, zones, sons.')),
    group('Taille', line('Affichage', '', choose([80, 90, 100, 110, 125, 140, 160].map(v => [v, v + ' %']), s.scale, v => set(p('scale'), +v))), line('Largeur des tranches', 'Chaque tranche peut aussi se tirer à la souris.', h('input', { type: 'range', min: 88, max: 190, step: 2, value: s.look.stripWidth, 'aria-label': 'Largeur de départ des tranches', style: 'width:200px', oninput: e => { s.look.stripWidth = +e.target.value; applyLook(); wide.textContent = e.target.value + ' px'; }, onchange: e => set(look('stripWidth'), +e.target.value) }), wide)),
    group('Montrer sur les tranches', ...[['src', 'Nom du périphérique'], ['mini', 'Courbe d’égaliseur'], ['sends', 'Boutons de sortie'], ['scale', 'Graduations du volume'], ['val', 'Valeur du volume']].map(([k, n]) => { const b = tg(!s.look.hide.includes(k), n, v => { set(look('hide'), v ? s.look.hide.filter(x => x !== k) : [...s.look.hide, k]); applyLook(); }), l = line(n, '', b); l.classList.add('hit'); l.addEventListener('click', e => { if (!b.contains(e.target)) b.click(); }); return l; }))]; };
  const app = () => [
    group('Démarrage', flip('Lancer Sam Mix avec Windows', '', p('autostart')), flip('Démarrer sans ouvrir la fenêtre', 'Le son marche tout de suite, l’affichage ne prend pas de mémoire.', p('startHidden')), flip('Rester près de l’horloge quand je ferme la fenêtre', 'Le son continue. Quinze secondes après, l’affichage quitte la mémoire.', p('closeToTray'))),
    group('Affichage', flip('Utiliser la carte graphique', 'Soulage le processeur, mais prend plus de mémoire. La fenêtre se recharge aussitôt.', p('gpu'))),
    group('Enregistrements', line('Dossier', S.recFolder, h('button', { onclick: () => send({ c: 'pickRecFolder' }) }, 'Changer'), h('button', { onclick: () => send({ c: 'openRec' }) }, 'Ouvrir'))),
    group('Sam Mix', line('Version ' + S.version, 'Prêt en ' + num((S.boot ?? 0) / 1000, 2) + ' s au dernier démarrage.', h('button', { className: 'danger', onclick: () => send({ c: 'quit' }) }, 'Quitter Sam Mix')))];
  const root = split('settings', { saves: ['Sauvegardes', 'load', savesPage], keys: ['Raccourcis', 'keys', board], sound: ['Son', 'sound', sound], comfort: ['Confort', 'comfort', comfort], look: ['Apparence', 'look', looks], app: ['Appli', 'app', app], help: ['Aide', 'help', () => [h('div', { className: 'lines' }, line('Mise en route', 'Les étapes du début : câble virtuel, Discord.', h('button', { onclick: guide }, 'Revoir'))), helpList()]] });
  root.status = () => live?.();
  return root;
}
