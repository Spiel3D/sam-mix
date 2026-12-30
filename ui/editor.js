// « Éditer » un son : effets tout prêts, vitesse, hauteur, timbre, écho. L'original n'est jamais modifié.
import { S, h, send, set, get, knob, K, num, choose, dialog, toast, hooks, flush, canvas, color, clamp } from './core.js';
import { icon } from './panels.js';

const V = { id: '', name: 'Ma voix', color: 6, semis: 0, formant: 0, mono: 0, double: 0, doubleMix: 0, vibRate: 5, vib: 0, ring: 60, ringMix: 0, crush: 0, chorus: 0, low: 20, high: 20000, presence: 0, drive: 0, echoTime: 250, echoBack: 30, echoMix: 0, verbSize: 50, verbMix: 0, gain: 0 };
const NEW = () => ({ on: true, name: '', speed: 1, tape: false, semis: 0, reverse: false, bass: 0, treble: 0, voice: '', v: { ...V } });
/** Tout prêts : [nom, réglages, réglages de `v`]. */
const READY = [
  ['Téléphone', {}, { low: 420, high: 3300, presence: 5, drive: 25, gain: 4 }], ['Vieille radio', {}, { low: 280, high: 4200, presence: 3, drive: 40, crush: 10, gain: 3 }], ['Talkie-walkie', {}, { low: 550, high: 2900, presence: 7, drive: 80, crush: 22, gain: 3 }], ['Mégaphone', {}, { low: 380, high: 4800, presence: 8, drive: 85, echoTime: 85, echoMix: 14, echoBack: 10 }],
  ['Cathédrale', {}, { verbSize: 97, verbMix: 45, low: 60 }], ['Grotte', {}, { echoTime: 260, echoBack: 48, echoMix: 34, verbSize: 90, verbMix: 35 }], ['Stade', {}, { low: 160, high: 7500, presence: 3, echoTime: 420, echoBack: 35, echoMix: 38, verbSize: 85, verbMix: 22 }], ['Derrière un mur', { bass: 3 }, { high: 520, verbSize: 30, verbMix: 10 }], ['Sous l’eau', {}, { high: 650, chorus: 90, vib: .3, vibRate: 2.4 }],
  ['Démon', { semis: -7 }, { double: 0, chorus: 35, drive: 35, verbSize: 70, verbMix: 20 }], ['Géant', { semis: -5, speed: .85, bass: 5 }, { verbSize: 45, verbMix: 12 }], ['Écureuil', { semis: 10, speed: 1.15 }, {}], ['Robot', {}, { ring: 75, ringMix: 65, crush: 12, chorus: 20 }], ['8 bits', {}, { crush: 72 }],
  ['Basses à fond', { bass: 12 }, { drive: 30 }], ['Au ralenti', { speed: .6, tape: true }, { verbSize: 60, verbMix: 12 }], ['Accéléré', { speed: 1.35, tape: true }, {}], ['À l’envers', { reverse: true }, {}],
];
const same = (a, b) => JSON.stringify({ ...a, name: 0, v: { ...a.v, id: 0, name: 0, color: 0 } }) === JSON.stringify({ ...b, name: 0, v: { ...b.v, id: 0, name: 0, color: 0 } });
/** Vrai si ce son est modifié. */
export const edited = s => !!s.fx && s.fx.on && !same(s.fx, NEW());
const pct = def => ({ ...K.pct(def), small: true }), db = (a, b) => ({ ...K.db(a, b), small: true });

