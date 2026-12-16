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
let lastSize = '';
function measure() {
    const unit = size(), width = root.clientWidth / unit;
    const height = Math.max(22, window.innerHeight * 0.58 / unit);
    const narrow = phone.matches || width < 32;
    const signature = [width, height, narrow].join('/');
    if (width > 0 && signature !== lastSize) {
        lastSize = signature;
        send({kind:'Size', width, height, phone:narrow});
    }
}
const observer = new ResizeObserver(measure);
observer.observe(root);
observer.observe(root.querySelector('.gs26-replay-layout-tools'));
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
    const target = handle || pager;
    let offset = 0;
    if (handle) {
        const bounds = handle.getBoundingClientRect();
        offset = (handle.getAttribute('aria-orientation') === 'vertical' ? event.clientX - bounds.left : event.clientY - bounds.top) / size();
        handle.focus();
        event.preventDefault();
    }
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
observers.set(root.id, () => {
    cancelAnimationFrame(frame);
    observer.disconnect();
    controller.abort();
    observers.delete(root.id);
});
measure();
