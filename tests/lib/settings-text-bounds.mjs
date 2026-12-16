// Evaluate inside the browser against visible Settings labels or buttons.
export function settingsTextBounds(elements) {
  const issues = [];
  for (const element of elements) {
    const button = element.closest('button') || element;
    const bounds = button.getBoundingClientRect();
    const lines = [];
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      for (const word of node.textContent.matchAll(/[^\s\p{Dash_Punctuation}]+/gu)) {
        const range = document.createRange();
        range.setStart(node, word.index);
        range.setEnd(node, word.index + word[0].length);
        const fragments = [...range.getClientRects()].filter(rect => rect.width && rect.height);
        if (fragments.length > 1) issues.push('split word ' + word[0]);
        for (const rect of fragments) {
          if (rect.left < bounds.left - 1 || rect.right > bounds.right + 1 ||
              rect.top < bounds.top - 1 || rect.bottom > bounds.bottom + 1) {
            issues.push('outside button: ' + word[0]);
          }
          if (!lines.some(line => Math.abs(line.top - rect.top) < 1)) lines.push(rect);
        }
      }
    }
    lines.sort((a,b) => a.top - b.top);
    if (lines.slice(1).some((line,i) => lines[i].bottom > line.top + 1)) {
      issues.push('overlapping lines: ' + element.textContent.trim());
    }
    if (element.scrollWidth > element.clientWidth + 1 && getComputedStyle(element).overflowX === 'hidden') {
      issues.push('clipped label: ' + element.textContent.trim());
    }
  }
  return [...new Set(issues)];
}
