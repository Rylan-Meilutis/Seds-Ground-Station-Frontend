// Synthetic media routes for the shared, closed replay-workspace peer.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {first} from '../replay-workspace/archive.mjs';

const origin = 'http://127.0.0.1:43219';
export const indexPath = '/api/recordings/' + encodeURIComponent(first.id) + '/replay/video';
export const mediaPath = '/api/media-assets/recordings/';
export const clip = execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'color=c=blue:s=64x48:r=10:d=12',
    '-vf', "drawbox=c=red:t=fill:enable='between(t,2,5)'", '-an', '-c:v', 'libx264', '-threads', '1',
    '-pix_fmt', 'yuv420p', '-movflags', 'frag_keyframe+empty_moov+default_base_moof', '-f', 'mp4', 'pipe:1']);

export function segment(stream, number, start, end, role = 'camera') {
    return {stream, file: String(number) + '.mp4', role, start_ms: first.start_ms + start,
        end_ms: first.start_ms + end, bytes: clip.length, timing: 'name_local_time_and_last_write'};
}
const clips = [segment('Desk', 1, -1000, 5000), segment('Desk', 2, 4000, 7000),
    segment('Desk', 3, 9000, 11000), segment('Mix', 4, 300, 11000, 'program'),
    {...segment('Estimated', 5, 100, 11000), timing: 'name_as_utc'}];

export async function cameraReads(page, mode = 'allowed') {
    const pending = new Map();
    const reads = {
        indices: 0, assets: [], deny: null, truncated: null,
        hold(pathname) {
            assert.ok(!pending.has(pathname));
            let resume;
            pending.set(pathname, new Promise(resolve => { resume = resolve; }));
            return () => { pending.delete(pathname); resume(); };
        },
    };
    const match = (u, name) => u.origin === origin && u.pathname === name;
    function read(route) {
        const request = route.request();
        assert.equal(request.method(), 'GET');
        assert.equal(new URL(request.url()).search, '');
    }
    await page.route(u => match(u, indexPath), async route => {
        read(route);
        reads.indices++;
        await pending.get(indexPath);
        if (mode === 'denied') return route.fulfill({status: 403, json: {reason: 'Saved camera access was refused.'}});
        return route.fulfill({json: {recording: first.id, start_ms: first.start_ms, end_ms: first.end_ms, clips: mode === 'empty' ? [] : clips}});
    });
    await page.route(u => u.origin === origin && u.pathname.startsWith(mediaPath), async route => {
        read(route);
        const asset = new URL(route.request().url()).pathname.slice(mediaPath.length);
        assert.ok(clips.slice(0, 4).some(c => asset === c.stream + '/' + c.file), 'Only indexed, timed clips may be opened');
        reads.assets.push(asset);
        await pending.get(mediaPath + asset);
        if (reads.deny === asset) return route.fulfill({status: 403, json: {reason: 'Archive video permission ended.'}});
        return route.fulfill({contentType: 'video/mp4', body: reads.truncated === asset ? clip.subarray(0, -1) : clip});
    });
    return reads;
}
