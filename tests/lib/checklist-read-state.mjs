// Include disabled and hidden controls in this DOM check. Cached list navigation remains available.
export async function checklistEditControls(main) {
    const controls = main.locator('[role="group"][aria-label="Checklist view"], button, input, textarea, [aria-label="Checklist administration"]');
    return controls.evaluateAll(nodes => nodes.flatMap(node => {
        const text = node.textContent.trim();
        if (node.tagName === 'BUTTON' && !/^(?:Update progress$|Read only$|Manage checklists$|Sign off checklist$|Use version [0-9]+|Save changes$)/i.test(text)) return [];
        return [node.getAttribute('aria-label') || text || node.tagName.toLowerCase()];
    }));
}
