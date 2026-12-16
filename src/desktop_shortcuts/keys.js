// Installed only in the desktop app's top-level document. Embedded pages keep their own handlers.
if (window.top === window && !window.gs26DesktopMenu) {
    const editing = node => Boolean(node?.closest?.('input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="textbox"], [role="combobox"], [role="searchbox"]'));
    const busy = () => Boolean(document.querySelector('[aria-modal="true"], dialog[open]'));
    let previousFocus;
    const openHelp = () => {
        if (!document.querySelector('[data-shortcut-help]')) previousFocus = document.activeElement;
        dioxus.send('help');
        return true;
    };
    const visible = item => typeof item.checkVisibility === 'function'
        ? item.checkVisibility() : item.getClientRects().length > 0;
    const search = () => Array.from(document.querySelectorAll('input[type="search"], [role="searchbox"]'))
        .find(field => !field.disabled && visible(field));
    // Help follows the same visible and reordered links as the number keys.
    const sidebarPages = () => document.querySelectorAll('#gs26-sidebar-navigation a[data-desktop-page]');
    window.gs26ReplayShortcut = () => {
        const pages = Array.from(sidebarPages()).slice(0, 9);
        return pages.findIndex(page => page.getAttribute('href') === '/dashboard?tab=replay') + 1;
    };
    const dispatch = action => {
        if (editing(document.activeElement) || busy()) return false;
        if (action === 'help') return openHelp();
        if (action === 'reload' || action === 'fullscreen') {
            dioxus.send(action);
            return true;
        }
        if (action === 'settings') {
            const button = document.querySelector('[data-desktop-settings]');
            if (!button || button.disabled) return false;
            button.click();
            return true;
        }
        if (action === 'find') {
            const field = search();
            if (!field) return false;
            field.focus();
            return true;
        }
        if (/^tab-[1-9]$/.test(action)) {
            const pages = sidebarPages();
            const item = pages[Number(action.slice(4)) - 1];
            if (!item) return false;
            item.click();
            return true;
        }
        return false;
    };
    // Help has no native accelerator. Clicking Help in the menu is explicitly
    // requested even when the insertion point is in a text field.
    window.gs26DesktopMenu = action => {
        if (action === 'help' && !busy()) return openHelp();
        if (action === 'restore-focus') {
            if (previousFocus?.isConnected) previousFocus.focus();
            previousFocus = null;
            return true;
        }
        return dispatch(action);
    };
    document.addEventListener('keydown', event => {
        if (event.defaultPrevented || event.isComposing || event.repeat || editing(event.target) || event.composedPath?.().some(editing) || busy()) return;
        const key = event.key.toLowerCase();
        const command = PLATFORM === 'mac' ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
        let handled = false;
        if (event.altKey) return;
        if (key === 'escape' && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
            if (document.fullscreenElement) {
                document.exitFullscreen();
                handled = true;
            } else if (document.querySelector('[data-shortcut-help]')) {
                dioxus.send('dismiss-help');
                handled = true;
            }
        } else if (key === '?' && !event.ctrlKey && !event.metaKey) {
            handled = dispatch('help');
        } else if ((key === ',' || event.code === 'Comma') && command && ['mac','gnome','kde'].includes(PLATFORM) && Boolean(event.shiftKey) === (PLATFORM === 'kde')) {
            handled = dispatch('settings');
        } else if (command && !event.shiftKey && key === 'f') {
            handled = dispatch('find');
        } else if (command && !event.shiftKey && /^[1-9]$/.test(key)) {
            handled = dispatch('tab-'+key);
        } else if ((command && !event.shiftKey && key === 'r') || (PLATFORM !== 'mac' && key === 'f5' && !event.ctrlKey && !event.metaKey && !event.shiftKey)) {
            handled = dispatch('reload');
        } else if ((PLATFORM !== 'mac' && key === 'f11' && !event.ctrlKey && !event.metaKey && !event.shiftKey) ||
                   (PLATFORM === 'mac' && key === 'f' && event.metaKey && event.ctrlKey && !event.shiftKey)) {
            handled = dispatch('fullscreen');
        }
        if (handled) { event.preventDefault(); event.stopPropagation(); }
    });
}
