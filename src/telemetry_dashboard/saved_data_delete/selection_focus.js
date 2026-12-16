// The dialog restores focus when a review closes. An ordinary selection
// can disappear on its own when the station withdraws a grant.
(() => {
    const control = document.activeElement;
    const group = control?.closest('[data-delete-kind]');
    const list = group?.closest('.gs26-recording-store,[data-fire-archive],[data-sim-runs]');
    if (!list) return;

    const finish = () => {
        watcher.disconnect();
        control.removeEventListener('blur', finish);
        requestAnimationFrame(() => {
            if (group.isConnected || !list.isConnected || list.querySelector('[data-delete-kind]')) return;
            if (document.activeElement !== document.body || list.closest('[inert]')) return;
            const heading = list.querySelector('h2,h3,h4');
            if (!heading) return;
            if (!heading.hasAttribute('tabindex')) heading.tabIndex = -1;
            heading.focus({preventScroll: true});
            heading.scrollIntoView({block: 'center', inline: 'nearest'});
        });
    };

    // Some webviews omit blur when the focused element is removed.
    const watcher = new MutationObserver(() => {
        if (!control.isConnected) finish();
    });
    control.addEventListener('blur', finish, {once: true});
    watcher.observe(list, {childList: true, subtree: true});
})();
