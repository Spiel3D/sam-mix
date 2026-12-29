// Tailles au choix : chaque bloc s'élargit à la souris ou se réduit en une barre fine.
import { S, h, set, dragging, clamp, hooks } from './core.js';

const LOOK = k => ['settings', 'look', k];
export const sizeOf = k => S.cfg.settings.look.sizes[k];
/** Garde une ou plusieurs tailles. `null` : taille d'origine. */
export function keepSize(o) { const m = { ...S.cfg.settings.look.sizes }; for (const [k, v] of Object.entries(o)) if (v) m[k] = v.map(x => Math.round(x)); else delete m[k]; set(LOOK('sizes'), m); }
export const folded = k => S.cfg.settings.look.folded.includes(k);
let opened = ['', 0];
/** Un double-clic qui agrandit ne doit pas réduire aussitôt après. */
export const justOpened = () => performance.now() - opened[1] < 600;
export function shrink(k) { if (folded(k) || opened[0] === k && justOpened()) return; getSelection()?.removeAllRanges(); fold(k, true); }
export function fold(k, on = !folded(k)) { if (!on) opened = [k, performance.now()]; const l = S.cfg.settings.look.folded.filter(x => x !== k); set(LOOK('folded'), on ? [...l, k] : l); hooks.render(); }

/** Bord à tirer. `start` renvoie ce qu'il faut retenir, `move` reçoit le déplacement, `end` enregistre. */
export function edge(props, start, move, end, reset) {
  const e = h('div', { role: 'separator', tabIndex: 0, ...props, className: 'edge ' + (props.className || '') });
  e.addEventListener('pointerdown', p => {
    if (p.button) return; p.preventDefault(); p.stopPropagation(); e.setPointerCapture(p.pointerId); dragging(true); e.classList.add('hot');
    const k = document.body.style.zoom || 1, mem = start(p); let on = false;
    const mv = m => { on = true; move((m.clientX - p.clientX) / k, (m.clientY - p.clientY) / k, mem, m); };
    const up = () => { e.removeEventListener('pointermove', mv); e.removeEventListener('pointerup', up); e.removeEventListener('pointercancel', up); e.classList.remove('hot'); if (on) end(mem); dragging(false); };
    e.addEventListener('pointermove', mv); e.addEventListener('pointerup', up); e.addEventListener('pointercancel', up);
  });
  if (reset) e.addEventListener('dblclick', x => { x.stopPropagation(); reset(); });
  e.addEventListener('keydown', x => { const d = { ArrowLeft: [-12, 0], ArrowRight: [12, 0], ArrowUp: [0, -12], ArrowDown: [0, 12] }[x.key]; if (!d) return; x.preventDefault(); x.stopPropagation(); const mem = start(x); move(d[0], d[1], mem, x); end(mem); });
  return e;
}

/** Rangée de cartes : on tire entre deux cartes pour partager la place, chacune se réduit en barre verticale.
 *  items : { key, name, w, on, el } */
export function cards(items, min = 150) {
  const row = h('div', { className: 'cards' }), wide = [];
  const paint = () => wide.forEach(i => i.el.style.flex = `${i.w} 1 0px`);
  const parts = items.map(i => {
    if (folded(i.key)) return h('button', { className: 'thin card' + (i.on ? ' on' : ''), title: 'Agrandir ' + i.name, 'data-fx': i.id, onclick: () => fold(i.key, false) }, i.icon ? h('span', { className: 'gly', html: i.icon }) : h('i', { className: 'led' }), h('b', {}, i.name));
    i.w = sizeOf(i.key)?.[0] || i.w; wide.push(i); i.el.classList.add('card'); return i.el;
  });
  parts.forEach((p, n) => {
    if (n) {
      // Les deux cartes ouvertes de part et d'autre, même si une barre fine les sépare.
      const a = items.slice(0, n).findLast(i => wide.includes(i)), b = items.slice(n).find(i => wide.includes(i));
      row.append(a && b ? edge({ className: 'col', title: 'Tire pour changer la largeur. Double-clic : taille normale.', 'aria-label': `Largeur de ${a.name} et ${b.name}` },
        () => { wide.forEach(i => i.w = i.el.offsetWidth); return [a.w, b.w]; },
        (x, _, m) => { const d = clamp(x, Math.min(0, min - m[0]), Math.max(0, m[1] - min)); a.w = m[0] + d; b.w = m[1] - d; paint(); },
        () => keepSize(Object.fromEntries(wide.map(i => [i.key, [i.w, 0]]))),
        () => { keepSize(Object.fromEntries(wide.map(i => [i.key, null]))); hooks.panel(); }) : h('i', { className: 'nogap' }));
    }
    row.append(p);
  });
  paint(); return row;
}
