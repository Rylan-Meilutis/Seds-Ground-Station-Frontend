// Phone text audit, run in the page (page.evaluate(auditText, {root, ...})).
// Flags, inside `root` and visible on screen:
//   walls     - a block of running text taller than `maxLines` lines
//               (explanations belong behind the heading's (i): InfoHeading /
//               InfoButton, docs/ui-text.md);
//   overlaps  - two text runs whose boxes meet by more than `tolerance` px,
//               or a text run that meets a button, input or select it is not
//               part of.
// Text inside an open dialog, a <pre>/<code>/<textarea>, or an element marked
// data-text-audit="skip" is ignored (logs, code and user-entered text), and so
// is text and a control under an overlay layer (an open navigation drawer, a
// sheet): it is not on screen, so it overlaps nothing.
export function auditText({root = 'body', maxLines = 3, tolerance = 2} = {}) {
  const scope = typeof root === 'string' ? document.querySelector(root) : root;
  if (!scope) return {walls: [], overlaps: [], error: `no ${root}`};
  const skip = (el) => el.closest('pre,code,textarea,[role=dialog],dialog,[data-text-audit=skip],svg,canvas');
  // checkVisibility also hides the body of a closed <details>.
  const shown = (el) => {
    if (el.checkVisibility && !el.checkVisibility({opacityProperty: true, visibilityProperty: true})) return false;
    const r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  };
  // Under an overlay layer (an open navigation drawer, a sheet, its veil): the
  // element at the text's centre belongs to a positioned layer (fixed,
  // absolute or sticky, z-index 100 or more) that does not contain the text.
  // Not on screen, so not audited. A control merely overlapping text is not
  // such a layer and is still reported; a point off the viewport is kept.
  const covered = (el, r) => {
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    if (!hit || hit === el || el.contains(hit) || hit.contains(el)) return false;
    for (let e = hit; e && !e.contains(el); e = e.parentElement) {
      const s = getComputedStyle(e);
      if (/fixed|absolute|sticky/.test(s.position) && Number(s.zIndex) >= 100) return true;
    }
    return false;
  };
  const label = (el) => (el.innerText || el.value || '').replace(/\s+/g, ' ').trim().slice(0, 80);
  // Text runs: each text node's rendered boxes (one per line fragment).
  const runs = [];
  const walker = document.createTreeWalker(scope, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (!node.textContent.trim()) continue;
    const el = node.parentElement;
    if (!el || skip(el) || !shown(el)) continue;
    const range = document.createRange();
    range.selectNodeContents(node);
    for (const r of range.getClientRects()) {
      if (r.width < 1 || r.height < 1) continue;
      // Clipped by an ancestor that scrolls or hides overflow: not on screen.
      let clipped = false;
      for (let e = el; e && e !== scope.parentElement; e = e.parentElement) {
        const s = getComputedStyle(e);
        if (/(auto|scroll|hidden|clip)/.test(s.overflowX + s.overflowY)) {
          const c = e.getBoundingClientRect();
          if (r.right <= c.left + 1 || r.left >= c.right - 1 || r.bottom <= c.top + 1 || r.top >= c.bottom - 1) { clipped = true; break; }
        }
      }
      if (!clipped && covered(el, r)) clipped = true;
      if (!clipped) runs.push({el, node, r});
    }
  }
  // Walls: the nearest block ancestor of running text, measured in lines.
  const walls = [];
  const blocks = new Set();
  for (const {el} of runs) {
    let b = el;
    while (b && b !== scope && getComputedStyle(b).display.startsWith('inline')) b = b.parentElement;
    if (b && shown(b) && !b.closest('button,select,label,summary,li,td,th,a,h1,h2,h3,h4,h5,h6')) blocks.add(b);
  }
  for (const b of blocks) {
    // Only the block's own running text (text and plain inline elements), not
    // the cards, controls or disclosures it contains.
    if (b.tagName === 'DETAILS') continue;
    const own = [...b.childNodes].filter((n) => n.nodeType === 3
      || (n.nodeType === 1 && getComputedStyle(n).display === 'inline' && !n.querySelector('button,input,select,textarea')));
    const text = own.map((n) => n.textContent).join('').replace(/\s+/g, ' ').trim();
    if (text.length < 40) continue;
    const lh = parseFloat(getComputedStyle(b).lineHeight) || parseFloat(getComputedStyle(b).fontSize) * 1.25;
    let top = Infinity, bottom = -Infinity;
    for (const n of own) {
      const range = document.createRange();
      range.selectNodeContents(n);
      for (const r of range.getClientRects()) if (r.width > 1) { top = Math.min(top, r.top); bottom = Math.max(bottom, r.bottom); }
    }
    const count = Math.round((bottom - top) / lh);
    if (count > maxLines) walls.push(`${count} lines: "${text.slice(0, 90)}"`);
  }
  // Overlaps between text runs of different elements, and text over controls.
  const overlaps = [];
  // A glyph box includes the font's ascent and descent, so stacked lines set
  // tight can touch; text only overlaps when the boxes share more than a
  // third of the smaller one's height.
  const meet = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > tolerance
    && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > Math.max(tolerance, Math.min(a.height, b.height) / 3);
  for (let i = 0; i < runs.length; i++) {
    for (let j = i + 1; j < runs.length; j++) {
      const a = runs[i], b = runs[j];
      if (a.node === b.node || a.el.contains(b.el) || b.el.contains(a.el)) continue;
      if (meet(a.r, b.r)) overlaps.push(`"${label(a.el)}" overlaps "${label(b.el)}"`);
    }
  }
  const controls = [...scope.querySelectorAll('button,input:not([type=hidden]),select')].filter((c) => !skip(c) && shown(c) && !covered(c, c.getBoundingClientRect()));
  for (const {el, r} of runs) {
    for (const c of controls) {
      if (c.contains(el) || el.contains(c) || c.closest('label')?.contains(el)) continue;
      if (meet(r, c.getBoundingClientRect())) overlaps.push(`"${label(el)}" overlaps control "${label(c) || c.getAttribute('aria-label') || c.tagName}"`);
    }
  }
  return {walls: [...new Set(walls)], overlaps: [...new Set(overlaps)]};
}
