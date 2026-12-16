// Call on the synthetic 320px admin Checklists page. This probe only reads the DOM.
import assert from 'node:assert/strict';

export async function measureChecklistTitle(page) {
    const shell = page.locator('.gs26-dashboard-shell[data-navigation="sidebar"]').filter({
        has: page.locator('[data-workspace-pane="primary"][data-workspace-tab="checklists"]'),
    });
    const title = shell.locator('.gs26-header-title > .gs26-desktop-tab-title');
    await title.waitFor({state:'attached'});
    return title.evaluate(el => {
        const row = el.closest('.gs26-header-row');
        const rect = e => {
            const {x, y, width, height} = e.getBoundingClientRect();
            return {x, y, width, height};
        };
        const visible = e => e.checkVisibility() && e.getBoundingClientRect().width > 0;
        const control = [...row.querySelectorAll('[data-safety-control]')].filter(visible);
        if (control.length !== 1) throw Error('Expected one visible protected control');
        const buttons = [...row.querySelectorAll('button, summary')].filter(visible);
        const range = document.createRange();
        range.selectNodeContents(el);
        const fragments = [...range.getClientRects()].filter(r => r.width && r.height);
        const collides = (a,b) => a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
        const errors = [];
        if (!visible(el)) errors.push('Title has no visible box');
        if (el.innerText.trim() !== 'Checklists' || fragments.length !== 1) errors.push('Expected the full word on one line');
        const style = getComputedStyle(el);
        const canvas = document.createElement('canvas').getContext('2d');
        canvas.font = [style.fontStyle,style.fontWeight,style.fontSize,style.fontFamily].join(' ');
        if (style.letterSpacing !== 'normal') canvas.letterSpacing = style.letterSpacing;
        const metrics = canvas.measureText('Checklists'), advance = metrics.width;
        const contentWidth = el.getBoundingClientRect().width -
            ['paddingLeft','paddingRight','borderLeftWidth','borderRightWidth'].reduce((sum,k) => sum + parseFloat(style[k]), 0);
        if (advance > contentWidth + 0.25 || el.scrollWidth > el.clientWidth) errors.push('Full title exceeds its box');
        const glyphs = fragments.map(r => {
            const fontHeight = metrics.fontBoundingBoxAscent + metrics.fontBoundingBoxDescent;
            const baseline = r.top + (r.height - fontHeight)/2 + metrics.fontBoundingBoxAscent;
            return {
                left:r.left, right:r.right,
                top:baseline - metrics.actualBoundingBoxAscent,
                bottom:baseline + metrics.actualBoundingBoxDescent,
            };
        });
        for (const r of glyphs) {
            let paint = {...r};
            for (let p = el; p; p = p.parentElement) {
                const style = getComputedStyle(p), box = p.getBoundingClientRect();
                if ((style.overflowX !== 'visible' && (r.left < box.left - 0.5 || r.right > box.right + 0.5)) ||
                    (style.overflowY !== 'visible' && (r.top < box.top - 0.5 || r.bottom > box.bottom + 0.5))) {
                    errors.push('Title clipped by ' + (p.className || p.localName));
                }
                if (style.overflowX !== 'visible') {
                    paint.left=Math.max(paint.left,box.left); paint.right=Math.min(paint.right,box.right);
                }
                if (style.overflowY !== 'visible') {
                    paint.top=Math.max(paint.top,box.top); paint.bottom=Math.min(paint.bottom,box.bottom);
                }
            }
            if (paint.right>paint.left && paint.bottom>paint.top && buttons.some(button => collides(paint, button.getBoundingClientRect())))
                errors.push('Title overlaps a toolbar control');
        }
        const protectedRect = rect(control[0]);
        const controlHit = document.elementFromPoint(protectedRect.x + protectedRect.width/2, protectedRect.y + protectedRect.height/2);
        const controlOnscreen = protectedRect.x >= 0 && protectedRect.x + protectedRect.width <= innerWidth &&
            protectedRect.y >= 0 && protectedRect.y + protectedRect.height <= innerHeight;
        const neighbors = {};
        for (const [key,selector] of Object.entries({navigation:'.gs26-mobile-sidebar-toggle',tools:'.gs26-header-menu-toggle'})) {
            const button = row.querySelector(selector);
            if (!button || !visible(button)) throw Error('Missing toolbar geometry for '+key);
            neighbors[key]=rect(button);
        }
        const status = row.closest('.gs26-dashboard-shell').querySelector('.gs26-header-secondary');
        const statusTop = status?.getBoundingClientRect().top;
        if (status && glyphs.some(r => r.bottom > statusTop + 0.5)) errors.push('Title overlaps the status block');
        return {errors, text:el.textContent, visible:visible(el), title:rect(el), fontPx:parseFloat(style.fontSize), advance,
            contentWidth, protectedControl:protectedRect, protectedOnscreen:controlOnscreen,
            protectedCenterUncovered:control[0].contains(controlHit), neighbors, statusTop};
    });
}

// Compare paired receipts from the same viewport, text scale, font and engine.
export function assertChecklistTitle(before, after) {
    assert.deepEqual(after.errors, [], 'Every glyph must fit and clear the controls');
    assert.deepEqual(after.protectedControl, before.protectedControl, 'Protected control moved or resized');
    assert.deepEqual(after.neighbors, before.neighbors, 'Toolbar buttons moved or resized');
    assert(after.protectedOnscreen && after.protectedCenterUncovered, 'Protected control is obstructed');
    assert.equal(after.fontPx, before.fontPx, 'Title font size changed');
}
