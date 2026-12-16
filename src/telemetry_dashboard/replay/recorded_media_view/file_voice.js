// One decoder per included, currently covering voice burst. The workspace
// updates the data attributes on seeks and clock ticks, including while paused.
const audio = document.getElementById(id);
if (!audio?.isConnected) return false;
const voices = window.__gsRecordedVoices ??= new Map();
let pieces = [];
audio.setAttribute('data-voice-bound', '');
function sync() {
    const rate = Number(audio.dataset.rate);
    const offset = Number(audio.dataset.offset);
    const play = audio.dataset.play === 'true' && !document.hidden && audio.isConnected &&
        rate > 0 && rate <= 16 && Number.isFinite(audio.duration) && offset < audio.duration;
    audio.muted = !play || rate > 4;
    if (!play && !audio.paused) audio.pause();
    if (audio.readyState < 1) return;
    if (Number.isFinite(rate) && rate > 0 && rate <= 16 && audio.playbackRate !== rate)
        audio.playbackRate = rate;
    const at = Math.min(offset, audio.duration);
    if (Number.isFinite(at) && Math.abs(audio.currentTime - at) > (play ? Math.max(.1, .1 * rate) : .01))
        audio.currentTime = at;
    if (play && audio.paused) audio.play().catch(() => {});
}
const updates = new MutationObserver(sync);
updates.observe(audio, {attributes: true, attributeFilter: ['data-offset', 'data-rate', 'data-play']});
audio.addEventListener('loadedmetadata', sync);
document.addEventListener('visibilitychange', sync);
function release() {
    voices.delete(id);
    updates.disconnect();
    document.removeEventListener('visibilitychange', sync);
    window.removeEventListener('pagehide', release);
    audio.removeEventListener('loadedmetadata', sync);
    audio.muted = true;
    audio.pause();
    audio.removeAttribute('data-voice-bound');
    const url = audio.getAttribute('src');
    audio.removeAttribute('src');
    audio.load();
    if (url) URL.revokeObjectURL(url);
    pieces = [];
}
window.addEventListener('pagehide', release);
voices.set(id, {
    release,
    append(base64) {
        if (!audio.isConnected) { release(); return false; }
        const raw = atob(base64);
        const bytes = new Uint8Array(raw.length);
        for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
        pieces.push(bytes);
        return true;
    },
    finish() {
        if (!audio.isConnected) { release(); return false; }
        audio.src = URL.createObjectURL(new Blob(pieces, {type: 'audio/wav'}));
        pieces = [];
        return true;
    }
});
return true;
