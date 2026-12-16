// Listen on this workspace only. The pane content and shared transport retain
// their own pointer gestures; paging starts on the page counter.
const root = document.getElementById(await dioxus.recv());
if (!root) return;
const observers = window.gs26ReplayLayoutObservers ||= new Map();
observers.get(root.id)?.();
const controller = new AbortController();
const signal = controller.signal;
const send = value => { if (!signal.aborted) dioxus.send(value); };
const size = () => Number.parseFloat(getComputedStyle(root).fontSize) || 16;
const phone = window.matchMedia('(max-width: 700px)');
const parent = root.parentElement;
const tools = root.querySelector('.gs26-replay-layout-tools');
let lastSize = '';
const terrain = watchTerrainLayout(root.querySelector('.gs26-replay-canvas'), measure);
function measure() {
    const unit = size(), width = root.clientWidth / unit;
    const gap = Number.parseFloat(getComputedStyle(root).rowGap) || 0;
    let available = window.innerHeight - Math.max(0, root.getBoundingClientRect().top);
    if (parent.classList.contains('gs26-r1-content')) {
        const style = getComputedStyle(parent);
        available = parent.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
    }
    const height = Math.max(0, available - tools.getBoundingClientRect().height - gap) / unit;
    const narrow = phone.matches || width < 32;
    const terrain_heights = terrain.heights(unit);
    const signature = JSON.stringify([width, height, narrow, terrain_heights]);
    if (width > 0 && signature !== lastSize) {
        lastSize = signature;
        send({kind:'Size', width, height, phone:narrow, terrain_heights});
    }
}
const observer = new ResizeObserver(measure);
observer.observe(root);
observer.observe(tools);
observer.observe(parent);
window.addEventListener('resize', measure, {signal});
phone.addEventListener('change', measure, {signal});
let active = null, frame = 0;
function percent(event, handle) {
    const box = handle.parentElement.getBoundingClientRect();
    const across = handle.ariaOrientation === 'vertical' || handle.getAttribute('aria-orientation') === 'vertical';
    const distance = (across ? event.clientX - box.left : event.clientY - box.top) / size();
    const raw = (distance - active.offset - Number(handle.dataset.start)) * 100 / Number(handle.dataset.span);
    return Math.max(Number(handle.getAttribute('aria-valuemin')), Math.min(Number(handle.getAttribute('aria-valuemax')), Math.round(raw)));
}
root.addEventListener('pointerdown', event => {
    if (!event.isPrimary || event.button !== 0 || active) return;
    const handle = event.target.closest('[data-replay-divider]');
    const pager = event.target.closest('[data-replay-pager]');
    if (!handle && (!pager || event.target.closest('button'))) return;
    const target = handle || event.target;
    let offset = 0;
    if (handle) {
        const bounds = handle.getBoundingClientRect();
        offset = (handle.getAttribute('aria-orientation') === 'vertical' ? event.clientX - bounds.left : event.clientY - bounds.top) / size();
        handle.focus();
    }
    // Do not start native text selection on the counter. Buttons and pane content
    // keep their usual interactions; vertical touch scrolling uses the pager's pan-y.
    event.preventDefault();
    active = {pointer:event.pointerId, target, handle, x:event.clientX, y:event.clientY, offset, moved:false};
    target.setPointerCapture(event.pointerId);
}, {signal});
root.addEventListener('pointermove', event => {
    if (!active || active.pointer !== event.pointerId || !active.handle) return;
    active.moved ||= Math.abs(event.clientX-active.x) + Math.abs(event.clientY-active.y) >= 2;
    if (!active.moved) return;
    const handle = active.handle;
    const value = percent(event, handle);
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => send({kind:'Drag', id:Number(handle.dataset.replayDivider), percent:value}));
}, {signal});
function end(event) {
    if (!active || active.pointer !== event.pointerId) return;
    if (event.type === 'lostpointercapture' && event.target !== active.target) return;
    const {handle, x, y, moved} = active;
    cancelAnimationFrame(frame);
    if (handle) {
        if (event.type === 'pointerup' && moved) {
            send({kind:'Drop', id:Number(handle.dataset.replayDivider), percent:percent(event, handle)});
        } else {
            send({kind:'Cancel'});
        }
    } else if (event.type === 'pointerup') {
        const dx = event.clientX - x, dy = event.clientY - y;
        if (Math.abs(dx) >= 40 && Math.abs(dx) > 1.5 * Math.abs(dy)) send({kind:'Page', step:dx < 0 ? 1 : -1});
    }
    active = null;
}
for (const event of ['pointerup','pointercancel','lostpointercapture']) root.addEventListener(event,end,{signal});
root.addEventListener('keydown', event => {
    const pager = event.target.closest('[data-replay-pager]');
    if (!pager || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const step = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0;
    if (!step) return;
    event.preventDefault();
    event.stopPropagation();
    pager.focus({preventScroll:true});
    send({kind:'Page',step});
}, {signal});
observers.set(root.id, () => {
    cancelAnimationFrame(frame);
    terrain.disconnect();
    observer.disconnect();
    controller.abort();
    observers.delete(root.id);
});
measure();