export function editSound(id) {
  const s = () => S.cfg.sounds.find(x => x.id === id), p = (...k) => ['sounds', id, 'fx', ...k], fx = () => s().fx, first = s(); if (!first) return;
  const before = structuredClone(first.fx ?? null), can = S.cfg.settings.listen.on; if (!first.fx) { set(['sounds', id, 'fx'], NEW()); flush(); } else if (!fx().on) { set(p('on'), true); flush(); }
  let timer = 0, playing = false, auto = true, w; const wave = h('canvas', { className: 'edw' });
  const hear = () => { flush(); send({ c: 'listenStop' }); send({ c: 'listen', id }); };
  /** Après un changement : le son est rejoué une fois que la main s'arrête. */
  const moved = () => { clearTimeout(timer); mark(); if (can && auto) timer = setTimeout(hear, 380); };
  const tiles = h('div', { className: 'edt' }), body = h('div', { className: 'edk' });
  const mark = () => { const f = fx(), n = NEW(); tiles.replaceChildren(h('button', { 'aria-pressed': String(same(f, n)), onclick: () => put(n) }, 'Original'), ...READY.map(([name, a, v]) => { const r = { ...n, ...a, name, v: { ...V, ...v } }; return h('button', { 'aria-pressed': String(same(f, r)), onclick: () => put(r) }, name); })); };
  const put = v => { set(['sounds', id, 'fx'], structuredClone(v)); flush(); draw(); moved(); };
  const kn = (label, path, o) => knob(label, p(...path), o, moved), tog = (label, path) => { const b = h('button', { className: 'tg', role: 'switch', 'aria-checked': String(!!get(p(...path))), 'aria-label': label, onclick: () => { const v = !get(p(...path)); set(p(...path), v); flush(); b.setAttribute('aria-checked', String(v)); moved(); } }); return h('label', { className: 'edg' }, b, label); };
  const part = (name, pic, ...k) => h('section', {}, h('h3', {}, h('span', { className: 'gly', html: icon(pic) }), name), h('div', { className: 'knobs' }, k));
  const draw = () => { mark(); body.replaceChildren(
    part('Vitesse et hauteur', 'pitch', kn('Vitesse', ['speed'], { min: .25, max: 4, def: 1, log: true, small: true, fmt: v => `× ${num(v, 2)}` }), kn('Hauteur', ['semis'], { min: -24, max: 24, def: 0, step: .5, small: true, fmt: v => (v > 0 ? '+' : '') + num(v) }), h('div', { className: 'edgs' }, tog('La hauteur suit la vitesse', ['tape']), tog('À l’envers', ['reverse']))),
    part('Timbre', 'eq', kn('Graves', ['bass'], db(-18, 18)), kn('Aigus', ['treble'], db(-18, 18)), kn('Coupe-bas', ['v', 'low'], { ...K.hz(20, 2000, 20), small: true }), kn('Coupe-haut', ['v', 'high'], { ...K.hz(200, 20000, 20000), small: true })),
    part('Couleur', 'sat', kn('Saturation', ['v', 'drive'], pct(0)), kn('8 bits', ['v', 'crush'], pct(0)), kn('Chœur', ['v', 'chorus'], pct(0)), h('label', { className: 'field' }, h('span', {}, 'Voix'), choose([['', 'Aucune'], ...S.cfg.voices.length ? [{ label: 'Les miennes', items: S.cfg.voices.map(v => [v.id, v.name]) }] : [], { label: 'Toutes prêtes', items: S.voices.map(v => [v.id, v.name]) }], fx().voice, v => { set(p('voice'), v); flush(); moved(); }))),
    part('Espace', 'reverb', kn('Écho', ['v', 'echoMix'], pct(0)), kn('Temps', ['v', 'echoTime'], { ...K.ms(1, 1900, 250), small: true }), kn('Répétitions', ['v', 'echoBack'], { ...K.pct(30, 95), small: true }), kn('Réverb', ['v', 'verbMix'], pct(0)), kn('Taille', ['v', 'verbSize'], pct(50)))); };
  const play = h('button', { className: 'main', disabled: !can, title: can ? 'Toi seulement' : 'La pré-écoute est éteinte, en haut de la page Sons', onclick: () => { clearTimeout(timer); playing ? send({ c: 'listenStop' }) : hear(); } }, 'Écouter');
  const tick = setInterval(() => {
    const at = S.m.pp.find(x => x[0] === id)?.[1], on = at != null; if (on !== playing) { playing = on; play.textContent = on ? 'Arrêter' : 'Écouter'; }
    const v = w || (w = hooks.shape(id)), [x, W, H] = canvas(wave); if (!W) return; x.clearRect(0, 0, W, H); if (!v?.ms) return; const c = s(); if (!c) return d.close(); const A = c.start / v.ms, E = (c.end || v.ms) / v.ms, n = Math.floor(W / 4), col = color(c.color), top = Math.max(20, ...v.w);
    for (let i = 0; i < n; i++) { const f = i / n; let m = 0; for (let k = Math.floor(f * v.w.length); k < (i + 1) / n * v.w.length; k++) m = Math.max(m, v.w[k] || 0); const t = Math.max(2, m / top * (H - 4)); x.globalAlpha = f < A || f > E ? .15 : on && (fx()?.reverse ? f > at / v.ms : f < at / v.ms) ? 1 : .55; x.fillStyle = col; x.fillRect(i * 4, (H - t) / 2, 2.5, t); }
    x.globalAlpha = 1; if (on) { x.fillStyle = '#f3efe4'; x.fillRect(clamp(at / v.ms, 0, 1) * W - 1, 0, 2, H); }
  }, 50);
  const d = dialog(`Éditer « ${first.name} »`, h('div', { className: 'edit2', c: first.color }, wave, h('div', { className: 'edm' }, h('div', { className: 'edl' }, h('h3', {}, 'Tout prêts'), tiles), body)), c => [play, h('label', { className: 'check' }, h('input', { type: 'checkbox', checked: auto, disabled: !can, onchange: e => auto = e.target.checked }), 'Écouter à chaque changement'), h('span', { className: 'grow' }),
    h('button', { onclick: () => { put(before ?? NEW()); } }, 'Annuler les changements'), h('button', { title: 'Garde le son d’origine à côté de cette version', onclick: () => { flush(); send({ c: 'dupSound', id, plain: true, name: fx().name }); toast('Tu as maintenant les deux : l’original et cette version'); c(); } }, 'Garder les deux'), h('button', { className: 'main', onclick: c }, 'Terminé')]);
  d.classList.add('large', 'editor2'); draw(); play.focus({ preventScroll: true });
  d.addEventListener('close', () => { clearTimeout(timer); clearInterval(tick); send({ c: 'listenStop' }); if (s()?.fx && same(fx(), NEW())) set(['sounds', id, 'fx'], null); flush(); hooks.render(); });
}
