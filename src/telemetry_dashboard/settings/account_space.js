// A fixed notice takes no space in the document. Reserve its overlap in
// this panel alone so the browser can scroll focused controls into view.
(() => {
    const panel = document.querySelector('.gs26-rail-account');
    const dock = document.querySelector('.gs26-toast-dock');
    if (!panel || !dock || typeof ResizeObserver !== 'function') return;

    const update = () => {
        if (!panel.isConnected) {
            sizes.disconnect();
            placement.disconnect();
            return;
        }
        const card = panel.getBoundingClientRect();
        const notice = dock.getBoundingClientRect();
        const overlap = notice.height > 0 && notice.right > card.left
            && notice.left < card.right && notice.bottom > card.top;
        const room = overlap ? Math.floor(notice.top - card.top) + 'px' : '';
        if (room === panel.style.getPropertyValue('--gs26-account-room')) return;
        panel.style.setProperty('--gs26-account-room', room);

        // A notice may expand after focus has already reached a field.
        // Scroll only the panel, leaving the page behind it in place.
        const focus = document.activeElement;
        if (panel.contains(focus)) {
            const field = focus.getBoundingClientRect();
            const bounds = panel.getBoundingClientRect();
            if (field.bottom > bounds.bottom || field.top < bounds.top) {
                panel.scrollTop += (field.top + field.bottom - bounds.top - bounds.bottom) / 2;
            }
        }
    };

    // Write layout changes after the resize delivery, never in its loop.
    let frame;
    const schedule = () => {
        cancelAnimationFrame(frame);
        frame = requestAnimationFrame(update);
    };
    const sizes = new ResizeObserver(schedule);
    sizes.observe(dock);
    sizes.observe(panel);
    sizes.observe(panel.parentElement);
    // On map and replay pages the dock can move without changing size.
    const placement = new MutationObserver(schedule);
    placement.observe(dock, {attributes: true, attributeFilter: ['data-floating-map', 'data-floating-replay']});
    update();
})();
