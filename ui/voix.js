// Boucle d'essai de la voix et réglage automatique du micro.
import { S, h, send, chan, dialog, hooks, clamp, num, toast, press, canvas, color, WELL } from './core.js';
import { icon } from './panels.js';
import { OFF } from './presets.js';
import { makeBands } from './eq.js';

const REC = 1, PLAY = 2, READY = 3;
const heard = () => S.cfg.buses.some(b => b.listen && !b.mute);
let bar = null, sig = '', asked = 0, wizard = null, collect = null;

/** Enregistre la voix, puis la rejoue en boucle : un bandeau reste affiché tant que le micro est remplacé. */
export function trial(c) {
  if (!heard()) return toast('Aucune sortie n’est en mode Écoute. Appuie sur « Écoute » sous ton casque.', 'warn');
  send({ c: 'trial', do: 'rec', id: c.id, ms: 5000 });
}
hooks.trial = m => {
  collect?.(m);
  const t = m.tr, c = t && chan(t[1]);
  if (t?.[0] === READY && !wizard && performance.now() - asked > 400) { asked = performance.now(); send({ c: 'trial', do: 'play' }); }
  const show = c && !wizard && t[0] !== READY, k = show ? [t[0], t[1], t[4], c.name].join('|') : '';
  if (k !== sig) {
    sig = k; bar?.remove(); bar = null; document.documentElement.classList.toggle('looping', !!show); if (!show) return;
    const rec = t[0] === REC, dry = on => send({ c: 'trial', do: 'dry', on });
    bar = h('div', { id: 'trial', className: rec ? 'onair' : '', role: 'status' }, h('i', { className: 'gauge2' }), h('b', {}, rec ? 'Parle maintenant' : 'Ta voix tourne en boucle'), h('span', { className: 'dim grow' }, rec ? `${c.name}, dis une phrase normale` : 'Toi seul l’entends : ton micro est coupé pour les autres.'),
      !rec && h('div', { className: 'seg2' }, press('Avec mes effets', !t[4], () => dry(false)), press('Sans effets', t[4], () => dry(true))), !rec && h('button', { onclick: () => trial(c) }, 'Refaire'), h('button', { className: rec ? '' : 'main', onclick: () => send({ c: 'trial', do: 'stop' }) }, rec ? 'Annuler' : 'Arrêter'));
    document.getElementById('view').before(bar);
  }
  if (bar) { bar.firstChild.style.transform = `scaleX(${clamp(t[2] / (t[3] || 1), 0, 1)})`; if (t[0] === REC) bar.children[1].textContent = `Parle maintenant : ${Math.max(1, Math.ceil((t[3] - t[2]) / 1000))}`; }
};

