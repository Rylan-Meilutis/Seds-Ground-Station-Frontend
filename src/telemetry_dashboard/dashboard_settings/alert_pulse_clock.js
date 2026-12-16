// CSS supplies the shape, duration and reduced-motion treatment. A shared
// start time keeps independently mounted alert overlays on the same curve.
let networkOffset = 0;
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');

function align(animations) {
    const now = document.timeline.currentTime;
    if (now === null) return;
    for (const animation of animations) {
        if (animation.animationName !== 'gs26-alert-glow' || animation.playState !== 'running') continue;
        const period = animation.effect.getTiming().duration;
        const elapsed = now + networkOffset;
        const phase = ((elapsed % period) + period) % period;
        // A complete cycle back also works when the next frame is right on a boundary.
        animation.startTime = now - phase - period;
    }
}

function alignVisible() {
    if (!document.hidden && !reducedMotion.matches) align(document.getAnimations());
}

function onStart(event) {
    if (event.animationName === 'gs26-alert-glow' && !document.hidden && !reducedMotion.matches) {
        align(event.target.getAnimations({subtree:true}));
    }
}

document.addEventListener('animationstart', onStart);
document.addEventListener('visibilitychange', alignVisible);
try {
    while (true) {
        const networkNow = await dioxus.recv();
        if (networkNow === 'stop') break;
        // Both browser clocks use the document's monotonic time origin. Without
        // a station sample, use that document origin for all its alert overlays.
        networkOffset = networkNow === null ? 0 : networkNow - performance.now();
        alignVisible();
    }
} finally {
    document.removeEventListener('animationstart', onStart);
    document.removeEventListener('visibilitychange', alignVisible);
}
