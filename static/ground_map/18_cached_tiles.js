// ---- cached tiles for static map pictures (the Simulator's landing-area map)
//
// A few tiles from the app's own tile cache (memory, then the persistent store: 01_tile_cache.js),
// as data URLs, never from the network: a picture drawn from them works offline and costs the
// station nothing. A tile that is not cached comes back null and the caller draws its no-tiles
// base (the themed grid and scale bar of 16_plain_base.js) under the rest.

/** The tile cache's name and URL for z/x/y of the station's imagery, or null without a source. */
function cachedTileTarget(z, x, y, tilesUrl = effectivePrefetchTilesUrl()) {
    if (!tilesUrl) return null;
    const url = resolvePrefetchTileUrl(tilesUrl, z, x, y);
    return url ? {cacheName: tileCacheName(tilesUrl), url} : null;
}

function cachedTileMime(data) {
    const b = new Uint8Array(data, 0, Math.min(4, data.byteLength));
    if (b[0] === 0x89 && b[1] === 0x50) return "image/png";
    if (b[0] === 0x52 && b[1] === 0x49) return "image/webp";
    return "image/jpeg";
}

function cachedTileDataUrl(data) {
    const bytes = new Uint8Array(data);
    let text = "";
    for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return `data:${cachedTileMime(data)};base64,${btoa(text)}`;
}

/**
 * Data URLs (or null each) for `[[z, x, y], ...]` from the cache only, at most 36 tiles. With the
 * tile cache off or unsupported every entry is null. Never fetches.
 */
async function cachedTileDataUrls(tiles, tilesUrl = effectivePrefetchTilesUrl()) {
    const list = Array.isArray(tiles) ? tiles.slice(0, 36) : [];
    const out = [];
    for (const t of list) {
        let result = null;
        try {
            const target = Array.isArray(t) && t.length === 3 ? cachedTileTarget(t[0], t[1], t[2], tilesUrl) : null;
            if (target) {
                const data = await readCachedTileArrayBuffer(target.cacheName, target.url, {allowPersistent: true, timeoutMs: 1500});
                if (data && isRasterTileData(data)) result = cachedTileDataUrl(data);
            }
        } catch (e) {
            result = null;
        }
        out.push(result);
    }
    return out;
}

if (typeof window !== "undefined") {
    const api = (window.GS26 = window.GS26 || {});
    api.cachedTileDataUrls = cachedTileDataUrls;
}