// ---- réglage automatique ----
const at = (l, q) => { const s = [...l].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.floor(q * s.length))] : -100; };
// Spectre moyen d'une voix parlée, en tiers d'octave (Byrne et al., 1994).
const VOICE = [[125, 57.7], [160, 56.8], [200, 60.2], [250, 60.3], [315, 59], [400, 62.1], [500, 62.1], [630, 60.5], [800, 56.8], [1000, 53.7], [1250, 53], [1600, 52], [2000, 48.7], [2500, 48.1], [3150, 46.8], [4000, 45.6], [5000, 44.5], [6300, 44.3], [8000, 43.7], [10000, 43.4], [12500, 41.3]];
const FREQ = i => 20 * 1000 ** (i / 119), power = d => 10 ** (d / 10), db = p => 10 * Math.log10(Math.max(1e-12, p));
/** Niveau d'une bande, comparé à celui d'une voix normale. Au-dessus de 1 kHz un point du spectre résume plusieurs raies : on le compense. */
const band = (avg, lo, hi) => { let p = 0, q = 0; avg.forEach((d, i) => { const f = FREQ(i); if (f >= lo && f <= hi) p += power(d) * Math.max(1, f * .058 / 11.7 / 3); }); for (const [f, d] of VOICE) if (f >= lo && f <= hi) q += power(d); return db(p) - db(q); };
/** Mesures → réglages. Renvoie { bad } si la voix n'a pas été entendue. */
export function solve(quiet, talk, spectra, c) {
  const noise = at(quiet, .9), voiced = talk.filter(v => v > noise + 9 && v > -62), mid = at(voiced, .5), loud = at(voiced, .95);
  if (talk.length < 60 || talk.every(v => v <= -99)) return { bad: 'Aucun son ne vient de ce micro. Vérifie qu’il est branché et pas coupé.' };
  if (voiced.length < 40 || mid - noise < 8) return { bad: noise > -35 ? 'Il y a trop de bruit autour de toi pour entendre ta voix.' : 'Je ne t’ai pas assez entendu. Parle pendant toute la mesure.' };
  const clipped = talk.filter(v => v - c.trim > -.4).length > 3, r5 = v => Math.round(v * 2) / 2;
  const trim = r5(clamp(c.trim - 10 - loud, -24, 24)), up = trim - c.trim, N = noise + up, low = at(voiced, .15) + up, M = mid + up, L = loud + up, out = [], v = { trim };
  out.push(['input', 'Gain', `${trim > 0 ? '+' : ''}${num(trim)} dB`, clipped ? 'Ton micro sature déjà avant Sam Mix : baisse aussi son volume dans Windows.' : up > 1.5 ? 'Ta voix arrivait trop bas.' : up < -1.5 ? 'Ta voix arrivait trop fort.' : 'Ta voix arrivait déjà au bon niveau.', clipped]);
  const den = N < -62 ? 0 : N < -52 ? 60 : N < -44 ? 85 : 100; v.denoise = den ? { on: true, amount: den } : { on: false };
  out.push(['denoise', 'Bruit', den ? `${den} %` : 'Éteint', den ? `Il y a ${N > -44 ? 'beaucoup' : 'un peu'} de bruit derrière toi.` : 'Ta pièce est calme : inutile, et ta voix arrive plus vite.']);
  const thr = r5(clamp(Math.min(N + 5, low - 5), -70, -30)), open = M - N > 14; v.gate = open ? { on: true, threshold: thr, range: -30, attack: 2, hold: 200, release: 200 } : { on: false };
  out.push(['gate', 'Porte', open ? `${num(thr, 0)} dB` : 'Éteinte', open ? 'Le micro se ferme quand tu te tais.' : 'Ta voix et le bruit sont trop proches : elle couperait des mots.']);
  // Timbre : on corrige à moitié ce qui s'écarte d'une voix normale, jamais plus de 4 dB.
  const avg = Array.from({ length: 120 }, (_, i) => db(spectra.reduce((a, s) => a + power(s[i]), 0) / Math.max(1, spectra.length))), ref = band(avg, 480, 2100), fix = (lo, hi, k = 3) => { const d = band(avg, lo, hi) - ref; return Math.abs(d) < k ? 0 : r5(clamp(-d / 2, -4, 4)); };
  let peak = 0; for (let i = 0; i < 60; i++) if (FREQ(i) > 85 && FREQ(i) < 320 && (!peak || avg[i] > avg[peak])) peak = i; let foot = avg.findIndex((d, i) => FREQ(i) >= 70 && d > avg[peak] - 12);
  const cut = Math.round(clamp(FREQ(foot) * .8, 60, 110) / 5) * 5, mud = fix(200, 450), pres = fix(2400, 5200), air = fix(7800, 12800, 5), b = [['lowCut', cut, 0, .707, 24]];
  if (mud) b.push(['bell', 300, mud, .9]); if (pres) b.push(['bell', 3600, pres, .8]); if (air) b.push(['highShelf', 9000, air, .707]);
  v.eq = { on: true, bands: makeBands(b) }; const said = [mud < 0 && 'moins étouffée', mud > 0 && 'plus de corps', pres > 0 && 'plus nette', pres < 0 && 'moins agressive', air > 0 && 'plus claire', air < 0 && 'moins brillante'].filter(Boolean);
  out.push(['eq', 'Égaliseur', said.length ? `${b.length} filtres` : 'Graves coupés', said.length ? `Voix ${said.join(', ')}.` : 'Ton timbre est bon : seuls les bruits de table sont retirés.']);
  // « s » et « ch » : les aigus dépassent-ils le corps de la voix ?
  const hiss = at(spectra.map(s => { let m = -120; for (let i = 97; i < 107; i++) m = Math.max(m, s[i]); return m; }), .95), body = at(spectra.map(s => { let m = -120; for (let i = 55; i < 80; i++) m = Math.max(m, s[i]); return m; }), .5), ess = hiss > body - 8;
  v.deess = ess ? { on: true, threshold: -32, freq: 6000, range: -8 } : { on: false };
  out.push(['deess', 'Dé-esseur', ess ? 'Allumé' : 'Éteint', ess ? 'Tes « s » dépassent du reste.' : 'Tes « s » ne sifflent pas.']);
  const th = r5(clamp(M - 1, -40, -12)), ratio = L - M > 10 ? 4 : 3, mk = r5(clamp(-11 - (th + (L - th) / ratio), 0, 9)); v.comp = { ...OFF.mic.comp, on: true, threshold: th, ratio, attack: 8, release: 140, knee: 6, makeup: mk, mix: 100 };
  out.push(['comp', 'Compresseur', `${ratio}:1, +${num(mk)} dB`, L - M > 10 ? 'Tu passes vite du calme au fort : il égalise.' : 'Garde ta voix à un volume régulier.']);
  return { v, out, noise: N, mid: M, loud: L };
}
export function autoMic(c) {
  if (wizard) return;
  const keys = ['trim', 'denoise', 'gate', 'eq', 'deess', 'comp'], before = structuredClone(Object.fromEntries(keys.map(k => [k, c[k]]))); let kept = false, phase = '', t0 = 0, len = 1, timer = 0, after = null, quiet = [], talk = [], spec = [], looped = false;
  const big = h('b', { className: 'big' }), sub = h('p', { className: 'dim' }), scope = h('canvas', { className: 'scope2' }), fill = h('i'), body = h('div', { className: 'mict wizb' }, big, sub, scope, h('div', { className: 'load' }, fill)), foot = h('div', { className: 'foot2' });
  const merge = v => send({ c: 'merge', id: c.id, v }), step = (p, ms, a, s) => { phase = p; t0 = performance.now(); len = ms; big.dataset.step = p; big.textContent = a; sub.textContent = s; };
  const buttons = (...l) => foot.replaceChildren(...l.filter(Boolean)), close = h('button', { onclick: () => d.close() }, 'Annuler');
  const go = () => { send({ c: 'trial', do: 'stop' }); if (after) merge(before); after = null; quiet = []; talk = []; spec = []; body.replaceChildren(big, sub, scope, fill.parentNode); fill.parentNode.hidden = scope.hidden = false; step('hush', 3000, 'Ne dis rien', 'J’écoute le bruit de ta pièce.'); buttons(close); };
  const fail = why => { send({ c: 'trial', do: 'stop' }); step('oops', 1, 'On recommence ?', why); fill.parentNode.hidden = scope.hidden = true; buttons(close, h('button', { className: 'main', onclick: go }, 'Recommencer')); };
  const done = () => {
    const r = solve(quiet, talk, spec, before); if (r.bad) return fail(r.bad); after = r.v; merge(after); step('fx', 1, 'C’est réglé', '');
    looped = heard(); if (looped) send({ c: 'trial', do: 'play' }); let side = 'after'; const pick = s => { side = s; merge(s === 'after' ? after : before); draw(); }, seg = h('div', { className: 'seg2' }), draw = () => seg.replaceChildren(press('Avant', side === 'before', () => pick('before')), press('Après', side === 'after', () => pick('after'))); draw();
    body.replaceChildren(big, looped ? h('div', { className: 'abx' }, h('span', { className: 'dim' }, 'Ta voix tourne en boucle, compare :'), seg) : h('p', { className: 'dim' }, 'Aucune sortie n’est en mode Écoute : je ne peux pas te faire réécouter.'), h('div', { className: 'found' }, r.out.map(([i, n, v, why, hot]) => h('div', { className: hot ? 'sat2' : '' }, h('span', { className: 'gly', html: icon(i) }), h('b', {}, n), h('span', { className: 'mes' }, v), h('span', { className: 'dim' }, why)))));
    buttons(h('button', { onclick: go }, 'Refaire'), h('span', { className: 'grow' }), h('button', { onclick: () => d.close() }, 'Revenir comme avant'), h('button', { className: 'main', onclick: () => { kept = true; if (side !== 'after') merge(after); d.close(); } }, 'Garder'));
  };
  const d = dialog('Réglage automatique du micro', body, () => foot); wizard = d; d.classList.add('wiz');
  collect = m => { const v = m.s[c.id]; if (!v) return; const l = Math.max(v[0], v[1]), e = performance.now() - t0;
    if (phase === 'hush' && e > 700) quiet.push(l); if (phase === 'rec' && e > 300) { talk.push(l); if (S.fft?.id === c.id && l > at(quiet, .9) + 9) spec.push(S.fft.pre); } };
  timer = setInterval(() => {
    const e = performance.now() - t0; if (phase !== 'hush' && phase !== 'rec') return; fill.style.width = clamp(e / len, 0, 1) * 100 + '%';
    const [x, w, H] = canvas(scope), l = (S.hist[c.id] || []).slice(-110), ink = color(c.color); if (w) { x.fillStyle = WELL.c; x.fillRect(0, 0, w, H); x.fillStyle = ink; l.forEach((q, i) => { const z = clamp((Math.max(q[0], q[1]) + 66) / 66, .02, 1) * (H - 10); x.beginPath(); x.roundRect(w - (l.length - i) * w / 110, (H - z) / 2, w / 110 - 1.5, z, 1.5); x.fill(); }); }
    if (phase === 'rec') big.textContent = `Parle normalement : ${Math.max(1, Math.ceil((len - e) / 1000))}`;
    if (e < len) return;
    if (phase === 'hush') { if (quiet.length < 20) return fail('Sam Mix ne reçoit plus rien de ce micro.'); send({ c: 'trial', do: 'rec', id: c.id, ms: 8000 }); step('rec', 8000, 'Parle normalement', 'Raconte ta journée, comme avec tes amis. Ne t’arrête pas.'); }
    else { phase = 'wait'; big.textContent = 'Je calcule…'; setTimeout(() => { if (wizard === d) done(); }, 250); }
  }, 50);
  d.addEventListener('close', () => { clearInterval(timer); collect = wizard = null; sig = ''; send({ c: 'trial', do: 'stop' }); if (kept) toast('Micro réglé. Ctrl + Z pour revenir en arrière.'); else if (after) merge(before); });
  go();
}
