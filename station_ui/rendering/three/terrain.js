// Terrain for the 3D map and the 3D replay (flight-predict CONTRACT.md, "Terrain module").
//
// loadTerrain(T, origin, opts) builds the ground around the scene origin (the pad) from the
// station's offline-cached DEM (GET /api/terrain/heightmap, a decoded Terrarium grid) and drapes
// the station's map imagery (GET /tiles/{z}/{x}/{y}.jpg, the map tab's source) over it, finer near
// the pad and coarser outward. Fallbacks, in order: DEM -> flat at pad altitude with imagery ->
// the plain reference ground. It never throws and never blocks: the mesh is returned as soon as
// the heightmap is decoded and imagery is drawn into the texture as tiles arrive.
//
// Past the DEM square the ground runs on to the horizon (FAR_FIELD): two rings following the Earth's
// curvature to 300 km, each with its own coarse imagery. Textures load coarsest first, and each
// starts from what is already drawn (the previous ground's textures, this ground's coarser ones),
// so no part of the ground turns blank while its own tiles load.
//
// Near the centre (the inner quarter, under the camera) a second, finer heightmap of that square
// (bundle.nearHeightmap, the same request with extent/4) replaces the coarse grid when the app has
// one: 23 m samples instead of 94 m, from the station's deepest DEM zoom there. Its edge is
// stitched onto the coarse grid, so the two meet without a crack; without it the coarse grid is
// drawn there as before.
//
// The imagery textures are also offered to the 3D buildings (result.imagery: near, then far, each
// {plan, xf, texture, attached}): xf maps local x/z to the texture's uv, so a roof shows the photo
// of itself. Unpainted texels (no tile there) are half transparent, which tells a roof to use its
// own material; the ground ignores alpha and keeps the same colour.
//
// Local frame: gpsToLocal's (east +X, up +Y, north -Z, metres), which keeps the Earth-curvature
// drop, so far terrain and the far-field ring curve away like the existing reference ground.
// Sources: DEM = AWS Terrain Tiles (Terrarium), imagery = Esri World Imagery; see
// docs/backend-contract.md "Terrain and the 3D map".
import {EARTH_RADIUS_M, gpsToLocal} from './replay-scene.js';

export const TERRAIN_DEFAULTS = Object.freeze({
  extent_m: 12000,      // DEM grid side (the far field continues beyond it)
  gridSize: 129,        // DEM samples per side (128 x 128 cells)
  maxTriangles: 60000,  // DEM grid + far-field ring
  maxTextureSize: 2048, // per imagery texture (two: near and far)
  maxTiles: 36,         // imagery tiles per texture (6 x 6)
  nearMaxTiles: 64,     // the near texture (around the centre, under the camera): 8 x 8, one zoom finer
  maxImageryZoom: 17,
  concurrency: 4,
  probeTimeoutMs: 2500, // no DEM: how long the first imagery tile may take before the flat ground goes up
  imageryFlushMs: 250,  // tiles arriving within this are uploaded to the GPU and drawn together
  tileTimeoutMs: 20000, // a tile that has not arrived by then is given up and asked for again later
  tileRetryMs: 3000,    // the wait before a tile that failed or timed out is asked for again
  tileRetries: 3,       // times a ground texture asks again for one tile
});
/**
 * The ground's light (the 3D map's and the 3D flight replay's scene lights; the buildings are lit
 * by the same): a sky (hemisphere) light and a low sun from the south-west, 35 degrees up. Flat
 * ground gets (sky + sun * sin 35) / pi = 1.06 of its imagery's colour, as it did with the old high
 * sun (2.2 sky, 1.4 sun at 54 degrees); a slope turned 10 degrees towards the sun gets about 13%
 * more and one turned away 13% less, three times the old contrast, so hills read on the map and
 * not only on the horizon. A wall facing the sun gets about 1.1 of its colour, one facing away 0.33.
 */
export const TERRAIN_LIGHT = Object.freeze({sky: 1.61, ground: 0x4b5563, sun: 3.0, direction: Object.freeze([-0.6 * Math.cos(35 * Math.PI / 180), Math.sin(35 * Math.PI / 180), 0.8 * Math.cos(35 * Math.PI / 180)])});
const PROBE_TIMEOUT = Object.freeze({timeout: true});
export const IMAGERY_ATTRIBUTION = 'Imagery: Esri, Maxar, Earthstar Geographics and the GIS User Community';
export const DEM_ATTRIBUTION = 'Terrain: Mapzen/Tilezen Terrain Tiles via AWS Open Data (SRTM, USGS 3DEP, GMTED2010, ETOPO1 and others)';
const GROUND_COLOR = 0x415e55;
// The far field: 24 rings of 96 slices out to 300 km (past the horizon from 7 km up), the inner 10
// from the ground's square to a square four times its side (the middle ring), the rest to 300 km
// (the horizon ring); each ring has its own coarse imagery texture (at most 36 and 16 tiles, 1,024 px).
const FAR_RINGS = 24, FAR_SLICES = 96, FAR_RADIUS_M = 300000, FAR_MID_RINGS = 10, FAR_MID_SCALE = 4, FAR_TILES = Object.freeze([36, 16]), FAR_TEXTURE_PX = 1024, FAR_SKIRT = 0.96;
/** The line-of-sight distance to the horizon from `height` metres up (what the far field must cover). */
export function horizonCoverage(height) {const h = Math.max(0, Number(height) || 0);return Math.sqrt(h * (2 * EARTH_RADIUS_M + h));}
export const FAR_FIELD = Object.freeze({radius_m: FAR_RADIUS_M, midScale: FAR_MID_SCALE, rings: FAR_RINGS, slices: FAR_SLICES, tiles: FAR_TILES, texturePx: FAR_TEXTURE_PX});

// ---------------------------------------------------------------- decoding

/** Terrarium RGB to metres: R*256 + G + B/256 - 32768. */
export function terrariumHeight(r, g, b) {return r * 256 + g + b / 256 - 32768;}

/** Decodes RGBA pixels of a Terrarium tile into metres (row-major, row 0 north). */
export function decodeTerrariumPixels(rgba, width, height) {
  const out = new Float32Array(width * height);
  for (let i = 0; i < out.length; i++) out[i] = terrariumHeight(rgba[i * 4], rgba[i * 4 + 1], rgba[i * 4 + 2]);
  return out;
}

function base64Bytes(text) {
  if (typeof atob === 'function') {const s = atob(text), b = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i); return b;}
  return new Uint8Array(Buffer.from(text, 'base64'));
}

/**
 * Decodes a `gs26.heightmap` document (GET /api/terrain/heightmap or a bundle's
 * terrain/heightmap.json). Returns null when it is unavailable or malformed.
 */
export function decodeHeightmap(doc) {
  try {
    if (typeof doc === 'string') doc = JSON.parse(doc);
    if (!doc || doc.available !== true || doc.format !== 'gs26.heightmap' || doc.version !== 1 || doc.encoding !== 'u16le-base64') return null;
    const size = doc.size, extent = doc.extent_m;
    if (!Number.isInteger(size) || size < 2 || size > 257 || !(extent > 0) || !Number.isFinite(doc.base_m) || !(doc.scale_m > 0)) return null;
    if (!Number.isFinite(doc.lat_deg) || !Number.isFinite(doc.lon_deg)) return null;
    const bytes = base64Bytes(doc.values);
    if (bytes.length !== size * size * 2) return null;
    const heights = new Float32Array(size * size);
    for (let i = 0; i < heights.length; i++) heights[i] = doc.base_m + (bytes[2 * i] | (bytes[2 * i + 1] << 8)) * doc.scale_m;
    return {size, extent_m: extent, lat: doc.lat_deg, lon: doc.lon_deg, heights, min: doc.min_m, max: doc.max_m,
      zoom: doc.zoom, attribution: typeof doc.attribution === 'string' ? doc.attribution : DEM_ATTRIBUTION};
  } catch {return null;}
}

// ---------------------------------------------------------------- geometry helpers

/** The station's grid frame: equirectangular metres east/north of the grid centre. */
export function localToGps(lat0, lon0, east, north) {
  const rad = Math.PI / 180;
  return [lat0 + north / EARTH_RADIUS_M / rad, lon0 + east / (EARTH_RADIUS_M * Math.max(1e-6, Math.cos(lat0 * rad))) / rad];
}

/** Ground drop of the curved Earth at horizontal distance r from the origin. */
export function curvatureDrop(r) {return Math.sqrt(Math.max(0, EARTH_RADIUS_M * EARTH_RADIUS_M - r * r)) - EARTH_RADIUS_M;}

/** World pixel (256 px tiles) of a coordinate at zoom z. */
export function worldPixel(lat, lon, z) {
  const n = 256 * 2 ** z, rad = Math.max(-85.05, Math.min(85.05, lat)) * Math.PI / 180;
  return [(lon + 180) / 360 * n, (1 - Math.log(Math.tan(rad) + 1 / Math.cos(rad)) / Math.PI) / 2 * n];
}

/** The deepest imagery zoom whose tiles over a square of side extent_m stay within maxTiles. */
export function imageryZoom(lat, extent_m, maxTiles, maxZoom) {
  const across = Math.max(1, Math.floor(Math.sqrt(maxTiles)));
  for (let z = Math.min(22, maxZoom); z > 0; z--) {
    const mpp = 2 * Math.PI * EARTH_RADIUS_M * Math.cos(lat * Math.PI / 180) / (256 * 2 ** z);
    if (extent_m / (256 * mpp) + 1 <= across) return z;
  }
  return 0;
}

/** Grid size that fits the triangle budget (a far-field ring included). */
export function gridSizeFor(maxTriangles, wanted = TERRAIN_DEFAULTS.gridSize) {
  const budget = Math.max(2, (maxTriangles || TERRAIN_DEFAULTS.maxTriangles) - FAR_RINGS * FAR_SLICES * 2);
  return Math.max(9, Math.min(wanted, 257, Math.floor(Math.sqrt(budget / 2)) + 1));
}

/**
 * Local positions of the DEM grid and a height sampler. `hm` from decodeHeightmap;
 * returns {positions: Float32Array (x, y, z per sample), gps: [[lat, lon]], heightAt}.
 */
export function terrainGrid(origin, hm) {
  const n = hm.size, E = hm.extent_m, step = E / (n - 1);
  const positions = new Float32Array(n * n * 3), gps = new Array(n * n);
  // Local metres of the grid centre (the station centres on the pad; tolerate a shift).
  for (let row = 0; row < n; row++) for (let col = 0; col < n; col++) {
    const i = row * n + col, [lat, lon] = localToGps(hm.lat, hm.lon, -E / 2 + col * step, E / 2 - row * step);
    const p = gpsToLocal([lat, lon, hm.heights[i]], origin) || [0, 0, 0];
    positions.set(p, i * 3); gps[i] = [lat, lon];
  }
  const centre = gpsToLocal([hm.lat, hm.lon, origin[2]], origin) || [0, 0, 0];
  const edge = [];
  for (let k = 0; k < n; k++) for (const i of [k, (n - 1) * n + k, k * n, k * n + n - 1]) {
    const x = positions[i * 3], z = positions[i * 3 + 2];
    edge.push(positions[i * 3 + 1] - curvatureDrop(Math.hypot(x, z)));
  }
  const farBase = edge.reduce((a, b) => a + b, 0) / edge.length;
  const at = (col, row, k) => positions[(row * n + col) * 3 + k];
  // The cell under (x, z) and the place in it. The vertices are not a regular grid in local metres:
  // they sit where their lat/lon are on the sphere (meridians converge away from the centre row,
  // and a vertex 2 km up is 0.03 % further out), metres off near the square's corners, which on a
  // cliff is metres of height. Two corrections against the cell's own corners find the place in it.
  const cellAt = (fc, fr) => {
    const c0 = Math.max(0, Math.min(n - 2, Math.floor(fc))), r0 = Math.max(0, Math.min(n - 2, Math.floor(fr)));
    const tc = Math.max(0, Math.min(1, fc - c0)), tr = Math.max(0, Math.min(1, fr - r0));
    const lerp = k => (at(c0, r0, k) * (1 - tc) + at(c0 + 1, r0, k) * tc) * (1 - tr) + (at(c0, r0 + 1, k) * (1 - tc) + at(c0 + 1, r0 + 1, k) * tc) * tr;
    return {lerp};
  };
  const sampleGrid = (x, z) => {
    let fc = (x - centre[0] + E / 2) / step, fr = (z - centre[2] + E / 2) / step;
    if (fc > -1 && fc < n && fr > -1 && fr < n) for (let k = 0; k < 2; k++) {
      const {lerp} = cellAt(fc, fr);
      fc += (x - lerp(0)) / step;fr += (z - lerp(2)) / step;
    }
    return {y: cellAt(fc, fr).lerp(1), inside: fc >= 0 && fc <= n - 1 && fr >= 0 && fr <= n - 1};
  };
  const heightAt = (x, z) => {
    if (!Number.isFinite(x) || !Number.isFinite(z)) return 0;
    const s = sampleGrid(x, z);
    return s.inside ? s.y : farBase + curvatureDrop(Math.hypot(x, z));
  };
  return {positions, gps, heightAt, sampleGrid, farBase, centre, step};
}

/** Flat ground at pad altitude (or a given altitude) following the Earth's curvature. */
export function flatHeightAt(origin, altitude_m = origin?.[2] ?? 0) {
  const offset = altitude_m - (origin?.[2] ?? 0);
  return (x, z) => Number.isFinite(x) && Number.isFinite(z) ? offset + curvatureDrop(Math.hypot(x, z)) : offset;
}

/**
 * Vertical shift that puts a track's lowest point on the ground: GPS altitude and the DEM
 * disagree by metres to tens of metres. Bounded (0 beyond maxShift: a mismatch that large
 * is not a datum difference). positions: [[x, y, z]] local metres.
 */
export function groundOffset(positions, heightAt, maxShift = 300) {
  let low = null;
  for (const p of positions || []) if (p && Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2]) && (!low || p[1] < low[1])) low = p;
  if (!low) return 0;
  const d = heightAt(low[0], low[2]) - low[1];
  return Number.isFinite(d) && Math.abs(d) <= maxShift ? d : 0;
}

// ---------------------------------------------------------------- imagery

function makeCanvas(opts, w, h) {
  if (typeof opts.createCanvas === 'function') return opts.createCanvas(w, h);
  if (typeof OffscreenCanvas === 'function') return new OffscreenCanvas(w, h);
  if (typeof document !== 'undefined') {const c = document.createElement('canvas'); c.width = w; c.height = h; return c;}
  return null;
}

async function bundleImage(value) {
  if (!value) return null;
  if (typeof value === 'object' && ('width' in value) && ('height' in value) && !(value instanceof ArrayBuffer) && !ArrayBuffer.isView(value)) return value;
  if (typeof createImageBitmap !== 'function') return null;
  const blob = typeof Blob === 'function' && value instanceof Blob ? value : new Blob([value], {type: 'image/jpeg'});
  return createImageBitmap(blob);
}

// ---------------------------------------------------------------- the tile cache
//
// The 3D ground's imagery tiles, kept in memory as the station sent them (encoded JPEG/PNG bytes,
// tens of KiB each) so a ground rebuilt over an area already seen (panning away and back, the
// view's ground following it) draws from memory and asks the station for nothing. Least recently
// used first out, bounded by bytes (TILE_CACHE_BYTES: 16 MiB on phones, 32 MiB elsewhere, set by
// the view). Keys are the layer, the station's data version (map-3d.js `stationDataVersion`, from
// GET /api/terrain/status: a station that downloads new data gets new keys) and z/x/y. A tile the
// station does not have is remembered too (a few bytes), so it is not asked for again; a request
// that failed is not. One request per key at a time: a second asker waits for the first.
export const TILE_CACHE_BYTES = Object.freeze({lowPower: 16 * 1024 * 1024, full: 32 * 1024 * 1024});
const MISSING_TILE_COST = 64;
export class TileCache {
  constructor(maxBytes = TILE_CACHE_BYTES.full) {this.maxBytes = maxBytes; this.map = new Map(); this.bytes = 0; this.inflight = new Map(); this.hits = 0; this.misses = 0;}
  static key(layer, version, z, x, y) {return `${layer}|${version || ''}|${z}/${x}/${y}`;}
  has(key) {return this.map.has(key);}
  /** The bytes kept for a key (null: the station has none), or undefined when not kept. Marks it used. */
  get(key) {
    if (!this.map.has(key)) return undefined;
    const e = this.map.get(key); this.map.delete(key); this.map.set(key, e);
    return e.data;
  }
  set(key, data) {
    const cost = data ? data.byteLength || data.size || 0 : MISSING_TILE_COST;
    if (cost > this.maxBytes) return;
    if (this.map.has(key)) {this.bytes -= this.map.get(key).cost; this.map.delete(key);}
    this.map.set(key, {data, cost}); this.bytes += cost;
    for (const [k, e] of this.map) {if (this.bytes <= this.maxBytes) break; this.map.delete(k); this.bytes -= e.cost;}
  }
  /** Lowers (or raises) the budget, dropping the least recently used until it fits. */
  resize(maxBytes) {
    if (!(maxBytes > 0)) return;
    this.maxBytes = maxBytes;
    for (const [k, e] of this.map) {if (this.bytes <= this.maxBytes) break; this.map.delete(k); this.bytes -= e.cost;}
  }
  /** The kept bytes, else `fetch()` once (concurrent askers share it); null = the station has none. */
  async load(key, fetch) {
    const kept = this.get(key);
    if (kept !== undefined) {this.hits++; return kept;}
    if (this.inflight.has(key)) return this.inflight.get(key);
    this.misses++;
    const p = (async () => {
      try {const data = await fetch(); this.set(key, data ?? null); return data ?? null;}
      finally {this.inflight.delete(key);}
    })();
    this.inflight.set(key, p);
    return p;
  }
  clear() {this.map.clear(); this.bytes = 0; this.inflight.clear();}
  stats() {return {entries: this.map.size, bytes: this.bytes, maxBytes: this.maxBytes, hits: this.hits, misses: this.misses};}
}
/** The one cache the 3D map and the 3D replay share in a page. */
export const tileCache = new TileCache();

async function decodeTileBytes(bytes) {
  if (!bytes) return null;
  if (typeof createImageBitmap !== 'function') return null;
  return createImageBitmap(bytes instanceof Blob ? bytes : new Blob([bytes]));
}

/**
 * Resolves one imagery tile from the bundle or the station; null when the station has none. With
 * `fetchTileBytes(z, x, y)` (the encoded tile, null when the station has none) tiles go through
 * the tile cache (`opts.tileCache`, default the shared one, keyed with `opts.cacheVersion`).
 * A request that fails or has not answered after `tileTimeoutMs` rejects (TileRetry): it holds no
 * loader, and the caller asks again later. On the iOS simulator a tile request that never
 * answered held every loader, so the camera's levels and the new ground's textures never filled:
 * the nearest ground stayed the blurry far ring and a stale square of coarser imagery showed.
 */
export class TileRetry extends Error {}
function tileLoader(opts) {
  const tiles = opts.bundle?.tiles, cache = opts.tileCache || tileCache;
  const ms = Number.isFinite(opts.tileTimeoutMs) ? opts.tileTimeoutMs : TERRAIN_DEFAULTS.tileTimeoutMs;
  const fetchOne = async (z, x, y) => {
    if (tiles) {
      const key = `${z}/${x}/${y}`, value = tiles instanceof Map ? tiles.get(key) : tiles[key];
      if (value) return await bundleImage(value).catch(() => null);
      if (!(opts.fetchImage || opts.fetchTile || opts.fetchTileBytes) || opts.bundle?.offline) return null;
    }
    // A view gone (opts.signal) decodes nothing more: the bytes stay in the cache for the next one.
    if (opts.fetchTileBytes) {const bytes = await cache.load(TileCache.key('imagery', opts.cacheVersion, z, x, y), () => opts.fetchTileBytes(z, x, y));return opts.signal?.aborted ? null : await decodeTileBytes(bytes);}
    if (opts.fetchTile) return await opts.fetchTile(z, x, y);
    return opts.fetchImage ? await opts.fetchImage(`/tiles/${z}/${x}/${y}.jpg`) : null;
  };
  return (z, x, y) => {
    let timer = null;
    const work = fetchOne(z, x, y);
    const late = new Promise((_, reject) => {timer = setTimeout(() => reject(new TileRetry(`tile ${z}/${x}/${y} timed out`)), ms);});
    return Promise.race([work, late]).then(image => {clearTimeout(timer);return image;}, error => {
      clearTimeout(timer);
      // A tile that arrives after it was given up is let go.
      work.then(image => image?.close?.(), () => {});
      throw error instanceof TileRetry ? error : new TileRetry(String(error?.message || error));
    });
  };
}

/** Plans one texture: the mercator window around a square of side extent_m. */
export function imageryPlan(lat, lon, extent_m, opts) {
  const maxTiles = opts.maxTiles ?? TERRAIN_DEFAULTS.maxTiles;
  const z = imageryZoom(lat, extent_m, maxTiles, opts.maxImageryZoom ?? TERRAIN_DEFAULTS.maxImageryZoom);
  const [nLat, wLon] = localToGps(lat, lon, -extent_m / 2, extent_m / 2), [sLat, eLon] = localToGps(lat, lon, extent_m / 2, -extent_m / 2);
  const [x0, y0] = worldPixel(nLat, wLon, z), [x1, y1] = worldPixel(sLat, eLon, z);
  const tiles = [];
  for (let tx = Math.floor(x0 / 256); tx <= Math.floor(x1 / 256); tx++) for (let ty = Math.floor(y0 / 256); ty <= Math.floor(y1 / 256); ty++) tiles.push([z, tx, ty]);
  // Nearest tiles first, so the pad fills in before the edges.
  const [cx, cy] = worldPixel(lat, lon, z);
  tiles.sort((a, b) => Math.hypot(a[1] * 256 + 128 - cx, a[2] * 256 + 128 - cy) - Math.hypot(b[1] * 256 + 128 - cx, b[2] * 256 + 128 - cy));
  const max = opts.maxTextureSize ?? TERRAIN_DEFAULTS.maxTextureSize;
  const scale = Math.min(1, max / Math.max(x1 - x0, y1 - y0));
  return {z, x0, y0, x1, y1, lat, lon, tiles: tiles.slice(0, maxTiles), width: Math.max(1, Math.ceil((x1 - x0) * scale)), height: Math.max(1, Math.ceil((y1 - y0) * scale)), scale};
}

/**
 * The affine map from local x/z (gpsToLocal around `origin`) to a plan's uv, [a, b, c, d, e, f]
 * with u = a x + b z + c, v = d x + e z + f, fitted at the plan's centre and 500 m east and north
 * (exact there; a few centimetres off across the near texture, about a metre at the far one's edge).
 */
export function planTransform(plan, origin) {
  if (!plan || !Number.isFinite(plan.lat) || !Number.isFinite(plan.lon)) return null;
  const pts = [[0, 0], [500, 0], [0, 500]].map(([e, n]) => localToGps(plan.lat, plan.lon, e, n));
  const loc = pts.map(([lat, lon]) => gpsToLocal([lat, lon, origin[2]], origin)), uv = planUv(plan, pts);
  if (loc.some(p => !p)) return null;
  const [[x0, , z0], [x1, , z1], [x2, , z2]] = loc, det = (x1 - x0) * (z2 - z0) - (x2 - x0) * (z1 - z0);
  if (!(Math.abs(det) > 1e-9)) return null;
  const solve = (w0, w1, w2) => {
    const a = ((w1 - w0) * (z2 - z0) - (w2 - w0) * (z1 - z0)) / det, b = ((x1 - x0) * (w2 - w0) - (x2 - x0) * (w1 - w0)) / det;
    return [a, b, w0 - a * x0 - b * z0];
  };
  return [...solve(uv[0], uv[2], uv[4]), ...solve(uv[1], uv[3], uv[5])];
}

/** UVs for coordinates against a plan (flipY textures: v = 0 at the bottom). */
export function planUv(plan, coords) {
  const uv = new Float32Array(coords.length * 2);
  coords.forEach(([lat, lon], i) => {
    const [px, py] = worldPixel(lat, lon, plan.z);
    uv[2 * i] = (px - plan.x0) / (plan.x1 - plan.x0); uv[2 * i + 1] = 1 - (py - plan.y0) / (plan.y1 - plan.y0);
  });
  return uv;
}

/**
 * Draws one imagery source (a finished {plan, canvas}, any zoom) into a plan's canvas where they
 * overlap: both are web-mercator windows, so a coarser one is drawn scaled up (blurry, never empty)
 * and a finer one scaled down. Returns whether anything was drawn.
 */
export function drawImagerySource(ctx, plan, src) {
  const sp = src?.plan, canvas = src?.canvas;
  if (!ctx || !sp || !canvas || !(canvas.width > 0) || !(canvas.height > 0)) return false;
  const k = 2 ** (plan.z - sp.z); // source world pixels -> this plan's world pixels
  // The overlap in this plan's world pixels.
  const x0 = Math.max(plan.x0, sp.x0 * k), y0 = Math.max(plan.y0, sp.y0 * k), x1 = Math.min(plan.x1, sp.x1 * k), y1 = Math.min(plan.y1, sp.y1 * k);
  if (!(x1 > x0) || !(y1 > y0)) return false;
  const sx = (x0 / k - sp.x0) * sp.scale, sy = (y0 / k - sp.y0) * sp.scale, sw = (x1 - x0) / k * sp.scale, sh = (y1 - y0) / k * sp.scale;
  if (!(sw >= 0.5) || !(sh >= 0.5)) return false;
  try {ctx.drawImage(canvas, sx, sy, sw, sh, (x0 - plan.x0) * plan.scale, (y0 - plan.y0) * plan.scale, (x1 - x0) * plan.scale, (y1 - y0) * plan.scale);}
  catch {return false;}
  return true;
}

/**
 * One imagery texture: its canvas (half transparent where nothing is drawn yet: the ground's colour,
 * and "no photo here" for roofs), drawn into the mesh's material once anything is on it. `prefill`
 * draws other sources (the ground built before this one, this ground's coarser textures) so the
 * ground shows the lower detail while the plan's own tiles load, never empty.
 */
function imageryLayer(T, plan, material, opts, state, slot) {
  const canvas = makeCanvas(opts, plan.width, plan.height);
  const ctx = canvas?.getContext?.('2d');
  if (!ctx) return null;
  ctx.fillStyle = 'rgba(65, 94, 85, 0.5)'; ctx.fillRect(0, 0, plan.width, plan.height);
  const texture = new T.CanvasTexture(canvas);
  texture.colorSpace = T.SRGBColorSpace; texture.anisotropy = 4;
  const layer = {plan, canvas, ctx, texture, material, slot, paintedTiles: new Set(), drawn: 0, attached: false, prefilled: false, done: false};
  // The layer's colour (TONE) is gathered from its tiles as they arrive, into a TONE.grid square
  // CPU canvas: reading it back costs nothing, never the texture canvas (see readTone).
  if (opts.tone !== false) {const cv = makeCanvas(opts, TONE.grid, TONE.grid);layer.toneCtx = cv?.getContext?.('2d', {willReadFrequently: true}) || null;}
  layer.show = () => {
    if (state.disposed) return;
    if (!layer.attached) {material.map = texture; material.color.set(0xffffff); material.needsUpdate = true; layer.attached = true; state.textures.push(texture); if (slot) {slot.texture = texture; slot.attached = true;}}
    texture.needsUpdate = true;
    state.onShow?.(layer);
    opts.onUpdate?.();
  };
  layer.prefill = sources => {
    let any = false;
    // Coarsest first: a finer source drawn later wins where both cover.
    for (const src of [...(sources || [])].filter(Boolean).sort((a, b) => a.plan.z - b.plan.z)) if (src !== layer && drawImagerySource(ctx, plan, src)) any = true;
    if (any) {layer.prefilled = true; layer.show();}
    return any;
  };
  return layer;
}

/**
 * Draws a layer's tiles into its texture as they arrive. Resolves the count drawn. The first
 * tile shows at once; later ones are uploaded (the whole texture) and redrawn together at most
 * every imageryFlushMs, not once per tile.
 */
async function paintImagery(layer, opts, state) {
  if (!layer) return 0;
  const {plan, ctx} = layer, load = tileLoader(opts);
  let next = 0, flushed = 0, timer = null;
  const flushMs = Number.isFinite(opts.imageryFlushMs) ? opts.imageryFlushMs : TERRAIN_DEFAULTS.imageryFlushMs;
  const flush = () => {
    if (timer) {clearTimeout(timer); timer = null;}
    if (state.disposed || flushed === layer.drawn) return;
    flushed = layer.drawn;
    layer.show();
  };
  // A tile that failed or timed out goes to the back of the list, asked for again a little later.
  const queue = plan.tiles.map(t => ({t, tries: 0}));
  const maxTries = Number.isFinite(opts.tileRetries) ? opts.tileRetries : TERRAIN_DEFAULTS.tileRetries;
  const retryMs = Number.isFinite(opts.tileRetryMs) ? opts.tileRetryMs : TERRAIN_DEFAULTS.tileRetryMs;
  const toneScale = TONE.grid / plan.width;
  const worker = async () => {
    while (next < queue.length && !state.disposed) {
      // While the page is hidden no tile is asked for (opts.gate: the view's whenVisible).
      if (opts.gate) {await opts.gate();if (state.disposed) break;}
      const job = queue[next++], [z, x, y] = job.t;
      if (job.tries) await new Promise(r => setTimeout(r, retryMs));
      let image = null;
      try {image = await load(z, x, y);} catch {if (++job.tries < maxTries) queue.push(job);continue;}
      if (!image || state.disposed) {image?.close?.();continue;}
      const px = (x * 256 - plan.x0) * plan.scale, py = (y * 256 - plan.y0) * plan.scale, side = 256 * plan.scale;
      ctx.drawImage(image, px, py, side + .5, side + .5);
      layer.paintedTiles.add(x + "/" + y);
      layer.toneCtx?.drawImage(image, px * toneScale, py * toneScale, side * toneScale + .5, side * toneScale + .5);
      image.close?.();
      layer.drawn++;
      if (!layer.attached || flushMs <= 0) flush(); else timer ||= setTimeout(flush, flushMs);
      await new Promise(r => setTimeout(r, 0));
    }
  };
  await Promise.all(Array.from({length: Math.max(1, opts.concurrency ?? TERRAIN_DEFAULTS.concurrency)}, worker));
  flush();
  layer.done = true;
  if (!layer.attached) layer.texture.dispose();
  return layer.drawn;
}

/**
 * Paints the layers coarsest first (the horizon, the middle ring, the DEM square, the near square):
 * the whole view has imagery after a few dozen small tiles, then gains detail inward. Every layer
 * starts from what is already there (the previous ground's textures, `previous`), and each finer
 * one also from this ground's coarser ones as they finish, so no part of the ground pops to empty.
 * Resolves the tiles drawn per layer, in the order given.
 */
function paintLayers(layers, opts, state, previous, onDone) {
  const live = layers.filter(Boolean);
  for (const layer of live) layer.prefill(previous);
  const order = [...live].sort((a, b) => a.plan.z - b.plan.z);
  const finished = [];
  const run = (async () => {
    for (const layer of order) {
      if (state.disposed) break;
      if (finished.length) layer.prefill([...finished, ...(previous || [])]);
      await paintImagery(layer, opts, state);
      if (layer.drawn > 0) finished.push(layer);
      if (!state.disposed) onDone?.(layer);
    }
    return layers.map(l => l ? l.drawn : 0);
  })();
  return run.catch(() => layers.map(() => 0));
}

// ---------------------------------------------------------------- the clipmap: detail where the camera is
//
// The ground's own textures (the DEM square's and the rings') are placed around the ground's
// centre, so at a low tilt the ground nearest the camera (the bottom of the screen, where one
// screen pixel covers the least ground) was drawn from the coarse texture while the area around the
// view centre was sharp. ImageryClipmap adds CLIPMAP.levels nested textures centred on the camera,
// like a navigation app's 3D view: level 0 at the zoom whose texel matches a screen pixel at the
// nearest visible ground, each next one a zoom coarser and twice the side, so the imagery's zoom
// falls with distance from the camera the way a screen pixel's footprint grows. Each is
// CLIPMAP.texturePx square (4 x 4 tiles at 1,024 px), placed a little ahead of the camera along
// its view (behind it is off screen) on the tile grid, and moved a whole tile at a time once the
// camera has gone most of a tile from its place, keeping what is already drawn there (the textures
// wrap, so a move uploads only the new tiles: see ImageryClipmap). The ground's shader (clipShader)
// picks per pixel the finest level that has a tile there, fading each level into the next coarser
// one over the outer CLIPMAP.edge of its window, and falls back to the coarser ones and to the
// ground's own texture where a level's tiles are not drawn yet (they start transparent), so
// nothing pops to empty while tiles load and no level ends on a hard edge. Budget: 4 levels of
// 1,024 px are the same 4 M texels as the 2,048 px near texture they replace, and at most 64 tiles,
// the near texture's 8 x 8; the triangle budget is unchanged.
//
// Pure layout: clipmapLayout() (tests/terrain.test.mjs); the levels and their tiles: the class.
export const CLIPMAP = Object.freeze({levels: 4, texturePx: 1024, minZoom: 10, ahead: 0.375, edge: 0.12, uploadsPerFrame: 4});

/** Side of one tile at zoom z, metres on the ground at `lat`. */
export function tileMetres(lat, z) {return 2 * Math.PI * EARTH_RADIUS_M * Math.cos(lat * Math.PI / 180) / 2 ** z;}
/** [lat, lon] of a world pixel (256 px tiles) at zoom z (worldPixel's inverse). */
export function gpsOfWorldPixel(px, py, z) {
  const n = 256 * 2 ** z;
  return [Math.atan(Math.sinh(Math.PI * (1 - 2 * py / n))) * 180 / Math.PI, px / n * 360 - 180];
}
/** The coarsest zoom whose texel is no larger than `metresPerPixel` (a screen pixel's footprint), clamped. */
export function zoomForPixel(lat, metresPerPixel, maxZoom, minZoom = 0) {
  const z = Math.ceil(Math.log2(tileMetres(lat, 0) / 256 / Math.max(1e-3, metresPerPixel)));
  return Math.max(minZoom, Math.min(maxZoom, Number.isFinite(z) ? z : maxZoom));
}

/**
 * Where the clipmap's levels go for a camera (pure). cam: {eye: [x, y, z], target: [x, y, z],
 * ground: the ground's height under the eye, fovDeg, heightPx (the drawing buffer's height)}.
 * The finest zoom is the one for the nearest ground on screen (the bottom edge's ray, or straight
 * down): `fov / heightPx` radians a pixel at that distance. Level k is that zoom minus k, its
 * centre (local [x, z]) `ahead` of its side in front of the camera, scaled by how level the view is.
 * No level at or under `floorZoom` (the ground texture's own zoom): seen from high up there are fewer
 * levels, or none.
 */
export function clipmapLayout(cam, lat, o = {}) {
  const levels = Math.max(1, o.levels ?? CLIPMAP.levels), px = o.texturePx ?? CLIPMAP.texturePx;
  const maxZoom = o.maxZoom ?? TERRAIN_DEFAULTS.maxImageryZoom, minZoom = o.minZoom ?? CLIPMAP.minZoom;
  const [ex, ey, ez] = cam.eye, [tx, ty, tz] = cam.target;
  const h = Math.max(2, ey - (Number.isFinite(cam.ground) ? cam.ground : 0));
  const dx = tx - ex, dy = ty - ey, dz = tz - ez, len = Math.hypot(dx, dy, dz) || 1, horiz = Math.hypot(dx, dz);
  const fov = (cam.fovDeg || 50) * Math.PI / 180, pitch = Math.atan2(-dy, horiz);
  const bottom = Math.min(Math.PI / 2, pitch + fov / 2);
  const nearest = bottom > 0.02 ? h / Math.sin(bottom) : h * 50;
  const fine = zoomForPixel(lat, nearest * fov / Math.max(1, cam.heightPx || 1), maxZoom, Math.min(maxZoom, minZoom + levels - 1));
  const fwd = horiz > 1e-6 ? [dx / horiz, dz / horiz] : [0, 0], level = horiz / len;
  const out = [];
  // Levels no finer than the ground's own texture there (`floorZoom`) would add nothing.
  const floor = Number.isFinite(o.floorZoom) ? o.floorZoom : -1;
  for (let k = 0; k < levels && fine - k >= 0 && fine - k > floor; k++) {
    const z = fine - k, side = px / 256 * tileMetres(lat, z), ahead = side * (o.ahead ?? CLIPMAP.ahead) * level;
    out.push({z, side, centre: [ex + fwd[0] * ahead, ez + fwd[1] * ahead]});
  }
  return {fine, nearest, levels: out};
}

/**
 * A level's tile window at zoom z around world pixel (cx, cy): `across` tiles a side, starting at
 * tile (tx0, ty0). It stays where it is (`prev`, same zoom) until the wanted place is 3/4 of a tile
 * away, so small moves redraw nothing.
 */
export function clipWindow(cx, cy, z, across, prev) {
  const fx = cx / 256 - across / 2, fy = cy / 256 - across / 2;
  if (prev && prev.z === z && Math.abs(fx - prev.tx0) < 0.75 && Math.abs(fy - prev.ty0) < 0.75) return prev;
  return {z, tx0: Math.round(fx), ty0: Math.round(fy)};
}

/** The plan (imageryPlan's shape: drawImagerySource, planUv and planTransform take it) of a window. */
export function clipPlan(win, across, px, eyePixel) {
  const {z, tx0, ty0} = win, x0 = tx0 * 256, y0 = ty0 * 256, x1 = x0 + across * 256, y1 = y0 + across * 256;
  const [lat, lon] = gpsOfWorldPixel((x0 + x1) / 2, (y0 + y1) / 2, z), max = 2 ** z, tiles = [];
  for (let tx = tx0; tx < tx0 + across; tx++) for (let ty = ty0; ty < ty0 + across; ty++) if (ty >= 0 && ty < max) tiles.push([z, ((tx % max) + max) % max, ty, tx]);
  const [ex, ey] = eyePixel || [(x0 + x1) / 2, (y0 + y1) / 2];
  tiles.sort((a, b) => Math.hypot(a[3] * 256 + 128 - ex, a[2] * 256 + 128 - ey) - Math.hypot(b[3] * 256 + 128 - ex, b[2] * 256 + 128 - ey));
  return {z, x0, y0, x1, y1, lat, lon, tiles, width: px, height: px, scale: px / (across * 256), tx0, ty0};
}

/**
 * The ground shader's imagery part (MeshLambertMaterial through onBeforeCompile).
 *
 * Clipmap levels: each level's window uv from the vertex's local x/z (planTransform: u = a x + b z
 * + c), its colour where its texel is drawn (alpha; un-premultiplied) and inside its window (faded
 * over the outer CLIPMAP.edge of it, so a finer level blends into the coarser one under it instead
 * of ending on an edge), in the ground's tone (TONE: rgb * w + xyz). A level's texture wraps (a tile sits at its
 * column and row modulo the window's side, see ImageryClipmap): the texel is read at the window uv
 * plus the level's offset (gsClipO), rows top-down. Levels are composited finest first and stop
 * once a pixel is covered, so most pixels read one texture (the gradients for mipmapping come
 * from x/z before the branches). The ground's own texture (map) is the base under all of them.
 *
 * `outer`: the next coarser ground texture (gsOutMap, by its own x/z transform) is
 * blended in over the outer gsOutBand of this texture's square (each in its own tone, gsTone and gsOutT), so the DEM square's imagery fades
 * into the middle ring's (and that into the horizon's) instead of ending on a hard edge.
 */
export function clipShader(levels, outer = false) {
  const pars = [], body = [], e0 = CLIPMAP.edge.toFixed(3), e1 = (1 - CLIPMAP.edge).toFixed(3);
  for (let i = 0; i < levels; i++) {
    pars.push(`uniform sampler2D gsClipMap${i};uniform vec3 gsClipU${i};uniform vec3 gsClipV${i};uniform vec2 gsClipO${i};uniform vec4 gsClipT${i};uniform float gsClipOn${i};`);
    body.push(`if(gsRest>0.002&&gsClipOn${i}>0.5){vec2 uv=vec2(dot(gsClipU${i}.xy,vGsXZ)+gsClipU${i}.z,dot(gsClipV${i}.xy,vGsXZ)+gsClipV${i}.z);`
      + `if(all(greaterThan(uv,vec2(0.0)))&&all(lessThan(uv,vec2(1.0)))){`
      + `vec4 t=textureGrad(gsClipMap${i},vec2(uv.x+gsClipO${i}.x,gsClipO${i}.y+1.0-uv.y),vec2(dot(gsClipU${i}.xy,gsDx),-dot(gsClipV${i}.xy,gsDx)),vec2(dot(gsClipU${i}.xy,gsDy),-dot(gsClipV${i}.xy,gsDy)));`
      + `vec2 e=smoothstep(vec2(0.0),vec2(${e0}),uv)*smoothstep(vec2(1.0),vec2(${e1}),uv);`
      + `float w=e.x*e.y*smoothstep(0.55,0.95,t.a)*gsRest;gsAcc+=max(t.rgb/max(t.a,0.001)*gsClipT${i}.w+gsClipT${i}.xyz,0.0)*w;gsRest-=w;}}`);
  }
  if (outer) pars.push('uniform sampler2D gsOutMap;uniform vec3 gsOutU;uniform vec3 gsOutV;uniform vec4 gsOutT;uniform float gsOutOn;uniform float gsOutBand;');
  const blend = outer ? 'if(gsOutOn>0.5){vec2 q=smoothstep(vec2(0.0),vec2(gsOutBand),vMapUv)*smoothstep(vec2(1.0),vec2(1.0-gsOutBand),vMapUv);float k=q.x*q.y;'
    + 'if(k<0.999){vec2 ou=vec2(dot(gsOutU.xy,vGsXZ)+gsOutU.z,dot(gsOutV.xy,vGsXZ)+gsOutV.z);'
    + 'gsM=mix(textureGrad(gsOutMap,ou,vec2(dot(gsOutU.xy,gsDx),dot(gsOutV.xy,gsDx)),vec2(dot(gsOutU.xy,gsDy),dot(gsOutV.xy,gsDy))).rgb*gsOutT.w+gsOutT.xyz,gsM,k);}}' : '';
  return {
    vertexPars: 'varying vec2 vGsXZ;', vertex: 'vGsXZ=position.xz;',
    fragmentPars: 'varying vec2 vGsXZ;uniform vec4 gsTone;' + pars.join(''),
    fragment: 'vec2 gsDx=dFdx(vGsXZ),gsDy=dFdy(vGsXZ);vec3 gsAcc=vec3(0.0);float gsRest=1.0;\n'
      + '#ifdef USE_MAP\nvec2 gsMx=dFdx(vMapUv),gsMy=dFdy(vMapUv);\n#endif\n' + body.join('')
      + '\nvec3 gsBase=diffuseColor.rgb;\n#ifdef USE_MAP\nif(gsRest>0.002){vec3 gsM=textureGrad(map,vMapUv,gsMx,gsMy).rgb*gsTone.w+gsTone.xyz;' + blend + 'gsBase*=max(gsM,0.0);}\n#endif\n'
      + 'diffuseColor.rgb=gsAcc+gsBase*gsRest;',
  };
}

/** One transparent texel: a level with nothing drawn yet. */
function emptyTexture(T) {
  const t = new T.DataTexture(new Uint8Array(4), 1, 1);t.needsUpdate = true;return t;
}

/**
 * Patches a ground material (its imagery in its tone, material.userData.gsTone) with the clipmap's levels (`levels`, their shared `uniforms`: a moved
 * level needs no recompile) and/or an outer blend (outerBlend()). Returns the material.
 */
export function patchGround(T, material, {levels = 0, uniforms = null, outer = null} = {}) {
  if (!material || material.userData?.gsGround) return material;
  // The material's own tone (TONE), set by linkGround.
  const tone = material.userData.gsTone = {value: new T.Vector4(0, 0, 0, 1)};
  const s = clipShader(levels, !!outer), all = {...(uniforms || {}), ...(outer?.uniforms || {}), gsTone: tone};
  material.userData.gsGround = true;if (levels) material.userData.gsClip = true;if (outer) material.userData.gsOuter = outer;
  material.onBeforeCompile = shader => {
    Object.assign(shader.uniforms, all);
    shader.vertexShader = shader.vertexShader.replace('#include <common>', '#include <common>\n' + s.vertexPars).replace('#include <begin_vertex>', '#include <begin_vertex>\n' + s.vertex);
    shader.fragmentShader = shader.fragmentShader.replace('#include <common>', '#include <common>\n' + s.fragmentPars).replace('#include <map_fragment>', s.fragment);
  };
  material.customProgramCacheKey = () => `gs26-ground-${levels}-${outer ? 1 : 0}`;
  material.needsUpdate = true;
  return material;
}

/** Width of the band (a fraction of a ground texture's side) over which it fades into the next coarser one. */
export const OUTER_BAND = 0.125;
/** The uniforms of an outer blend (clipShader `outer`); off until setOuter gives it a texture. */
export function outerBlend(T) {
  const empty = emptyTexture(T);
  return {empty, uniforms: {gsOutMap: {value: empty}, gsOutU: {value: new T.Vector3()}, gsOutV: {value: new T.Vector3()},
    gsOutT: {value: new T.Vector4(0, 0, 0, 1)}, gsOutOn: {value: 0}, gsOutBand: {value: OUTER_BAND}}};
}
/** Points an outer blend at a ground layer ({plan, texture, attached}) in its tone ([r, g, b offset, scale]). */
export function setOuter(blend, layer, origin, tone = NO_TONE) {
  if (!blend) return;
  const u = blend.uniforms, xf = layer?.attached ? planTransform(layer.plan, origin) : null;
  u.gsOutOn.value = xf ? 1 : 0;u.gsOutMap.value = xf ? layer.texture : blend.empty;
  if (xf) {u.gsOutU.value.set(xf[0], xf[1], xf[2]);u.gsOutV.value.set(xf[3], xf[4], xf[5]);}
  u.gsOutT.value.set(tone[0], tone[1], tone[2], tone[3]);
}

// ---------------------------------------------------------------- tone: one colour across zooms
//
// A station's imagery comes from different sources at different zooms (Esri World Imagery: a dark
// green satellite mosaic up to about z12, paler aerial photos from z13: on one station's screens
// the z11 mosaic averaged sRGB (64, 77, 37) where the z13 photos averaged (118, 119, 106)), so a coarser
// texture showed as a patch of another colour beside a finer one. Each ground texture's colour is
// read on a coarse grid once it is drawn (toneGridOf) and given a tone, [r, g, b offset, scale] in
// linear light (rgb * scale + offset), that gives it its finer neighbour's mean colour where both
// have imagery, the DEM square's texture being the reference: the middle ring matches the square,
// the horizon the middle ring, a clipmap level the ground under it. The scale is the ratio of the
// two mean luminances (TONE.min..max) and the offset makes up the rest per channel, so the mean
// colour moves and the detail's contrast scales evenly, with no channel's noise amplified alone.
export const TONE = Object.freeze({grid: 48, minCells: 6, min: 0.25, max: 4});
export const NO_TONE = Object.freeze([0, 0, 0, 1]);
const srgbLinear = v => {const c = v / 255;return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;};
/** A texture's colour on an n x n grid ({z, x0, y0, x1, y1} window; rgba n*n*4, top row first): linear RGB where fully drawn. */
export function toneGridOf(plan, n, rgba) {
  const rgb = new Float32Array(n * n * 3), ok = new Uint8Array(n * n);
  for (let i = 0; i < n * n; i++) if (rgba[i * 4 + 3] >= 250) {ok[i] = 1;for (let c = 0; c < 3; c++) rgb[i * 3 + c] = srgbLinear(rgba[i * 4 + c]);}
  return {z: plan.z, x0: plan.x0, y0: plan.y0, x1: plan.x1, y1: plan.y1, n, rgb, ok};
}
/** The grid cell at a zoom-0 world pixel, or -1 (outside, or not drawn there). */
export function toneCell(g, wx, wy) {
  const k = 2 ** g.z, c = Math.floor((wx * k - g.x0) / (g.x1 - g.x0) * g.n), r = Math.floor((wy * k - g.y0) / (g.y1 - g.y0) * g.n);
  if (!(c >= 0 && c < g.n && r >= 0 && r < g.n)) return -1;
  const i = r * g.n + c;return g.ok[i] ? i : -1;
}
/** Sums [ref r, g, b, src r, g, b, cells] over `src`'s drawn cells where `ref` (in its tone) is drawn too. */
export function toneSums(ref, src, refTone = NO_TONE, out = [0, 0, 0, 0, 0, 0, 0]) {
  const k = 2 ** src.z, n = src.n;
  for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) {
    const i = r * n + c;if (!src.ok[i]) continue;
    const j = toneCell(ref, (src.x0 + (c + 0.5) / n * (src.x1 - src.x0)) / k, (src.y0 + (r + 0.5) / n * (src.y1 - src.y0)) / k);
    if (j < 0) continue;
    for (let ch = 0; ch < 3; ch++) {out[ch] += ref.rgb[j * 3 + ch] * refTone[3] + refTone[ch];out[ch + 3] += src.rgb[i * 3 + ch];}
    out[6]++;
  }
  return out;
}
const luminance = (r, g, b) => 0.2126 * r + 0.7152 * g + 0.0722 * b;
/** The tone ([r, g, b offset, scale]) giving toneSums' source the reference's mean colour, or null with too little overlap. */
export function toneFit(sums) {
  const n = sums[6];if (!(n >= TONE.minCells)) return null;
  const ref = [0, 1, 2].map(c => sums[c] / n), src = [3, 4, 5].map(c => sums[c] / n);
  const k = Math.max(TONE.min, Math.min(TONE.max, luminance(...ref) / Math.max(1e-6, luminance(...src))));
  return [ref[0] - src[0] * k, ref[1] - src[1] * k, ref[2] - src[2] * k, k];
}
/** The tone that makes `src` (a tone grid) look like `ref` in its tone `refTone`, or null. */
export function toneOf(ref, src, refTone = NO_TONE) {return ref && src ? toneFit(toneSums(ref, src, refTone)) : null;}
const toneCanvases = new WeakMap();
/**
 * Reads a drawn canvas or image into a tone grid (null where it cannot be read: tests, a tainted image).
 * The grid canvas is a CPU one (willReadFrequently): reading back a GPU canvas waits for every
 * frame the GPU has queued, so with a slow GPU (software WebGL) each tile's read stalled the page
 * for up to a frame and the imagery took tens of seconds to fill, drawing all the while.
 */
function readTone(source, plan, opts, n = TONE.grid) {
  try {
    // One small CPU canvas per size and source of canvases, reused for every tile.
    let byN = toneCanvases.get(opts);if (!byN) toneCanvases.set(opts, byN = new Map());
    let ctx = byN.get(n);
    if (ctx === undefined) {ctx = makeCanvas(opts, n, n)?.getContext?.('2d', {willReadFrequently: true}) || null;byN.set(n, ctx);}
    if (!ctx?.getImageData) return null;
    ctx.clearRect(0, 0, n, n);ctx.drawImage(source, 0, 0, n, n);
    return toneGridOf(plan, n, ctx.getImageData(0, 0, n, n).data);
  } catch {return null;}
}

/** A ground texture's tone grid from the tiles drawn into it (its toneCtx), or null. */
function layerTone(layer) {
  try {return layer.toneCtx?.getImageData ? toneGridOf(layer.plan, TONE.grid, layer.toneCtx.getImageData(0, 0, TONE.grid, TONE.grid).data) : null;} catch {return null;}
}

/**
 * Ties a ground's textures together, finest to coarsest (`chain`: [{layer, blend}], the layer's
 * material blending into the next one's texture over its outer band; `ref` the DEM square's
 * layer): tones (TONE) once each texture is drawn, and the blends' textures as they attach.
 * Returns {sync(), sources()}: sync() after a layer shows or finishes (true when a tone changed:
 * redraw); sources() the tone grids with their tones for the clipmap ([{grid, tone}], finest first).
 */
function linkGround(chain, ref, origin, opts) {
  const live = chain.filter(c => c.layer), toneFor = new Map();
  const sync = () => {
    const before = JSON.stringify([...toneFor.values()]);
    // opts.tone === false: each texture keeps its own colour (tests/map-3d-lod-browser.mjs tells zooms by colour).
    if (opts.tone !== false) for (const c of live) if (c.layer.done && c.layer.drawn > 0 && !c.layer.tone) c.layer.tone = layerTone(c.layer);
    const at = live.findIndex(c => c.layer === ref);
    toneFor.clear();
    if (at >= 0) {
      toneFor.set(ref, NO_TONE);
      // Outward from the reference, then inward: each matches its neighbour on the reference's side
      // (and keeps that neighbour's tone while either has not been read).
      for (const [from, step] of [[at + 1, 1], [at - 1, -1]]) for (let i = from; i >= 0 && i < live.length; i += step) {
        const near = live[i - step].layer, t = toneFor.get(near), l = live[i].layer;
        toneFor.set(l, toneOf(near.tone, l.tone, t) || t);
      }
    }
    live.forEach((c, i) => {
      const t = toneFor.get(c.layer) || NO_TONE, next = live[i + 1]?.layer;
      c.layer.material?.userData?.gsTone?.value.set(t[0], t[1], t[2], t[3]);
      if (c.blend) setOuter(c.blend, next, origin, toneFor.get(next) || t);
    });
    return JSON.stringify([...toneFor.values()]) !== before;
  };
  const sources = () => {
    const at = live.findIndex(c => c.layer === ref);
    return at < 0 ? [] : live.slice(at).filter(c => c.layer.tone).map(c => ({grid: c.layer.tone, tone: toneFor.get(c.layer) || NO_TONE}));
  };
  return {sync, sources};
}

/**
 * The clipmap's levels (ImageryClipmap): each a GPU texture of CLIPMAP.texturePx a side holding
 * `across` x `across` tiles that wraps. A tile sits at (column mod across, row mod across), so when
 * the window moves by a tile the tiles still inside stay where they are and only the new row or
 * column is uploaded (and the slots it frees cleared), a 256 px square each, never the whole
 * texture. Uploads happen in upload(renderer), called each frame before drawing, at most
 * CLIPMAP.uploadsPerFrame tiles a frame (clears are not limited: a cleared slot must never show
 * the tile that was there before), so turning the camera does not stall a frame on texture copies.
 * Each tile's colour is read as it arrives and the level takes the tone of the ground under it (setTone).
 */
export class ImageryClipmap {
  /**
   * opts: {levels?, texturePx?, minZoom?, imageryFlushMs?, concurrency?, anisotropy?, createCanvas?, onUpdate?}.
   * configure() gives it the local frame's origin and the tile source (loadTerrain's options:
   * fetchTileBytes / fetchTile / fetchImage / bundle, tileCache, cacheVersion, maxImageryZoom).
   */
  constructor(T, opts = {}) {
    this.T = T;this.opts = opts;this.count = Math.max(1, Math.min(6, opts.levels ?? CLIPMAP.levels));
    this.px = opts.texturePx ?? CLIPMAP.texturePx;this.across = Math.max(1, Math.round(this.px / 256));
    this.empty = emptyTexture(T);this.uniforms = {};this.levels = [];this.source = null;this.origin = null;this.key = '';
    for (let i = 0; i < this.count; i++) {
      this.uniforms[`gsClipMap${i}`] = {value: this.empty};this.uniforms[`gsClipU${i}`] = {value: new T.Vector3()};
      this.uniforms[`gsClipV${i}`] = {value: new T.Vector3()};this.uniforms[`gsClipO${i}`] = {value: new T.Vector2()};
      this.uniforms[`gsClipT${i}`] = {value: new T.Vector4(0, 0, 0, 1)};this.uniforms[`gsClipOn${i}`] = {value: 0};
    }
    this.queue = [];this.running = 0;this.flushTimer = null;this.version = 0;this.disposed = false;this.tone = null;
    this.stats = {requested: 0, drawn: 0, replans: 0, uploads: 0, clears: 0};
  }
  /** The local frame (origin [lat, lon, alt]) and the tile source; a different one starts over. */
  configure(origin, source = {}) {
    const key = `${origin?.join(',')}|${source.cacheVersion || ''}|${source.maxImageryZoom || ''}`;
    this.source = source;
    if (key === this.key) return;
    this.key = key;this.origin = origin;
    for (const l of this.levels) this.reset(l);
    this.queue = [];this.version++;this.syncUniforms();
  }
  /** A slot's next upload: a tile image, or null to clear it (an image waiting there is let go). */
  setOp(l, slot, image) {const old = l.ops.get(slot);if (old && old !== image) old.close?.();l.ops.set(slot, image);}
  /** A level emptied: nothing drawn, its texture all transparent again. */
  reset(l) {
    for (const image of l.ops.values()) image?.close?.();
    l.plan = null;l.win = null;l.drawn.clear();l.missing.clear();l.slots.clear();l.ops.clear();l.tones.clear();l.painted = false;
    l.texture.needsUpdate = true;
  }
  makeLevel() {
    const T = this.T;
    this.zeros ||= new Uint8Array(this.px * this.px * 4);
    const texture = new T.DataTexture(this.zeros, this.px, this.px);
    texture.colorSpace = T.SRGBColorSpace;texture.wrapS = texture.wrapT = T.RepeatWrapping;
    texture.magFilter = T.LinearFilter;texture.minFilter = T.LinearMipmapLinearFilter;texture.generateMipmaps = true;
    texture.anisotropy = this.opts.anisotropy ?? 4;texture.needsUpdate = true;
    // slots: slot index -> the tile ("x/y") in it (or about to be); ops: slot -> image to upload, or null to clear.
    // tones: tile -> its 8 x 8 tone grid (toneGridOf).
    return {texture, plan: null, win: null, drawn: new Set(), missing: new Set(), slots: new Map(), ops: new Map(), tones: new Map(), painted: false};
  }
  slotOf(tx, ty) {const a = this.across;return ((ty % a) + a) % a * a + ((tx % a) + a) % a;}
  /** Moves a level to a new plan: tiles still inside stay in their slots, the slots of the others are cleared. */
  replan(level, plan) {
    const old = level.plan;
    this.stats.replans++;
    const inside = new Set(plan.tiles.map(t => `${t[3]}/${t[2]}`));
    if (!old || old.z !== plan.z) {
      // Another zoom: every slot is cleared (a pending upload is dropped).
      for (let s = 0; s < this.across * this.across; s++) this.setOp(level, s, null);
      level.slots.clear();level.drawn.clear();level.missing.clear();level.tones.clear();level.painted = false;
    } else {
      for (const [s, k] of level.slots) if (!inside.has(k)) {level.slots.delete(s);this.setOp(level, s, null);}
      for (const k of [...level.drawn]) if (!inside.has(k)) {level.drawn.delete(k);level.tones.delete(k);}
    }
    level.plan = plan;
  }
  /**
   * Places the levels for a camera (see clipmapLayout); cheap when nothing moved. Returns true
   * when a level moved (its texture or place changed: the buildings' roofs follow).
   */
  update(cam) {
    if (this.disposed || !this.origin || !this.source) return false;
    const lat = this.origin[0], maxZoom = Math.min(TERRAIN_DEFAULTS.maxImageryZoom, this.source.maxImageryZoom ?? TERRAIN_DEFAULTS.maxImageryZoom);
    const layout = clipmapLayout(cam, lat, {levels: this.count, texturePx: this.px, maxZoom, minZoom: this.opts.minZoom ?? CLIPMAP.minZoom, floorZoom: this.source.floorZoom});
    const toGps = ([x, z]) => localToGps(this.origin[0], this.origin[1], x, -z);
    const eyeGps = toGps([cam.eye[0], cam.eye[2]]);
    // Same zoom keeps its level (texture and what is drawn); the others take the levels left over.
    const free = this.levels.filter(l => !layout.levels.some(w => w.z === l.plan?.z));
    while (this.levels.length < layout.levels.length) {const l = this.makeLevel();this.levels.push(l);free.push(l);}
    let moved = false;const next = [];
    for (const want of layout.levels) {
      const level = this.levels.find(l => l.plan?.z === want.z && !next.includes(l)) || free.shift();
      if (!level) break;
      const [clat, clon] = toGps(want.centre), [cx, cy] = worldPixel(clat, clon, want.z);
      const win = clipWindow(cx, cy, want.z, this.across, level.plan?.z === want.z ? level.win : null);
      if (win !== level.win) {level.win = win;this.replan(level, clipPlan(win, this.across, this.px, worldPixel(eyeGps[0], eyeGps[1], want.z)));moved = true;}
      next.push(level);
    }
    for (const l of this.levels) if (!next.includes(l)) next.push(l);
    const active = Math.min(this.count, layout.levels.length);
    if (moved || active !== this.active || next.some((l, i) => l !== this.levels[i])) {this.levels = next;this.active = active;moved = true;this.syncUniforms();this.enqueue();}
    return moved;
  }
  /** The levels in use (fewer than CLIPMAP.levels from high up: none at or under the floor zoom). */
  live() {return this.levels.slice(0, this.active ?? this.count);}
  /** The ground texture's zoom: levels no finer than it are not made (see clipmapLayout). */
  setFloor(z) {if (this.source) this.source.floorZoom = Number.isFinite(z) ? z : undefined;}
  /**
   * The ground's tone grids the levels match (linkGround().sources, or a function returning them:
   * [{grid, tone}], finest first); the levels' tones follow at once.
   */
  setTone(sources) {this.tone = sources || null;this.syncUniforms();}
  /** A level's tone: its tiles' colours against the finest ground drawn under each (TONE). */
  levelTone(l) {
    const sources = typeof this.tone === 'function' ? this.tone() : this.tone, s = [0, 0, 0, 0, 0, 0, 0];
    if (sources?.length) for (const g of l.tones.values()) for (const {grid, tone} of sources) {
      const before = s[6];toneSums(grid, g, tone, s);
      if (s[6] > before) break;
    }
    return toneFit(s) || NO_TONE;
  }
  syncUniforms() {
    const a = this.across;
    this.levels.forEach((l, i) => {
      if (i >= this.count) return;
      const xf = l.plan && this.origin && i < (this.active ?? this.count) ? planTransform(l.plan, this.origin) : null, on = !!xf && (l.painted || l.drawn.size > 0);
      this.uniforms[`gsClipMap${i}`].value = on ? l.texture : this.empty;this.uniforms[`gsClipOn${i}`].value = on ? 1 : 0;
      if (xf) {
        this.uniforms[`gsClipU${i}`].value.set(xf[0], xf[1], xf[2]);this.uniforms[`gsClipV${i}`].value.set(xf[3], xf[4], xf[5]);
        this.uniforms[`gsClipO${i}`].value.set((((l.plan.tx0 % a) + a) % a) / a, (((l.plan.ty0 % a) + a) % a) / a);
      }
      const t = this.levelTone(l);this.uniforms[`gsClipT${i}`].value.set(t[0], t[1], t[2], t[3]);
    });
  }
  /** Every level's missing tiles, coarsest level first, each nearest the camera first. */
  enqueue() {
    const jobs = [];
    const live = this.live();
    for (let i = live.length - 1; i >= 0; i--) {
      const l = live[i];if (!l.plan) continue;
      for (const t of l.plan.tiles) if (!l.drawn.has(`${t[3]}/${t[2]}`) && !l.missing.has(`${t[3]}/${t[2]}`)) jobs.push({level: l, plan: l.plan, tile: t});
    }
    this.queue = jobs;this.pump();
  }
  pump() {
    const max = Math.max(1, this.opts.concurrency ?? TERRAIN_DEFAULTS.concurrency);
    // opts.paused(): the page is hidden; pump() again when it shows (map-3d.js).
    while (this.running < max && this.queue.length && !this.disposed && !this.opts.paused?.()) {
      const job = this.queue.shift();
      if (job.level.plan !== job.plan || job.level.drawn.has(`${job.tile[3]}/${job.tile[2]}`)) continue;
      this.running++;this.stats.requested++;
      const version = this.version, load = tileLoader(this.source);
      load(job.tile[0], job.tile[1], job.tile[2]).then(image => {
        const l = job.level, p = l.plan, t = job.tile, key = `${t[3]}/${t[2]}`;
        // The station has no such tile: not asked for again while the level keeps it.
        if (!image) {l.missing.add(key);return;}
        this.retryMs = 0;
        // Put where the tile is in the level's plan now (it may have moved on by a tile).
        if (this.disposed || version !== this.version || !p || p.z !== t[0] || t[3] < p.tx0 || t[3] >= p.tx0 + this.across || t[2] < p.ty0 || t[2] >= p.ty0 + this.across) {image.close?.();return;}
        const first = !l.painted && l.drawn.size === 0, slot = this.slotOf(t[3], t[2]);
        this.setOp(l, slot, image);l.slots.set(slot, key);
        l.drawn.add(key);l.painted = true;this.stats.drawn++;
        const tone = this.source.tone === false ? null : readTone(image, {z: p.z, x0: t[3] * 256, y0: t[2] * 256, x1: t[3] * 256 + 256, y1: t[2] * 256 + 256}, this.opts, 8);
        if (tone) l.tones.set(key, tone);
        this.schedule(first);
      }).catch(() => {
        // Failed or timed out: asked for again a little later (while the level still wants it).
        if (this.disposed || version !== this.version) return;
        // Backing off while the station keeps failing (a minute at most); a drawn tile resets it.
        const base = Number.isFinite(this.opts.tileRetryMs) ? this.opts.tileRetryMs : TERRAIN_DEFAULTS.tileRetryMs;
        this.retryMs = Math.min(60000, this.retryMs ? this.retryMs * 2 : base);
        clearTimeout(this.retryTimer);
        this.retryTimer = setTimeout(() => {this.retryTimer = null;if (!this.disposed) this.enqueue();}, this.retryMs);
      }).finally(() => {this.running--;this.pump();});
    }
  }
  /** Tiles that arrived are shown together: at once for a level's first, else every imageryFlushMs. */
  schedule(now) {
    const flushMs = Number.isFinite(this.opts.imageryFlushMs) ? this.opts.imageryFlushMs : TERRAIN_DEFAULTS.imageryFlushMs;
    const flush = () => {
      this.flushTimer = null;if (this.disposed) return;
      this.syncUniforms();this.opts.onUpdate?.();
    };
    if (now || flushMs <= 0) {if (this.flushTimer) {clearTimeout(this.flushTimer);}flush();}
    else this.flushTimer ||= setTimeout(flush, flushMs);
  }
  /** Tiles and clears waiting for upload(). */
  pending() {let n = 0;for (const l of this.levels) n += l.ops.size;return n;}
  /**
   * Copies waiting tiles into the levels' textures (and clears freed slots) with `renderer`
   * (three's WebGLRenderer): every clear, at most `budget` tiles. Each texture's mipmaps are made
   * once, after its last copy. Returns true when tiles are still waiting (draw another frame).
   */
  upload(renderer, budget = CLIPMAP.uploadsPerFrame) {
    if (this.disposed || !renderer?.copyTextureToTexture) return false;
    const T = this.T, a = this.across, pos = this.uploadAt ||= new T.Vector2();
    this.blank ||= new T.DataTexture(new Uint8Array(256 * 256 * 4), 256, 256);
    let left = budget, changed = false;
    for (const l of this.levels) {
      const jobs = [];
      for (const [slot, image] of l.ops) {if (image && left <= 0) continue;if (image) left--;jobs.push([slot, image]);}
      jobs.forEach(([slot, image], i) => {
        l.ops.delete(slot);
        pos.set(slot % a * 256, Math.floor(slot / a) * 256);
        // Mipmaps after the last copy into this texture only.
        l.texture.mipmapsAutoUpdate = i === jobs.length - 1;
        try {
          const src = image ? this.tileTexture(image) : this.blank;
          if (src) renderer.copyTextureToTexture(src, l.texture, null, pos);
        } catch {/* a lost context: the restore starts the clipmap over */}
        if (image) {image.close?.();this.stats.uploads++;} else this.stats.clears++;
        changed = true;
      });
      l.texture.mipmapsAutoUpdate = true;
    }
    if (changed) this.opts.onUploaded?.();
    return this.pending() > 0;
  }
  /** A tile image as a copy source: 256 px as it is, any other size drawn to 256 px first. */
  tileTexture(image) {
    const T = this.T;
    if (image.width === 256 && image.height === 256) return new T.Texture(image);
    const cv = (this.resize ||= makeCanvas(this.opts, 256, 256)), ctx = cv?.getContext?.('2d');
    if (!ctx) return null;
    ctx.clearRect(0, 0, 256, 256);ctx.drawImage(image, 0, 0, 256, 256);
    return new T.Texture(cv);
  }
  /**
   * The imagery zoom drawn at a local point: the finest level with that point's tile drawn that
   * gives at least half the colour there (its faded edge: clipShader's weight), else null (the
   * ground's own texture there).
   */
  zoomAt(x, z) {
    if (!this.origin) return null;
    const [lat, lon] = localToGps(this.origin[0], this.origin[1], x, -z), e = CLIPMAP.edge;
    const fade = t => {const k = Math.max(0, Math.min(1, Math.min(t, 1 - t) / e));return k * k * (3 - 2 * k);};
    for (const l of this.live()) {
      const p = l.plan;if (!p) continue;
      const [px, py] = worldPixel(lat, lon, p.z), u = (px - p.x0) / (p.x1 - p.x0), v = (py - p.y0) / (p.y1 - p.y0);
      if (fade(u) * fade(v) < 0.5) continue;
      if (l.drawn.has(`${Math.floor(px / 256)}/${Math.floor(py / 256)}`)) return p.z;
    }
    return null;
  }
  /**
   * The level that holds a point (local x/z), finest first, as a buildings imagery slot ({plan, xf,
   * texture, attached, wrap: the level's [u, v] offset; its texture's rows run top-down}).
   */
  slotAt(x, z) {
    if (!this.origin) return null;
    const [lat, lon] = localToGps(this.origin[0], this.origin[1], x, -z), a = this.across;
    const l = this.live().find(l => {
      if (!l.plan || !(l.painted || l.drawn.size)) return false;
      const [px, py] = worldPixel(lat, lon, l.plan.z);
      return px > l.plan.x0 && px < l.plan.x1 && py > l.plan.y0 && py < l.plan.y1;
    });
    return l ? {plan: l.plan, xf: planTransform(l.plan, this.origin), texture: l.texture, attached: true,
      wrap: [(((l.plan.tx0 % a) + a) % a) / a, (((l.plan.ty0 % a) + a) % a) / a]} : null;
  }
  /** Adds the clipmap (and an outer blend, outerBlend()) to a ground material. */
  patch(material, outer = null) {return patchGround(this.T, material, {levels: this.count, uniforms: this.uniforms, outer});}
  info() {return this.live().filter(l => l.plan).map(l => ({z: l.plan.z, tiles: l.plan.tiles.length, drawn: l.drawn.size}));}
  clear() {this.key = '';this.configure(this.origin, this.source || {});}
  dispose() {
    this.disposed = true;clearTimeout(this.flushTimer);clearTimeout(this.retryTimer);this.queue = [];
    for (const l of this.levels) {l.texture.dispose();for (const image of l.ops.values()) image?.close?.();}
    this.empty.dispose();this.blank?.dispose();this.levels = [];
  }
}

// ---------------------------------------------------------------- meshes

function farRing(T, heightAt, edgeSquare, centre, material) {
  // The plain ring (no imagery): inner boundary on the square (or the pad for flat ground), around
  // the ground's centre (local [x, z]); rings out to FAR_RADIUS_M.
  const half = edgeSquare / 2, positions = [], index = [], [cx, cz] = Array.isArray(centre) ? centre : [0, 0];
  for (let ring = 0; ring <= FAR_RINGS; ring++) for (let s = 0; s < FAR_SLICES; s++) {
    const a = s / FAR_SLICES * Math.PI * 2, c = Math.cos(a), sn = Math.sin(a);
    const inner = half > 0 ? half / Math.max(Math.abs(c), Math.abs(sn)) : 1;
    const r = ring === 0 ? inner : inner * Math.exp(Math.log(FAR_RADIUS_M / inner) * ring / FAR_RINGS);
    const x = cx + r * c, z = cz + r * sn;
    // Slightly under the grid edge so the seam never shows sky.
    positions.push(x, heightAt(x, z) - (ring === 0 ? 0.5 : 2), z);
  }
  for (let ring = 0; ring < FAR_RINGS; ring++) for (let s = 0; s < FAR_SLICES; s++) {
    const a = ring * FAR_SLICES + s, b = ring * FAR_SLICES + (s + 1) % FAR_SLICES, c = a + FAR_SLICES, d = b + FAR_SLICES;
    index.push(a, b, c, b, d, c);
  }
  const geometry = new T.BufferGeometry();
  geometry.setAttribute('position', new T.Float32BufferAttribute(positions, 3));
  geometry.setIndex(index); geometry.computeVertexNormals();
  const mesh = new T.Mesh(geometry, material);
  mesh.name = 'terrain-far-field'; mesh.userData.referenceGround = true;
  return mesh;
}

/**
 * The far field in two imagery rings out to the horizon (FAR_RADIUS_M), each with its own coarser
 * texture: the middle ring from the ground's square to a square FAR_MID_SCALE times its side, the
 * horizon ring from there to FAR_RADIUS_M. Vertices are placed on the ground's grid frame (east and
 * north of `gps`, the ground's centre) and through gpsToLocal like the DEM grid, so the inner edge
 * meets the grid and the uvs come from the same coordinates. Heights: heightAt (outside the DEM:
 * its edge height following the Earth's curvature). Returns [{mesh, gps (per vertex), side_m}].
 */
export function farRings(T, pad, gps, heightAt, edgeSquare) {
  const midHalf = Math.min(FAR_RADIUS_M / 2, Math.max(edgeSquare * FAR_MID_SCALE, 20000) / 2);
  const parts = [[edgeSquare / 2, midHalf, null, FAR_MID_RINGS, 'terrain-far-mid'], [midHalf, null, FAR_RADIUS_M, FAR_RINGS - FAR_MID_RINGS, 'terrain-far-horizon']];
  return parts.map(([innerHalf, outerHalf, outerRadius, rings, name]) => {
    const positions = [], coords = [], index = [];
    for (let ring = 0; ring <= rings; ring++) for (let s = 0; s < FAR_SLICES; s++) {
      const a = s / FAR_SLICES * Math.PI * 2, c = Math.cos(a), sn = Math.sin(a), edge = Math.max(Math.abs(c), Math.abs(sn));
      // The middle ring's first row tucks a little under the ground's square (a skirt), so the
      // seam never opens onto the sky where the square's edge has relief between ring vertices.
      const tuck = name === 'terrain-far-mid' && innerHalf > 0 ? FAR_SKIRT : 1;
      const inner = innerHalf > 0 ? innerHalf * tuck / edge : 1, outer = outerRadius ?? outerHalf / edge;
      const r = inner * Math.exp(Math.log(outer / inner) * ring / rings);
      const [lat, lon] = localToGps(gps[0], gps[1], r * c, r * sn);
      const p = gpsToLocal([lat, lon, pad[2]], pad) || [r * c, 0, -r * sn];
      positions.push(p[0], heightAt(p[0], p[2]) - (ring === 0 && name === 'terrain-far-mid' ? 3 : 2), p[2]); coords.push([lat, lon]);
    }
    for (let ring = 0; ring < rings; ring++) for (let s = 0; s < FAR_SLICES; s++) {
      const a = ring * FAR_SLICES + s, b = ring * FAR_SLICES + (s + 1) % FAR_SLICES, c = a + FAR_SLICES, d = b + FAR_SLICES;
      index.push(a, c, b, b, c, d);
    }
    const geometry = new T.BufferGeometry();
    geometry.setAttribute('position', new T.Float32BufferAttribute(positions, 3));
    geometry.setIndex(index); geometry.computeVertexNormals();
    const mesh = new T.Mesh(geometry, groundMaterial(T));
    mesh.name = name; mesh.userData.referenceGround = true; mesh.userData.farRadius = outerRadius ?? outerHalf * Math.SQRT2;
    return {mesh, gps: coords, side_m: outerRadius ? 2 * outerRadius : 2 * outerHalf};
  });
}

/** The far rings with their imagery plans (uvs set), added to `group`; returns the layers' plans. */
function addFarRings(T, group, pad, gps, heightAt, edgeSquare, opts, imageryWanted) {
  const rings = farRings(T, pad, gps, heightAt, edgeSquare);
  const plans = rings.map(({mesh, gps: coords, side_m}, i) => {
    group.add(mesh);
    if (!imageryWanted) return null;
    // Coarse imagery, small textures: a few dozen tiles for the whole field of view.
    const plan = imageryPlan(gps[0], gps[1], side_m, {...opts, maxTiles: FAR_TILES[i], maxTextureSize: Math.min(FAR_TEXTURE_PX, opts.maxTextureSize ?? FAR_TEXTURE_PX)});
    mesh.geometry.setAttribute('uv', new T.Float32BufferAttribute(planUv(plan, coords), 2));
    return plan;
  });
  return rings.map((r, i) => ({mesh: r.mesh, plan: plans[i]}));
}

function gridIndices(n, inside) {
  const a = [], b = [];
  for (let r = 0; r < n - 1; r++) for (let c = 0; c < n - 1; c++) {
    const i = r * n + c, quad = [i, i + n, i + 1, i + 1, i + n, i + n + 1];
    (inside(r, c) ? a : b).push(...quad);
  }
  return [a, b];
}

function groundMaterial(T, color = GROUND_COLOR) {
  return new T.MeshLambertMaterial({color, side: T.DoubleSide});
}

function genericGround(T, centre, heightAt) {
  // The plain reference ground: the curved surface at pad altitude (no fabricated terrain).
  const group = new T.Group();group.name = 'terrain-generic';
  group.add(farRing(T, heightAt, 0, centre, new T.MeshBasicMaterial({color: GROUND_COLOR, side: T.DoubleSide})));
  return group;
}

/**
 * The finer heightmap of the near square as a grid stitched onto the coarse one, or null when it
 * is absent or does not cover exactly that square (another centre or extent, or an odd split).
 * Its edge samples take the coarse surface's heights there, so the meshes meet without a crack.
 */
export function nearGrid(origin, doc, hm, nearExtent, aligned, coarse) {
  const near = doc ? decodeHeightmap(doc) : null;
  if (!near || !aligned || near.size < 9) return null;
  if (Math.abs(near.extent_m - nearExtent) > 0.5 || Math.abs(near.lat - hm.lat) > 1e-6 || Math.abs(near.lon - hm.lon) > 1e-6) return null;
  const fine = terrainGrid(origin, near), m = near.size;
  for (let k = 0; k < m; k++) for (const i of [k, (m - 1) * m + k, k * m, k * m + m - 1]) {
    fine.positions[i * 3 + 1] = coarse.sampleGrid(fine.positions[i * 3], fine.positions[i * 3 + 2]).y;
  }
  return {...fine, size: m, zoom: near.zoom};
}

/**
 * The block of the coarse grid a finer heightmap covers: its centre on a grid node (within a
 * quarter cell), its side `cells` coarse cells, inside the grid. Returns {r0, c0} (top-left cell)
 * or null. The station centres each heightmap on the point asked for in its own frame, so a block
 * away from the coarse grid's centre is about a metre off it at its edges; nearBlockGrid snaps it.
 */
export function nearBlockAt(hm, near, cells) {
  if (!hm || !near) return null;
  const n = hm.size, step = hm.extent_m / (n - 1), rad = Math.PI / 180;
  if (Math.abs(near.extent_m - cells * step) > 0.5) return null;
  const east = (near.lon - hm.lon) * rad * EARTH_RADIUS_M * Math.cos(hm.lat * rad), north = (near.lat - hm.lat) * rad * EARTH_RADIUS_M;
  const fc = (east + hm.extent_m / 2) / step, fr = (hm.extent_m / 2 - north) / step;
  if (Math.abs(fc - Math.round(fc)) > 0.25 || Math.abs(fr - Math.round(fr)) > 0.25 || cells % 2) return null;
  const c0 = Math.round(fc) - cells / 2, r0 = Math.round(fr) - cells / 2;
  return c0 >= 0 && r0 >= 0 && c0 + cells <= n - 1 && r0 + cells <= n - 1 ? {r0, c0} : null;
}

/**
 * The finer grid of any block of the coarse one (nearBlockAt), its edge vertices put exactly on
 * the coarse block's edges (positions and heights interpolated along them), so the two meet
 * without a crack wherever the block is. Null when it does not fit a block.
 */
export function nearBlockGrid(origin, doc, hm, coarse, cells) {
  const near = doc ? decodeHeightmap(doc) : null;
  if (!near || near.size < 9) return null;
  const block = nearBlockAt(hm, near, cells);
  if (!block) return null;
  const fine = terrainGrid(origin, near), m = near.size, n = hm.size, P = coarse.positions, F = fine.positions;
  const node = (r, c) => (r * n + c) * 3;
  const along = (k, at) => {
    const s = k * cells / (m - 1), i = Math.min(cells - 1, Math.floor(s)), f = s - i, a = at(i), b = at(i + 1);
    return [0, 1, 2].map(j => P[a + j] * (1 - f) + P[b + j] * f);
  };
  const {r0, c0} = block;
  for (let k = 0; k < m; k++) {
    F.set(along(k, i => node(r0, c0 + i)), k * 3);
    F.set(along(k, i => node(r0 + cells, c0 + i)), ((m - 1) * m + k) * 3);
    F.set(along(k, i => node(r0 + i, c0)), (k * m) * 3);
    F.set(along(k, i => node(r0 + i, c0 + cells)), (k * m + m - 1) * 3);
  }
  return {...fine, size: m, zoom: near.zoom, block, lat: near.lat, lon: near.lon};
}

// ---------------------------------------------------------------- loader

function result(T, group, heightAt, source, attribution, state) {
  return {group, heightAt, source, attribution, ready: state.ready || Promise.resolve(), probeTimedOut: !!state.probeTimedOut, imagery: state.imagery || [],
    /** The imagery drawn so far ({plan, canvas}): what the next ground starts from (opts.previousImagery). */
    hasImageryAt(zoom, lat, lon) {
      const [px, py] = worldPixel(lat, lon, zoom);
      const tile = Math.floor(px / 256) + "/" + Math.floor(py / 256);
      return (state.layers || []).some(layer => layer.attached && layer.plan.z === zoom && layer.paintedTiles.has(tile));
    },
    imagerySources: () => (state.layers || []).filter(l => l.drawn > 0 || l.prefilled).map(l => ({plan: l.plan, canvas: l.canvas})),
    dispose() {
    state.disposed = true;state.unlisten?.();
    for (const slot of state.imagery || []) {slot.attached = false; slot.texture = null;}
    group.traverse(o => {o.geometry?.dispose?.(); const m = o.material; for (const x of Array.isArray(m) ? m : m ? [m] : []) x.dispose?.();});
    for (const t of state.textures) t.dispose();
    group.removeFromParent?.();
  }};
}

/** Local [x, z] of the ground's centre ([lat, lon]; the origin when absent). */
export function centreLocal(origin, centre) {
  if (!Array.isArray(centre) || !Number.isFinite(centre[0]) || !Number.isFinite(centre[1])) return [0, 0];
  const l = gpsToLocal([centre[0], centre[1], origin[2]], origin);
  return l ? [l[0], l[2]] : [0, 0];
}

/**
 * The plain reference ground at once (synchronous), shown while loadTerrain builds the real
 * ground: the scene never shows only sky. `placeholder` marks it.
 */
export function placeholderTerrain(T, origin, centre) {
  const valid = Array.isArray(origin) && origin.length >= 3 && origin.slice(0, 3).every(Number.isFinite);
  const pad = valid ? origin : [0, 0, 0], heightAt = flatHeightAt(pad), state = {disposed: false, textures: []};
  try {return {...result(T, genericGround(T, centreLocal(pad, centre), heightAt), heightAt, 'pending', '', state), placeholder: true};}
  catch {return {group: null, heightAt, source: 'pending', attribution: '', ready: Promise.resolve(), placeholder: true, dispose() {}};}
}

/**
 * origin: [lat, lon, alt_msl_m] of the scene origin (the pad).
 * opts.centre: [lat, lon] the ground is built around (the view's centre; default the origin): the
 * DEM grid's own centre wins when there is one.
 * opts: {extent_m, fetchJson(path), fetchImage(path), fetchTile?(z, x, y), bundle?: {heightmap, tiles: {"z/x/y": Blob|bytes|image}, offline?},
 *        maxTriangles?, maxTextureSize?, maxTiles?, maxImageryZoom?, imagery?: false, createCanvas?, onUpdate?}
 * Returns {group, heightAt(x, z), source: 'dem' | 'flat-imagery' | 'generic', attribution, ready, dispose()}.
 */
export async function loadTerrain(T, origin, opts = {}) {
  const state = {disposed: false, textures: []};
  // opts.signal (AbortSignal): the view went away; its tile loads stop (the caller disposes the result).
  const abort = () => {state.disposed = true;};
  if (opts.signal?.aborted) abort();
  else if (opts.signal?.addEventListener) {opts.signal.addEventListener('abort', abort, {once: true});state.unlisten = () => opts.signal.removeEventListener('abort', abort);}
  const valid = Array.isArray(origin) && origin.length >= 3 && origin.slice(0, 3).every(Number.isFinite);
  const pad = valid ? origin : [0, 0, 0];
  const fallbackHeight = flatHeightAt(pad);
  const centre = Array.isArray(opts.centre) && Number.isFinite(opts.centre[0]) && Number.isFinite(opts.centre[1]) ? [opts.centre[0], opts.centre[1]] : [pad[0], pad[1]];
  const centreAt = centreLocal(pad, centre);
  try {
    if (!valid || !T?.Group) throw Error('invalid origin');
    const extent = Math.max(500, Math.min(60000, Number(opts.extent_m) || TERRAIN_DEFAULTS.extent_m));
    const size = gridSizeFor(opts.maxTriangles, opts.gridSize);
    let hm = null;
    if (opts.bundle?.heightmap) hm = decodeHeightmap(opts.bundle.heightmap);
    if (!hm && opts.fetchJson && !opts.bundle?.offline) {
      try {
        hm = decodeHeightmap(await opts.fetchJson(`/api/terrain/heightmap?lat=${centre[0]}&lon=${centre[1]}&extent_m=${extent}&size=${size}`));
      } catch {hm = null;}
    }
    const imageryWanted = opts.imagery !== false && !!(opts.fetchImage || opts.fetchTile || opts.fetchTileBytes || opts.bundle?.tiles);
    const group = new T.Group();group.name = 'terrain';
    if (hm) {
      const grid = terrainGrid(pad, hm), n = hm.size;
      const position = new T.Float32BufferAttribute(grid.positions, 3);
      // A quarter of the side: the finer DEM's block (and, without a clipmap, the near imagery's).
      const nearCells = Math.max(2, Math.round((n - 1) / 4)), lo = Math.floor((n - 1 - nearCells) / 2);
      const nearExtent = hm.extent_m * nearCells / (n - 1);
      // With a clipmap the finer DEM may be any block (the one under the camera: map-3d.js
      // wantedNearCentre) and the clipmap gives the detail; without, the centre block and the
      // near texture, as the 3D replay's bundle has them.
      const clip = imageryWanted ? opts.clipmap || null : null;
      let fine = clip ? nearBlockGrid(pad, opts.bundle?.nearHeightmap, hm, grid, nearCells) : nearGrid(pad, opts.bundle?.nearHeightmap, hm, nearExtent, (n - 1 - nearCells) % 2 === 0, grid);
      if (fine && !fine.block) fine.block = {r0: lo, c0: lo};
      const blockOf = f => f?.block || {r0: lo, c0: lo};
      const inBlock = b => (r, c) => r >= b.r0 && r < b.r0 + nearCells && c >= b.c0 && c < b.c0 + nearCells;
      const outer = gridIndices(n, inBlock(blockOf(fine)))[1];
      const nearPlan = imageryWanted && !clip ? imageryPlan(hm.lat, hm.lon, nearExtent, {...opts, maxTiles: opts.nearMaxTiles ?? opts.maxTiles ?? TERRAIN_DEFAULTS.nearMaxTiles}) : null;
      const plans = [nearPlan, imageryWanted ? imageryPlan(hm.lat, hm.lon, hm.extent_m, opts) : null];
      // Each ground texture fades into the next coarser one over its outer band (outerBlend): the
      // near texture's (without a clipmap), the square's and the middle ring's.
      const blends = imageryWanted ? [clip ? null : outerBlend(T), outerBlend(T), outerBlend(T)] : [];
      state.textures.push(...blends.filter(Boolean).map(b => b.empty));
      // With a clipmap the near block is drawn with the square's own texture under the clipmap's.
      const shared = clip ? clip.patch(groundMaterial(T, 0x5f7356), blends[1]) : null;
      const nearGeometry = (f, plan) => {
        const g = new T.BufferGeometry();
        if (f) {
          g.setAttribute('position', new T.Float32BufferAttribute(f.positions, 3)); g.setIndex(gridIndices(f.size, () => true)[0]);
          if (plan) g.setAttribute('uv', new T.Float32BufferAttribute(planUv(plan, f.gps), 2));
        } else {
          g.setAttribute('position', position); g.setIndex(gridIndices(n, inBlock(blockOf(null)))[0]);
          if (plan) g.setAttribute('uv', new T.Float32BufferAttribute(planUv(plan, grid.gps), 2));
        }
        g.computeVertexNormals();
        return g;
      };
      const coarseUv = plans[1] ? new T.Float32BufferAttribute(planUv(plans[1], grid.gps), 2) : null;
      const meshes = [['terrain-near', plans[0] || (clip ? plans[1] : null)], ['terrain-far', plans[1]]].map(([name, plan]) => {
        let g;
        if (name === 'terrain-near') g = nearGeometry(fine, plan);
        else {g = new T.BufferGeometry();g.setAttribute('position', position);g.setIndex(outer);if (coarseUv) g.setAttribute('uv', coarseUv);g.computeVertexNormals();}
        const blend = blends[name === 'terrain-near' ? 0 : 1], material = shared || (blend ? patchGround(T, groundMaterial(T, 0x5f7356), {outer: blend}) : groundMaterial(T, 0x5f7356));
        const mesh = new T.Mesh(g, material);mesh.name = name;mesh.userData.terrain = true;mesh.userData.imageryZoom = plan?.z;
        group.add(mesh); return [mesh, plan];
      });
      const far = addFarRings(T, group, pad, [hm.lat, hm.lon], grid.heightAt, hm.extent_m, opts, imageryWanted);
      // The middle ring is under the camera too when it is out past the square.
      if (clip) clip.patch(far[0].mesh.material, blends[2]);else if (blends[2]) patchGround(T, far[0].mesh.material, {outer: blends[2]});
      // The horizon ring takes its tone too.
      if (imageryWanted) patchGround(T, far[1].mesh.material);
      const nearInfo = f => f ? {gridSize: f.size, extent_m: nearExtent, spacing_m: nearExtent / (f.size - 1), zoom: f.zoom, block: [f.block.r0, f.block.c0], centre: [f.lat ?? hm.lat, f.lon ?? hm.lon]} : null;
      const fineTriangles = f => f ? (f.size - 1) ** 2 * 2 - nearCells * nearCells * 2 : 0;
      group.userData = {triangles: (n - 1) * (n - 1) * 2 + fineTriangles(fine) + FAR_RINGS * FAR_SLICES * 2, gridSize: n, extent_m: hm.extent_m, zoom: hm.zoom,
        near: nearInfo(fine), nearCells, clipmap: !!clip,
        imageryZooms: plans.filter(Boolean).map(p => p.z), textureSizes: plans.filter(Boolean).map(p => [p.width, p.height]),
        farRadius_m: FAR_RADIUS_M, farImageryZooms: far.map(f => f.plan?.z).filter(Number.isFinite)};
      for (const f of far) f.mesh.userData.imageryZoom = f.plan?.z;
      state.imagery = plans.map(plan => plan ? {plan, xf: planTransform(plan, pad), texture: null, attached: false} : null).filter(Boolean);
      const layers = imageryWanted ? [clip ? null : imageryLayer(T, plans[0], meshes[0][0].material, opts, state, state.imagery.find(s => s.plan === plans[0])),
        plans[1] ? imageryLayer(T, plans[1], meshes[1][0].material, opts, state, state.imagery.find(s => s.plan === plans[1])) : null,
        ...far.map(f => f.plan ? imageryLayer(T, f.plan, f.mesh.material, opts, state, null) : null)] : [];
      state.layers = layers.filter(Boolean);
      // One tone across the textures (the square's), each fading into the next (TONE, linkGround).
      const link = imageryWanted ? linkGround(layers.map((layer, i) => ({layer, blend: blends[i] || null})), layers[1], pad, opts) : null;
      state.onShow = () => link?.sync();
      // The clipmap's levels match this ground once it paints (a ground built and dropped never does).
      state.ready = imageryWanted ? paintLayers(layers, opts, state, opts.previousImagery, () => {if (link.sync()) {clip?.setTone(link.sources);opts.onUpdate?.();}}) : Promise.resolve([]);
      const attribution = [hm.attribution, imageryWanted ? (opts.imageryAttribution || IMAGERY_ATTRIBUTION) : null].filter(Boolean).join(' · ');
      const heightAt = (x, z) => {if (fine) {const s = fine.sampleGrid(x, z); if (s.inside) return s.y;} return grid.heightAt(x, z);};
      const out = result(T, group, heightAt, 'dem', attribution, state);
      /**
       * Moves the finer DEM to the block a new near heightmap covers (with a clipmap only): the
       * near mesh is rebuilt, the coarse mesh's hole follows. Returns whether it was used.
       */
      out.setNear = doc => {
        if (!clip || state.disposed) return false;
        const next = nearBlockGrid(pad, doc, hm, grid, nearCells);
        if (!next) return false;
        const [nearMesh] = meshes[0], [farMesh] = meshes[1];
        const old = nearMesh.geometry;nearMesh.geometry = nearGeometry(next, plans[1]);old.dispose();
        farMesh.geometry.setIndex(gridIndices(n, inBlock(next.block))[1]);farMesh.geometry.computeVertexNormals();
        fine = next;group.userData.near = nearInfo(next);group.userData.triangles = (n - 1) * (n - 1) * 2 + fineTriangles(next) + FAR_RINGS * FAR_SLICES * 2;
        opts.onUpdate?.();
        return true;
      };
      /**
       * The near block around a point (local x/z), snapped to `snapCells`: {block: [r0, c0], at: the
       * point's [row, col] in cells, gps: the block centre's [lat, lon] on the station's grid frame}.
       */
      out.nearCentreFor = (x, z, snapCells = 8) => {
        const fc = (x - grid.centre[0] + hm.extent_m / 2) / grid.step, fr = (z - grid.centre[2] + hm.extent_m / 2) / grid.step;
        const snap = v => Math.max(0, Math.min(n - 1 - nearCells, Math.round((v - nearCells / 2) / snapCells) * snapCells));
        const c0 = snap(fc), r0 = snap(fr), east = -hm.extent_m / 2 + (c0 + nearCells / 2) * grid.step, north = hm.extent_m / 2 - (r0 + nearCells / 2) * grid.step;
        return {block: [r0, c0], at: [fr, fc], gps: localToGps(hm.lat, hm.lon, east, north).map(v => Math.round(v * 1e6) / 1e6)};
      };
      return out;
    }
    if (imageryWanted) {
      // No DEM: flat ground at pad altitude with the imagery, if any tile loads. The probe waits
      // at most probeTimeoutMs: a tile queue that is busy (the 2D map's pre-cache) or a request
      // that never answers must not keep the ground out of the scene. On a timeout the flat
      // ground goes up anyway and the imagery is drawn into it if its tiles arrive later.
      const flatExtent = Math.min(extent, 8000), plan = imageryPlan(centre[0], centre[1], flatExtent, opts);
      const timeoutMs = Number.isFinite(opts.probeTimeoutMs) ? opts.probeTimeoutMs : TERRAIN_DEFAULTS.probeTimeoutMs;
      let timer = null;
      const probe = await Promise.race([tileLoader(opts)(...plan.tiles[0]).catch(() => null), new Promise(r => {timer = setTimeout(() => r(PROBE_TIMEOUT), timeoutMs);})]);
      clearTimeout(timer);
      if (probe === PROBE_TIMEOUT) state.probeTimedOut = true;
      if (probe && makeCanvas(opts, 1, 1)) {
        probe.close?.();
        const n = 33, step = flatExtent / (n - 1), positions = new Float32Array(n * n * 3), coords = [];
        for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) {
          const east = -flatExtent / 2 + c * step, north = flatExtent / 2 - r * step, i = r * n + c;
          const x = centreAt[0] + east, z = centreAt[1] - north;
          positions.set([x, fallbackHeight(x, z), z], i * 3); coords.push(localToGps(centre[0], centre[1], east, north));
        }
        const g = new T.BufferGeometry();
        g.setAttribute('position', new T.Float32BufferAttribute(positions, 3)); g.setIndex(gridIndices(n, () => true)[0]);
        g.setAttribute('uv', new T.Float32BufferAttribute(planUv(plan, coords), 2)); g.computeVertexNormals();
        const mesh = new T.Mesh(g, groundMaterial(T, 0x5f7356));mesh.name = 'terrain-flat';mesh.userData.terrain = true;mesh.userData.imageryZoom = plan.z;group.add(mesh);
        const far = addFarRings(T, group, pad, centre, fallbackHeight, flatExtent, opts, true);
        for (const f of far) f.mesh.userData.imageryZoom = f.plan?.z;
        const blends = [outerBlend(T), outerBlend(T)];state.textures.push(...blends.map(b => b.empty));
        if (opts.clipmap) {opts.clipmap.patch(mesh.material, blends[0]);opts.clipmap.patch(far[0].mesh.material, blends[1]);}
        else {patchGround(T, mesh.material, {outer: blends[0]});patchGround(T, far[0].mesh.material, {outer: blends[1]});}
        patchGround(T, far[1].mesh.material);
        group.userData = {triangles: (n - 1) * (n - 1) * 2 + FAR_RINGS * FAR_SLICES * 2, imageryZooms: [plan.z], textureSizes: [[plan.width, plan.height]],
          farRadius_m: FAR_RADIUS_M, farImageryZooms: far.map(f => f.plan?.z).filter(Number.isFinite)};
        state.imagery = [{plan, xf: planTransform(plan, pad), texture: null, attached: false}];
        const layers = [imageryLayer(T, plan, mesh.material, opts, state, state.imagery[0]), ...far.map(f => imageryLayer(T, f.plan, f.mesh.material, opts, state, null))];
        state.layers = layers.filter(Boolean);
        const link = linkGround(layers.map((layer, i) => ({layer, blend: blends[i] || null})), layers[0], pad, opts);
        state.onShow = () => link.sync();
        state.ready = paintLayers(layers, opts, state, opts.previousImagery, () => {if (link.sync()) {opts.clipmap?.setTone(link.sources);opts.onUpdate?.();}});
        return result(T, group, fallbackHeight, 'flat-imagery', opts.imageryAttribution || IMAGERY_ATTRIBUTION, state);
      }
    }
    return result(T, genericGround(T, centreAt, fallbackHeight), fallbackHeight, 'generic', '', state);
  } catch {
    try {return result(T, genericGround(T, centreAt, fallbackHeight), fallbackHeight, 'generic', '', state);}
    catch {state.unlisten?.();return {group: null, heightAt: fallbackHeight, source: 'generic', attribution: '', ready: Promise.resolve(), dispose() {}};}
  }
}

// ---- marker altitudes: every height into the terrain's datum
//
// The station's DEM (Terrarium: SRTM, USGS 3DEP and others) gives orthometric heights, metres above
// the EGM96 geoid ("mean sea level"). Position sources differ:
//   - iOS / macOS CoreLocation `altitude`: mean sea level (Apple applies its geoid).
//   - Android `Location.getAltitude()` and the browser's Geolocation `coords.altitude`: height above
//     the WGS84 ellipsoid (W3C Geolocation; Android's documentation).
//   - The station's GPS fixes (`GET /api/antenna/status`): `altitude_reference` says which.
// Ellipsoid heights become orthometric with H = h - N, N the EGM96 geoid height here (about -36 m
// around Buffalo, -25 m in west Texas). N comes from the 1-degree EGM96 grid at the end of this file (its
// accuracy is in scripts/build_geoid_grid.py: 0.45 m RMS, under 2 m for 99 % of the Earth), well
// inside a phone GPS's 5-15 m vertical error. An unknown reference is taken as mean sea level.

let geoidCache = null;
function geoidGrid() {
  if (geoidCache) return geoidCache;
  const text = EGM96_1DEG_BASE64;
  const raw = typeof atob === 'function' ? Uint8Array.from(atob(text), c => c.charCodeAt(0)) : new Uint8Array(Buffer.from(text, 'base64'));
  geoidCache = new Int8Array(raw.buffer, raw.byteOffset, raw.byteLength);
  return geoidCache;
}

/** EGM96 geoid height N (metres above the WGS84 ellipsoid) at a point; bilinear on the 1-degree grid. */
export function geoidUndulation(lat, lon) {
  if (!Number.isFinite(lat) || !Number.isFinite(lon)) return 0;
  const g = geoidGrid(), fy = Math.max(0, Math.min(180, 90 - lat)), fx = (((lon + 180) % 360) + 360) % 360;
  const r0 = Math.min(179, Math.floor(fy)), c0 = Math.floor(fx) % 360, c1 = (c0 + 1) % 360, ty = fy - r0, tx = fx - Math.floor(fx);
  const at = (r, c) => g[r * 360 + c];
  return (at(r0, c0) * (1 - tx) + at(r0, c1) * tx) * (1 - ty) + (at(r0 + 1, c0) * (1 - tx) + at(r0 + 1, c1) * tx) * ty;
}

const ELLIPSOID = new Set(['ellipsoid', 'wgs84', 'hae']);
/** A height in the terrain's datum (orthometric, EGM96); null when there is none. */
export function orthometricHeight(altitude, reference, lat, lon) {
  const h = Number(altitude);
  if (altitude == null || altitude === '' || !Number.isFinite(h) || h < -1000 || h > 100000) return null;
  return ELLIPSOID.has(String(reference || '').toLowerCase()) ? h - geoidUndulation(lat, lon) : h;
}

/**
 * Where a marker stands: at its own height when it has one and that is above the ground, else on
 * the ground. ground = terrain height there (the same frame as `height`). Returns
 * {height, aboveGround (metres, 0 on the ground), clamped (true without an altitude)}.
 * Within minAbove of the ground (default 10 m: a phone GPS's vertical error, plus the DEM cell's
 * averaging) or under it, a marker is on the ground: noise draws no drop line.
 */
export const ON_GROUND_WITHIN_M = 10;
export function markerHeight(height, ground, minAbove = ON_GROUND_WITHIN_M) {
  if (height == null || !Number.isFinite(height)) return {height: ground, aboveGround: 0, clamped: true};
  const above = height - ground;
  return above > minAbove ? {height, aboveGround: above, clamped: false} : {height: ground, aboveGround: 0, clamped: false};
}

/** "12 m above ground" style label suffix (empty on the ground). */
export function aboveGroundText(metres) {
  if (!(metres > 0)) return '';
  return metres >= 1000 ? `${(metres / 1000).toFixed(metres >= 10000 ? 0 : 1)} km above ground` : `${Math.round(metres)} m above ground`;
}

// ---- EGM96 geoid heights (metres, int8) on a 1-degree grid: 181 rows from 90N to 90S, 360 columns
// from 180W eastward. Generated by scripts/build_geoid_grid.py from NGA's EGM96 15-minute grid
// (public domain); see that script for the accuracy. (Kept in this module: the station serves a
// fixed set of 3D modules, and the datum is the terrain's.)
// BEGIN EGM96 GRID
const EGM96_1DEG_BASE64 =
  'Dg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4O' +
  'Dg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4O' +
  'Dg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4O' +
  'Dg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4O' +
  'DQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODw8PDw8PDw8PDw8PDw8P' +
  'Dw8PDw8PDxAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEA8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8P' +
  'Dw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg4ODg0N' +
  'DQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0N' +
  'CwsLCwsLCwsLCwsLCwsLCwsLCwsLDAwMDAwMDAwMDAwMDAwMDAwMDAwMDA0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ4ODg4ODg4ODg4ODg4ODg4ODg8PDw8PDw8QEBAQ' +
  'EBAQEBARERERERERERERERESEhISEhISEhMTExMTExMTExMTExISEhISEhISEhIREREREREREREREhISEhISEhISEhISEhISEhISEhISEhISEhISEhISEhIS' +
  'EhISEhISEhISEhERERERERERERERERERERERERERERERERERERERERERERAQEBAQEBAQEBAQEBAQEA8PDw8PDw8PDw8PDw8PDw8ODg4ODg4ODg4ODg4ODg4O' +
  'DQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDAwMDAwMDAsLCwsLCwsLCwsLDAwMDA0NDQ0ODg4ODw8PDw8PDw4ODg4NDQ0NDAwMCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsL' +
  'CgoKCgsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwsLCwwMDAwMDAwMDA0NDQ0NDQ0NDQ0NDQ0ODg4ODg4ODw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PDw8PEBAQ' +
  'EBAQEBAQEBARERERERERERISEhISEhMTExMUFBQUFBQVFRUVFRQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQU' +
  'FBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUExMTExMTExMTExISEhISEhEREREREREREREREREREREQEBAQEA8PDw8PDw4ODg4ODg4ODg4O' +
  'Dg0NDQ0NDQ0NDQwMDAwMDAwMDAwMDAwMDAwMCwsLCwsKCgoKCgoKCgoLCwsMDA0NDQ0NDQ0NDQwMCwsKCgkJCQkICAgJCQkJCQkJCgoKCgoKCgoKCgoKCgoK' +
  'CQkJCQkJCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgsLCwsLDAwMDAwMDQ0NDQ0NDQ0ODg4ODg4ODg4ODg4ODg4ODw8PDw8PDw8PDw8PDw8QEBAQEBAQEBAQ' +
  'EBAQEBAQEBERERERERISEhISEhMTExMUFBQVFRYWFhcXFxcWFhYVFRUVFBQUFBUVFRUVFRUVFRUWFhYWFhYWFhYWFhYWFhYWFxcXFxcXFxcWFhYWFhYWFhcX' +
  'FxcXFxcXFhYWFhYXFxcXFxcXFxcXFxcXFhYWFhYWFhUVFRUVFRUUFBQUFBQUFBMTExMTExISEhISEhIRERERERERERERERAQEBAQEA8PDw8PDw8PDg4ODg4O' +
  'Dg4NDQ0NDQ0NDQ0NDAwMDAwLCwsLCwsLCwsLCwsKCgoKCgoKCQkJCQkJCQkJCgoLCwsLCwsLCwoJCQgICAgHBwcHBwcHBwcHBwcHBwcHCAgICAkJCQkJCQkJ' +
  'CAgICAgJCQkJCQkJCQkJCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgsLCwsLCwsLCwsLCwwMDAwMDAwMDQ0NDQ0NDQ4ODg4ODg4ODg8PDw8PDw8QEBAQEBAQ' +
  'EBAQEBARERERERISEhISExMTExQUFBQVFRUVFRUWFhYWFhYWFhUVFRUVFRUVFRUVFhYWFhcXFxgYGBgYGBgZGRkZGRoaGhoaGhoaGhoZGRkZGRkYGBkZGRkZ' +
  'GRkZGRkZGRkZGRkZGRkZGRkZGBgYGBgYGBgYGBcXFxcWFhYVFRUVFBQUFBQUExMTExISEhISEREREREQEBAQEA8PDw8PDg4ODg4ODg4NDQ0NDQ0NDQ0NDQwM' +
  'DAwMDAwMDAwMDAwMDAwLCwsLCwsLCwsKCgoKCQkJCQkJCQkJCQkICAgIBwcHBwcICAkJCQoKCQkJCAgHBwcHBwcHBwYGBgYGBgYGBgYGBwcHBwcHBwcHBwgI' +
  'BgYGBwcHBwcHBwcHBwcICAgICAgICAgICAgICAgICAgICAgJCQkJCQkICAgICAgICAgJCQkJCQkJCQkJCgoKCgoLCwsLCwwMDAwMDQ0NDQ0NDQ4ODg4ODg8P' +
  'Dw8PDw8QEBAQEREREhITExMTFBQUFBQVFRUVFhYWFhYXFxcYGBgYGBkZGRkZGRkZGRkZGRkaGhoaGxsbGxsbGxsbGxsbGxoaGhoaGhsbGxsbGxsbGxsbGxsb' +
  'GxsbGxsbGhoaGhoaGhoZGRkZGRkZGBgYGBgYFxcXFxcWFhYWFRUVFRQUFBMTExMSEhISEREREBAQEA8PDw8ODg4ODg0NDQ0NDAwMDAsLCwsLCgoKCgoKCgoK' +
  'CgoKCgoKCgkJCQkJCQkKCgoKCQkJCQkJCgoKCgoJCQgIBwcHBwcHBwcHBgYGBgYGBgcHCAgJCQgICAgHBwcHBwcGBgYFBQUFBQUFBQUFBQUFBQUFBgYGBgYG' +
  'BQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBgYGBgYGBgYGBgYFBQUFBQUFBQUFBQUGBgYGBgYGBgcHBwcHBwcHBwcICAgICAkJCQkJCQoKCwsMDAwNDQ4O' +
  'Dw8PEBAQEREREhISEhISEhMTExQUFBQUFBQUFBQUFBQUFBQVFRUVFRYWFhcXGBgZGRoaGxwcHR0dHh4eHh4eHh4dHR0cHBwcHBwcHBsbGxscHBwdHR0dHR0d' +
  'HBwcHBwcHBwbGxsbGxsbGxsbGhoaGRkZGRgYGBcXFxYWFhUVFRUUFBMTExISEhIRERAQEBAQEBAQDw8PDw8PDg4NDQwMDAsLCwsLCgoKCgkJCAgIBwcHBwcH' +
  'BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwgHBwcGBgYFBQUFBQUFBQUFBAQEBQUGBwcICAcGBgUEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBQUF' +
  'BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEAwMDAwMDAwMDAwMDAwMDAwMDAwMDBAQEBAQEBAQEBAQEBAQEBAQEBQUFBQYGBgcICAkKCgsLCwsLDAwN' +
  'DQ0ODg4PEBEREhITExQVFRUVFRQUExMTExIRERAQEBAQERESEhITExMUFBUWGBkaGx0dHh8fHyAgICAgIB8fHh4dHRwbGxsbGxwdHh8fICAfHx4eHR0dHR4f' +
  'Hx8fHx8fHx8fICAfHx8eHh0cHBsbGhoaGhkYGBcXFhYWFhUVFRQUFBQUFBQUFBQTExISERERERERERAQEBAPDg0MDAsLCwsLCwoKCgoJCQkICAgICAgIBwcI' +
  'CAgICAcGBgUFBQUFBQUEBAQEBAQEBAQEBAQEBAQEBAQEBAMDAwMDAwMDAwMDAwMDAwQFBQUFBQQDAwMDAwMDAwICAgICAgMDAwMDAwMDAwMDAwMEBAQEBAQE' +
  'BAQEBAQEAwMDAwMDAwMDAwMDAgICAgICAgICAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQAAAAAAAAAAAQEBAQICAwMEBAUFBgYGBgYGBgYGBgcICAkKCgsL' +
  'CwsLDA0ODxAQERAQEBEREhMTExIRDw4MDAsMDA4PEBITFBUVFhcXGBkZGhscHR0eHyAhIiIjIyIiIiMjIyMjIiEgICAfHx8fHx8fHx8fHyAgISEhIB8fHx8g' +
  'ICEhICAgICAgICAfHx8fHx8fHh4eHR0cHBwcGxsaGhkZGBgXFxYVFRQUExMSEhISEREQEBAPDw8ODg4ODQ0MDAsKCgkJCAgHBwcHBwcHBwYGBgYFBQQEBAQE' +
  'BAQEBQUFBQUFBQUFBQQEAwICAQEBAQEBAQEBAgIBAQEBAgICAgICAQEBAQEBAQECAgMDAwMDAwICAgICAgICAgICAgICAgEBAQICAgICAgIDAwMDAwMDBAQE' +
  'BAQEBAQEAwMDAwMDAwMCAgEBAQEBAAAAAAAAAAAAAAAAAAD///////7+/v7+/v7+/f39/f39/v7+/v7//wABAgIDBAQFBQQEAwMCAgICAgMDBAUFBggJCgsL' +
  'CwoJCAgICQoMDQ8PDw8ODQwKCQgHBwgJCgsNDg8REhQVFhcYGRobGxwcHR4eHyAgISEiIiMjJCUlJSUlJCQjIiEhICAgICAgIB8fHx8gICAgISIiIyIiIiIi' +
  'IiIiIyMjIyMjIyMjIyMiISEgHx4eHR0dHBsbGhkZGBgXFxYWFRQUExISEREQEBAPDg4NDQwMCwsLCwsKCQkICAcHBgYFBQQEBAQEBAQEAwMCAgIBAQEBAQEB' +
  'AgICAgICAgICAgIDAwICAgIBAAAA/////////////wAAAAAAAAD//////////////wAAAQICAgICAgMDAwMDAgICAQEBAQEAAAAAAQEBAQICAgICAgIDAwQE' +
  'AwMEBAQDAwMDAwICAgMDAwMDAgICAQD////+/v7+/v7+/v39/f39/Pz8/Pz8/Pz8/Pz8/Pz8/Pz8/f3+//8AAAEBAAD/////////AAABAQEAAQEBAgIDBAUG' +
  'BgYFBQUFBggJCgsLCwoICAcHBwgJCwwODxESFBUWFxgZGhobGxwcHR0eHh8gICEhIiIjIyMjJCQkJSUlJCMiISAfHh0dHBwdHR4eHh4fHyAhIiMkJSUkJCMk' +
  'JCUlJSUmJicnJiYlJSQjIyMiISAeHRwcGxoZGBgXFhYVFBQTEhIRERAPDw4ODg0NDAsLCgoJCQgICAcHBgYGBQUEAwMDAgICAQEBAQEBAQEAAAAAAAAA////' +
  '//////////7+/v//AAAAAQEBAQEA//79/f39/v7+/v7+/v39/f7+/v7+/v///////wECAwMDAwMDAwMDAgIDAwMDAwQEAwMCAgICAQEAAAAAAQEBAQICAwMD' +
  'AwMCAgICAgICAgMDBAQEBAMDAgIBAAAAAAD//v39/f39/fz8/Pv7+/v7+vr6+vr6+vv7+/z8/f39/f39/f39/f39/f39/fz8+/z8/Pz8/Pz8/P3+////////' +
  '/wABAgQFBggJCgoKCgkJCQkKDA4QERITFBYXGBkaGhscHB0dHh4eHh8fHyAgISEhIiIiIyMkJSUmJicnJyYlJCMiIB8eHR4eHx8fHx8hIyQkJCUmJygnJyYm' +
  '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' +
  '+vr6+vv7/Pz8/P39/f39/f39/fz8+/r5+fj39vX08/Lx8O/u7ezr6ujn5ubl5eTk5OXm5ebl5eXp6uzs7e/w8fHy8/X39/n09fLx8fHv7Orp6Ofn5eXk5OHh' +
  '3tzb29zd3Nvb29vc3d7e4OLi5OXm5ufo6err7O7v8fP2+fz+AwYKDhETFRcaHB4gIiUnKiwuMTM1Nzk8PT9BQUFBQEA/Pj07Ozs7OTc4NjUzMC4uLS0sLzAv' +
  'LzEzNTUzNDUtKicpKyssLi4uLi0sKysqJiUiICEgHx0bGhoWEhAODQ0NCwgEAf78+vf19PLw7uzq6Obk4+Lg393b2trZ19bV1NTT0dDOz9PY1MzIxsG+vb/D' +
  'xcfHx8jLy83Pz8/P0dHS1NbY297g4+bq7vH0+Pv+AAIEBggLDhASFBcYFxgZHR4aGhscHRwcGxoaGhwYDgH8AwoMCwoIBgUDAgD+/fz7+fb99vf49/n4+fn5' +
  '+Pj4+fn6+vr6+vv7+/v7+/v6+vr5+fj39/b19PPy8fDv7u3s6+rp6Ofm5eTk4+Pj4+Pj5OTk4+Tp6uvt7u7v7/Hz9fX19/j28/bx8fPv7Onn5+bm5eTj4+Hf' +
  '3Nvc3N7e3N3c3Nvb29ze4ePj5OXl5ujo6enp6+3u8fP09ff5/QMIDBAREhQXGRweISMmKCwuMDM1Nzk7PT9AQEBAPz8/PTw6Ojo4Nzc1Mi8vMzMxMDIuLzEx' +
  'MTEzNDMyMzQxLi4tKikqKywuLy4tLCsoKCclJCMhIB0ZFhQREQ8NEBUUEg4HAv77+ff19PPx8O7s6efl4+Lg3tzb2tna2dfW1NTT09LR0c/Pzc3MzMjDvsDE' +
  'w8TGxcTCxsjKy8zNz9HS1NbY293g5Ofq7vL2+vz+AAIEBwkNEBMUFhkZGBkZGxsaGxweHx8gHx8fHhMC/QIJCwwLCggGBAMCAP/9/Pv7+PX49fb39/b39/f4' +
  '9vb39/f3+Pj5+fn5+fn5+fj4+Pj39/b19fT08/Lw7+7t7Ovq6uno5+bl5OPi4uLi4eLi4uPj4+Po6evs7e7u8PDx8vP09fb28vTy8fHu7evo5uXm5ePj4uHg' +
  '3t3d3d7e3t3c3Nvc3d3e4ODj5OXl5ebo5+nq6uvr7Ozu8vb4+f4ECg0QERMUFxodHyIlKCstLzI0Njg7PT4+Pj4+Pj49PDo6Ojk4NTM0NzU2Nzk4ODc2MzIz' +
  'NDQzMjIxMC4uLzExMC8rKysrKywuLSwsKikoJiQfHRwaFxUUExQSDxEWFxYRDAX/+vj39vTy7+3s6efl5OPg4N7b2dfW1tjX19bU1dbX1tTR0tDPzdDPy8K/' +
  'wcDAwsfHxMfIycvMzs/S1NXY2t7h5Ofq7vP4/P7/AQMFCAsPExUWGBkZGhobGhobHB0gIR4fHBwVCwMGDA8ODgwLCQcFAwEA/v37+/r5+PX49vX39vX19vb2' +
  '9fX19fX29vf39/f39/j49/f29vb29fX08/Py8fDv7u3s6+rp6Ofm5eTj4uLh4eDg4OHh4eHi4uLl6Onr7O3u7/Dx8fHx8vLy8vP08u7t7evq6Ofn5OPk4ODf' +
  '397e3t7e3dzc3d3f4N/f4eDi4uPk5OXm5+Xm5ubm6Ons7/P2+Pr/BAUJDA8SFRgaHSAjJiosLjAzNTg6PD49PT08PDs6OTk3NjY1MzMyMzQ1ODg5OTY2NjQy' +
  'MjIzMi8vLi4uMy8wMDEwLi8sJyUpLSwtKykoKCYiHhwbHB0bGRYUExMSFBQTDgwJ//j19PX08u/s6efl5OPh397d2dfV1djc2tvc3dva2trZ1MzIyMfEwcLA' +
  'wcLBwcHDxsjIyMnKy87Q0tXY3N/j5unt8PX5+/4AAgQGCA0SFRcZGhkXFxgZGhscHR4jIRYVDwsJCg4QERAPDQsJBwUDAgD//fz7+vn49/T29fP19fX09PX1' +
  '9PT09PT19fX19vb29vb29vb19fX09PTz8vHx8O/u7ezr6uno5+bl5OPi4eHg39/f39/g4ODg4N/i5+fp6uvs7e7v7+/v8vPy8PT18e7s6+rp6Obl5OLg4N/f' +
  '39/f3t3e3N3e3t3f3t7f3uDh4ODh4ePk4uHi4+Tl5ujr7fDz9vn8/wMHCQwQExUYGx4iJSgqLS8yNTc6Oz09PDw7Ojk4ODY0NDMzMjEwMDAxNzg4ODc2NjUz' +
  'MjIxMC4uLS0uMC8uLi8wMDAuKCMlKywrKikpJyYlJCQkIyIfHBoZGBgYGRoXEgsFBfrw8PX08/Lv6+fl5OLg397c29jW1NfTz9Ta3t7f3dTKxcPBv76/wMLC' +
  'wsDBw8PExsjIyMjJy87Q0tbY2t/k6Ovv8vX4+f0BAwUHCg4SFRgaGxgXGBkaGxweHiAjJB0RCwoQExMSERAODAoHBgQCAf/9/Pv6+fj39fT5+PP19fT09PT0' +
  '8/P08/T09PT09fX19fX19fX09PPz8/Py8fDw7+7s6+rq6Ofm5OTi4uHg397e3d3c3Nzb29zc3d7h5OTp6enp6+zt7e3u8O7v8PP07+3r6ejn5uXk4uDf39/f' +
  '39/f3t3e3t7d3d7f3d3d3t7d3d3d3t7e3t7f4eLj5efp6+7x9Pf6/gEEBwoNEBMXGh0gIyYpKy4xNDc5Ozs7PDs6OTg2NjQzNDMxMC8uLi4xNjg3NzY0NDU0' +
  'MzIwMTAtLSwuMC4sLCwtLi0mJyIiJCgoKSgoKCcmJycmJSMiIB4dHh0dGxoWFBMLA/jw6+7x8PHu6+jm5OLf3t3c29rZ19fW2Nnd3dfT0s7IxMLCwL69vb6+' +
  'vb7AwcLFyMnHx8nKy87R09XY3ODj5+zw8/X2+Pz/AwUICw4RFBgYFxcYGRodHh8fISImKCUYDxEVFRQSEQ8MCggGBQMBAP79/Pr5+Pf29fP18fP09fT08/P0' +
  '8/Tz8/Pz8/T09PT19fT09PTz8/Py8vHx8O/v7u3r6urp6Obl5OLh4N/e3t3d3Nzb29vb29vb3Nze4uLl6Ofo6urr6+zu7uzu7/Ly8Ozq6Ofm5eTi4N/f39/f' +
  '4ODg393d3d7d3uDf3t/d3Nvb2djZ2tra29zf4OHl5efo6u3w8/b5/QACBQgLDhEUGBseISQnKy0xNDY4OTo6Ojk4NzY0MzMxMTEwMTIzMTE1Njc3NjY2NTU0' +
  'MjExLy4tLCwtLiwrKysrKywlHh0bHCEmKCgoKCcoKCclJSQkJCIfHh0cGxoYFRIOCwD07+/u6+zt6+jl4+Hf3tzb2tzd3Nzd3+Li3NHNzM3NysfFxMLBwcHG' +
  'ycnIyMzNz9HS0MzMzM3Q09bZ3ODk5+3w8vP09/v/AgYKDQ8RFBcYFxkZGhweHx8hIyUnKSYZDxQWFRQSEA0LCQcFBAIA//38+/r59/f29fPx8/Lz9PT09PPz' +
  '8/Tz8/Pz8/Pz9PT09PT09PTz8/Ly8fHw7+/u7ezr6uro5+bl4+Lh39/d3dzc29va2tnZ2dnZ2tvb3+Dh5ujn5+fo6evt6+zt7/Hw7+vp5+bl5ePi4ODf4ODh' +
  '4uLh4N7d3t7f4ODf3t3b29nW1tfX19fY2tze4OLk5OXo6uzu8fX4+/4BBAcJDRAUFxsfIiUnKi0wMzU2Nzg3Nzc3NTQzMjEwMS8wMTIwLSwxNTc3NzQzMzQy' +
  'MS8uLSwsKyoqKysrKywqKiYfHRkXGR0kJycnJiQkJSUlJCMkIyIfHBoXFxgYFBIQDQX49PTz8O/w8e3m4+Hf3dza2tnV1Nff4uTk4t/SzMvKysnIyMjJz9PU' +
  '0MrFxMbL0NHR09TT0s/R09bZ3ODi5+zv8PHz9/v/AwcKDQ8SFBcaGhobHB0fHyAkJCYqKSMYERUWFRMQDQwKCAYEAwEA/v38/Pv59/f29fT2+PLz9PX19fTz' +
  '9PT08/Tz8/Pz8/Pz8/Pz8/Py8vHx8fDw7+7u7Ozr6uno5+bl4+Lh397d3Nvb29rZ2dnY2NjY2dna29/f4OXl5OXl5unp6err6+3v7+zp5uTk4+Pi4uHi4uLh' +
  '4uPi4eDg4eDg4N/f3tzZ2dbV1dXW1tbY2dvd3uDh5OTn6Ort8PP2+fz/AgUJDBATFxodISQmKi0vMTMzMzM0NDQ0MTExMC8uLi8vMzQwLjMxNDQzLy8wMzIv' +
  'Li0sLS0rKysrKyoqKigmKR8dHBsXFRkfJCYlIh4cHR0hISAdHh4bGRcWExITFBEQDAgF/fn39vb29fLv6eTh393b2tfU09nf4uPj4eTk3tbQzc3N0tbZ1tbU' +
  '0tLOyMbHycrO0dLU1dXU1tjb3uHi5+vw8PD0+P0ABAcKDRASFRcaHRscHR8gISMlKCorJxwQEhYWFBIQDgsKCAYEAgEBAP78+/r5+Pf39vXz9PPz9PX19fX0' +
  '9fX19PT08/Pz8vLy8vLz8/Py8vHx8fDw7+/u7ezr6uno5+bl4+Lh4N/e3dzb29nZ2djY2NjY2NjZ2tzf3uDj4uPj5efp6evs6+zt7evo5eTj4+Tj4uLj4+Pj' +
  '4+Pj4uLi4ODg3t/g3NvY2NXU1NTV1dbX2drb3d/h4uPl5unr7vD19/v9AAQHCw4SFhkcHyImKSsuLy8wMDAxMDAwLy0sKykqKy0vMS4uLywrLS0qKiouMDAv' +
  'LzAwLiwrKysrKignJyYlJh8dHRsVDgsTHB8dGRAMDw8VGxkXGRsaGBYUEA4NDQ8PDAoFBQH+/Pj29PPx7unl5OPi4uHg3ePk4uLh4ubr6Ofi39/g3tzb2tnX' +
  '1tXU09LQ0dDR1NLU1dXW2Nvc3uHj5urv7/H0+f4CBAgKDRATFhgbHhwcHiEhIiQoKikmHxMQFhYWFRMQDgwKCAYFAwICAP78+/r5+Pf29vb09fX09fX19fb1' +
  '9vb29vb09PPz8/Pz8/Pz8/Py8vLx8fDw8O/u7ezr6unp6Obl5OPi4N/f3t3c2tnZ2NjY19fX19fY2dnc3t/g4OHi4+Xn6Ojp6+rs6ujn5eTk5eTl4uDg4uTk' +
  '5OPk4+Lh4uHf4ODd29nY1dPR0tLT09TW2Nnb3N7f4eLj5ebp7O7x9fj8/wIGCQ0QFBcbHiIlJykqKywtLC0uLCsrKikpKCkqLC8wLi4wLywrKSkoKCwwMjIy' +
  'MjEvLColJCUmJSUkJCQiIiEdHBoXEQwJERQRCgYGBwcRHBgTGBoZFhQRDQoGBgkLCwkGAf77+ff19PLw7+vq6erq6unn4+Dd293g5OXp6urn5uPg393c29rZ' +
  '2NfW1dXW1tbX2NjZ2trZ2drc3d7g5err7fD1+f4CBAcLDhEUFhkcHR4fISMkJCUlKSciFw0UGBcWFRMRDwwKCAYFBAMB//79+/r49/b29vb09/zz9vb29vf2' +
  '9vb39vb19PT09PPz9PT09PTz8/Ly8fHw8PDv7u3s6+rp6Ofm5ePj4eDg3t3c29rZ2NjX19fX19fX19jZ29ve4ODf4eLj5ujp6unr6ejo5uTj4uXl4+Lj5OXk' +
  '5eTk4+Li4eHh4N7c2djX0dDQz9DR0tPV1tja293e3+Di4+Tn6uzw8/b6/QEECAsPEhYaHSAjJCYnKCkpKioqKigmJiYmJigqKywuLSsqKSglJistLjA0MzMy' +
  'MC4tKiciHx0eICEiISEgIB8dHBoZFxMNCQkGAQEFCAoNDg8SHBoWFBIOCgYBAAQFBQYGBP/9+/n29fTz7+zr7Ozr6urp5N3W0NTa4Ofn6ejn5uTi4N7e3Nva' +
  '2dnY19fX19jZ2tzc3Nzc2trc3d/k5+nr7fH1+f0BBQgLDhIVGBocHh8gICIlJSgkJSgnGQsXGxkYFRMREA4LCQcFBAQDAgD+/Pr4+Pf29/b09Pf19/j39/f4' +
  '9/b29vb29fX19fX19fX19fX19PPz8vLx8fHx8O/u7Ovp6Ofm5eTj4+Lg397d3Nva2dnY19fX19bX19fY2trb397e3+Dh4+Tm6Ojq6ujq5+Xi4uLk5eTk5eXl' +
  '5OPi4uLi4+Ph397c2djU0M7Nzc7P0dLU1tja2tzd3d7g4ePl5+ru8PT3+/8DBgoOERUZHB4gISIkJSYnJygmJiYlIyMjJCgrLTAtKykqKiknLjAzNDc0NDIw' +
  'LSooJyQgHh0dHyEhISAfHh0cGxscHB0XDgoHBwcJDA4PEBAUGBgVExENCAP//Pv9/QAEAwH//Pv49vT08u3r6+vp6Onm49vT0dHT2N7l6ejn5ePi4eDf3tzb' +
  '2tra2dnY2Njb3N3e3t/e2tnc3uHk5unr7vH1+v4BBQgLDxIVGBocHyAhHyIjIiIkJSkrIg8YHBsZFxUSEA4NCgkHBgUFAwD+/Pr5+Pf39/f29vn39/f39/f3' +
  '9/b39/b29/b29vb29vb29vf39vX19PPy8vLy8fDv7uzr6ejn5uXk4+Lh4N/e3Nva2djY2NfX1tbW1tbX19na29/d3t/h4uTl5ufo6ebo5ubl5OTk5eTl5eXl' +
  '5eTj4+Tl5OPh397b2dfV0s7Nzc3O0NHT1dvY2dvb29zd3uHj5ujr7vL2+f0BBAgMEBQXGRscHh8hIiMkJCQmIiIhISEiJCYnKCkoKCorKywuMDEyNzYzMC8s' +
  'KScmJCAeHBwdHiAhICEgHh0bGxsdHhsZFhIOCwsMEBMRERAUFRQTEg8LBwL++fb08vT8///+/fv69vT08u7r6ujo5+fm4djT1dXU0tLd5Ofo5uTj4uHg393b' +
  '29vb2trZ2dnb3t7g4OHd19fa3uPm6Ojr7/P3+v4CBQkMDxIVGBodHiAfGh8hISQlJyoqIRAZHRwaGBYUERANDAsJCAcGBAH//fz6+fj49/j49/j79/f39/f3' +
  '+Pf4+Pj4+Pj4+Pj4+Pj4+Pj49/f29fTz8/Pz8vHx8O7s6+no5+bl5OPi4eDf3dzb2tnY19fW1tbW1tbW19fY2t7d3N7g4uTl5ubo6Ono5+jo5+Xl5OTj5OTk' +
  '5OPj4+Tj4+Pi4d7c2NXU1NDNzMzNztDS09XW2NjZ2drc3d/h5Obp7fD0+Pv/AwcLDhIUFhgZGxwdHiAgICIgICAfHiAhIyQlJSYnKSwsLCsuMzU2NDIwLisq' +
  'JyUiIB0bGxsbHB0fIB8fHh0cHBsbGhgXFhUVExEPDxAQERESFBIQDgwJBQL/+vby8PD1+/38+/v59/Ly8e3r6unn5ufm4dvQ0dPU0tDU3Ojq6Obk4+Lh4d/e' +
  '3dzc29zb2tvc3uDh4d/X1dbZ3ePo6ers8PT4/P8DBgkNEBMWGBsdHh8dGx4hJCUmJyoqIxQYHRwaGBYUEhAODQsKCQcGBAMB//38+/n5+Pj4+Pf4+Pj6+Pj3' +
  '+Pj4+Pn5+vr6+/v6+vr6+vr5+fj39vX19PTz8/Lx8O/v7uzr6ejn5eTj4eDf3tzb2tnY19bW1dXV1dXV1tbX2Nrd293f4eLk5+fn6Orp6Ojp6OXk4+Pj5OTk' +
  '5eTk5OTj4+Pj4uDc2dfS0tHPzczMzc/R0tPV1tbX19ja3N3f4uTn6+7y9vr9AQUJDA4QEhQWFxkaHB0eHiEhHh8eHh8gISIjJCUnKCksKigrLzEwLy4sKScm' +
  'IyEeHRsaGhobGxwdHh8fHh4dHBsaGBcWFhUVEhEREBAQERERExEODAoHBQIA/Pjz8e/u8/n4+Pr6+fPw8e3q6ejl5OTe39nPz9HS0tDO0Nnd4+fm5eTi4uHf' +
  '3t3d3t3a2tzd3uDh4NfU1tfa4OXo6urt8fX5/QEEBwoOERUXGRweHx4aGyAiJCUnJyoqIxkXHh4cGhcVExEQDgwLCQgGBAMCAP/9/Pv6+vn5+fn5+vn5+fn7' +
  '+/37+vv6/Pz9/f3+/v39/fz8/Pr5+Pf29vX09PPz8fDv7+3s6unn5uXj4uHf3t3c2tnX1tXV1NTU1NTU1dXW1tfa3dvd3+Hj5+jn6Onq6ujo5+Xj5OXl5ufn' +
  '5+fj4+Xk5OPj4uDd29fS0tHQzczMzc/Q0dLT09TU1dbY2tve4OPm6e3w9Pj8AAQHCQsNDxASFBYXGRobHBwbHB0dHR0eICAiJyUlJCoqKSkqKigoKCgoJiQi' +
  'Hx0cHBwbGxsbHB0cHR4fHx4dHRoZFxYXFRQSEA8QEA8QDg0PFBEODAoIBQIA/fn18e7r6/H08/X4+fXv7+/q5+Xi4t7W2dPOz9DR0c/NycfJ0Nje4ePi4uHf' +
  '3t/g4eLY1Njb3uDh4NrV1tne4uXo6+zu8/f6/gIGCAwPExYYGx0eHhoYHSEkJCYnKCorJCUXHiAeHBkXFRQREA0LCgkHBQQDAgH//f37+/r6+fn5+fr6+vr6' +
  '+/wA/gH8+/3+/wAAAQEAAP/+/v39+/r5+Pf29fTz8vLx8O7t6+ro5+Xk4uHg3t3c2tnY1tXU1NTT09PT1NTV1dXb293c3uDj5+jo6err6+no5uTk5eTl5ubn' +
  '5uXi4eLm5+bk4uHe3NrT09LQzszMzc7Q0NHR0dHS0tTV19nc3uHk5+vu8vb6/gIEBggKCw0PERMUFRcZGhoaGxsbGxscHh8iJi0sKSknJycnJyYkJCQkIh8e' +
  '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' +
  'GBUWFBQVFhcYGRoaGxwcHR0dHR4eHx8gIiMjIyIiISEhIiMlJigpKissLCssLCsrKysqKigoJyUkIyMhIB8eHh0cHBwcGxoZGBcWFhUUExIREA8NDAoJBwYE' +
  'AgH//fv59/Xz8vDu7evq6Ofm5eTj4uHh4eDg4eHh4eHh4uLj4+Tk5ebn6Onq6+zt7u/w8fHy9Pr+//77+fn6+/z9/v7//wABAgMEBgcJCwwNDg8PCwkKCw4Q' +
  'Dg0MDAoJBwQDAgD//v79/f39/fz8/Pv7+vr5+fj39/b19fT08/Pz8vLy8vLy8vLy8vLy8vPz8/T09PT09PT19fX19fb29vb29/f39/j4+Pj5+vv7+/z8/f7+' +
  '/wABAgIDBAUGBwgJCgsKDA8RFBQUFBMQDg0NDAsMCwkGBAEBAP/+/v79/f38/Pv6+fn5+vr7/f7/AQMFBwgKCw0OEBITFBYXGBkZGRkZGRgYGBcXFxYVFhUT' +
  'ExQVFRUWFxgZGRocHBwcHB0dHh4fICEhISIiISIiISEiIyUoKSsrLC0tLCssLCsrLCwrKyoqKScmJSQjISAgHx4eHh0dHBsbGhkYGBcWFRQTEhAPDQwLCQgG' +
  'BAMB//37+fj19PLw7+7s6+no5+bl5OPj4uLi4uLi4uLi4+Pk5OXl5ubn6Onq6+zt7u/w8PHx8vf7/Pv49/j4+fr7+/z8/f3+AAECAwQFBwgJCw0MCgwODg8O' +
  'CgoJCgkGAwEA/vz8+/v6+vr7+vz6+fn5+fn49/f29vX19PT08/Ly8vHx8fHy8fLy8vLy8vPz8/T09PX19fX19fX19vb29vb29/f39/j4+fn6+vv7/Pz8/f7+' +
  '/wABAgMDBAUGBwgJCgsKDA4REhITEhAPDgwLCwsLCgYGAgEBAP/+/v79/f39/Pv7+vr6+vv8/f4AAQMFBwgKDA0PEBITFRYXGBkaGRoaGhkZGRgYFxcWFhcW' +
  'FRUVFRUWFxgYGRobGxwcHB0eHh8gICEhISIiISEhIiIjJigqLC0uLi4uLCwsLSwsLCwsKysrKiknJyUkIiEgIB8fHh4eHh0dHBsaGRgXFhUUExIQDw0MCwkI' +
  'BgQDAf/9+/r49vTz8vDu7evq6ejn5uXk5OPj4+Pj4+Pk5OTl5eXm5ufo6enq6+zt7u/v8PDx8fP2+Pf19/f39/j5+fr6+vv8/f//AAEAAgUICQkLCgsMCwsK' +
  'AwMDAwEA//38+/r5+Pj49/j4+Pj4+Pn4+Pj39vb19PT08/Pz8vLx8fHx8fDw8fHx8fLy8vPz8/T09PX19fX19fb29vb29vb29/f39/j4+fn5+vr7/Pz9/f7+' +
  '/wAAAQIDBAUGBgcJCgsLDRATExIREA8ODAwMCwsLCQUDAgAAAP/+/f39/Pz8/fz8+/v7/Pz9/f4AAQMFBwkKDA0PERITFRYXGBkaGhoaGhoaGRkZGRgYFxYV' +
  'FRUVFhYWFxgZGhoaGxscHB0eHyAgISEhISEhISEhIiMmJyosLi4vLi4uLi0tLi4uLSwtLSwrKyopKCclJCIhICAgHx8fHx8eHh0cGxoZGBcVFBMSEA8ODAsJ' +
  'CAYEAwH//fv6+Pf18/Lw7+3s6+rp6Ofm5eXl5eXl5eXl5eXl5ubm5+jo6err7O3t7u/v7/Dw8fHy8/P09PT19fb39/j4+Pn6/P39/fr/BAUIBwYFBQYFBQUE' +
  '/v38/Pz7+/r5+Pf39vb29vX29vb29vb29/b29fX09PPz8vLy8fHx8PDw8PDw8PHx8fHy8vPz8/T09fX19fX29vb29vb29vb29/f39/f4+Pn6+vr7+/z8/f3+' +
  '/wAAAQICBAUFBwgJCgsLDxIXFxMQDw4NDAwMDAsKCQUEAgAA//79/fz8/Pz8/fz8+/v8/P39/v8AAgMFBwkKDA0PEBETFBYXGBkaGxsbGhsaGRkZGBcXFxcX' +
  'FhYVFRYWFxgYGRkaGxsbHR0eHyAgISEhISEhISEiIyYoKi0tLi4uLS4tLi4sLi8vLS80Mi8sKysqKSgmJSMiIiEhISIiISEgHx4dHRwbGRgXFhQTEhEPDgwL' +
  'CQcGBAIB//38+vn39fTy8fDu7evr6uno5+bm5ubm5ubm5ubm5ufn6Ojp6urr7O3u7u/u7/Dw8PHy8vLy8vPz9PT19fb29/j4+fv7+/4EBAUGAwEBAQEBAAD/' +
  '+/n4+Pf39vb29fX09PT09PT09PT09PT09PT09PTz8/Ly8vLx8fHw8O/v7/Dw8PDw8fHy8vLz8/T09fX19fb29vb29/f39vb29vf39/f3+Pn5+fr6+vv7/P3+' +
  '/wAAAQECAwQFBgcICQkKDRIUFBEQDg0MDAwLDAsLCQcGBAIA///+/fz8/Pz8/f39/f39/v7+/wACAwQGBwkLDA4PEBETFBUXFxkaGhscGxsbGxsZGRgYGBcX' +
  'FxYWFhYXGBkaGRoaGhsbHB0eHx8gICEhISEhIiIjJSgpKy0tLSwuKy0sKyssLS4uLS0uMDAtLCsqKSgnJiUkIyIiJCYlJCQjISAfHh0cGhkYFxYUExIQDw0M' +
  'CgkHBgQCAf/+/Pr59/b08/Hw7+3s6+vq6ejn5+fn5+bm5ufn5+fo6Onp6uvs7O3u7+/u7+/v8PDx8/Tz8vLy8vPz8/T09fX3+fn5+Pz+AQH//v7+/v39/f38' +
  '+/j19PPz8/Py8vLy8vLy8vLy8vLy8vLy8vPy8/Ly8vLy8fHw8PDw7+/v7+/v7/Dw8fHx8vLz9PT09fX19vb29vb29/f29vb29vb29/f39/j4+fn5+vr7/P3+' +
  '/v//AAECAgMEBQYHBwcLDxAREhAPDgwLCwsLCwsLCggHBQQCAQD//v7+/f39/v////8AAAABAgIDBAYHCAoLDQ4PEBITFBUWFxgZGhobHBwcGxsaGRkYGBgY' +
  'FxcXFhcXGBgaGRoaGhscHR4eHyAgICAhISEiIiMlJygpLCwsKysrKywsLCssLC0tLS0tLS0sLCsrKikoJiYlJCQkJycoKCclIyEgHx4dHBsZGBcWFBMREA8N' +
  'CwoIBwUEAgH//fz6+ff29PPy8O/u7ezr6urp6Ojo6Ofn5+fn6Ojo6enq6uvs7O3u7u/u7+/v8PDw8fLz8vHx8fHx8fLy8/X29/j19vr9/Pv7+vv7+/v6+/v8' +
  '9vTy8fDw8PDv8PDw8PDw8PDw8PDw8O/w8PHx8fHx8fDw8fDw7+/v7+/v7+/v7+/v8PDx8fLz8/T19fX19vb29vb29/f29vb29vb29vb39/f4+fn5+fr6+/z9' +
  '/f7//wABAgMDBAUGBgYKDxAREA8NDAwLCwsLDAsLCwoKCQcGAwEA////////AAEBAgIBAQIDAwQEBgYHCAkMDQ4PEBETFBUVFxcYGRobGxscGxsaGhkZGRgY' +
  'GBgXGBgZGBgZFxkaGxwcHR4eHyAhISEiIiIjIyUmJygqKioqKysqKywsLSwsLC0tLS0tLS0sLCsqKSkoJyYmJiUlJicpKSgmJCIhIB8eHRwaGRgWFRQSEQ8O' +
  'DAsJCAYFAwIA/v37+vj39vTz8vHv7u3t7Ovq6unp6ejo6Ojo6Ojp6erq6+vs7O3u7u/u7u/v7+/v7/Dw8vHw8PDw8PHx8vT09fb1+Pf6+fj4+Pn5+fn49/f3' +
  '7+/v8e/t7O3t7e3t7e3t7u7u7u7u7u7u7u7v7/Dw8PDw7+/w7+7u7u/v7+7u7u7v7+/w8fLy8/T09PX19vb29vb29vb29fX19fX29vb29/f3+Pj5+fn6+vv8' +
  '/f3+/wAAAQIDBAUGBQYKDRAQDg0LCgoLCwsMDQ0NDAwLCwkIBgQDAwICAgICAwUGBgYDAwMEBQYHCAkKCwsMDg8QERITFBQVFhcXGRkaGhsbGxsbGxsaGhoZ' +
  'GRkZGBkZGBkYGRkaGhscHh8fICEhIiIjIyMkJSUmJigoKCkpKisrLC0tLS0tLS0tLS0tLCwsKysqKSgnJiUlJCcoJyUnKSglJSQjISAfHh0bGhgXFhQTERAO' +
  'DQsKCQcGBAIB//78+/r49/b08/Lx8O/u7ezr6+rq6enp6Ojo6Onp6erq6uvs7O3t7u7t7u7v7+/u7u/v7+/v7+/v7+/w8fLz8/X29Pb39vb29vb29fTz8/Lx' +
  '6+vr6+rp6erq6+vr6+vr6+vr7Ozs7Ovs7Ozt7e3u7u7v7+/u7u/v7u3u7u7u7u7u7u/w8fHy8/P09PX19vb29vb29vb19fX19fX19fX29vb3+Pj4+fn5+vr7' +
  '/Pz9/v8AAQICAwUFBQUJDg8PDQsKCgoKCwwNDQwMDQ0NDAsKCgkHBgYGBgUGBggJCAcGBgcHCAgKCgsMDA0NDxARERITFBQVFhcXGBkZGhoaGxscHBsbGxsb' +
  'GhoZGRkZGRkaGhsbGx0fHyAgISIiIiMjJCQlJSYkJigoJygpKissLi4uLy4vLi4uLS0sLCwsKyspKSgnJiYlJSQkJSUkIyYnJiYlJCEfHh0cGxkYFhQTEhAP' +
  'DQwLCQgGBQMCAP/9/Pv5+Pf19PPy8fDv7u3s6+vr6unp6ejo6Onp6erq6+vr7Ozs7e3t7e7u7u/u7u7u7u7u7u7u7u7v8PHy9PTy8vX09PTz8/Ly8fDu7Ozr' +
  '5+fn5ubm5ufn6Ojo6Ojp6enp6urr6+vq6uvs7Ozs7e3t7e3u7u7u7u7t7O3t7e3u7u/v8PHx8vPz9PT19fX19fX19fX19PT09PX19fX19vb29/f4+Pj5+fn6' +
  '+/v8/f7/AAECAwQFBQUHDQ0NCwoJCgoKCwwNDg4ODAwMDAsKCQgHBgYGBQQEBQUFBQUGBwgKCwoNDw8PEA8PDxIREhMTFBQVFhYXGBgZGRoaGxsbHBwcGxsb' +
  'GhoaGhoaGhoaGhsdHh8fISEiIyMkJCQkJSUlJiUkJycmJygpKywtLi8xMS8vLy8vLi0sLCsrKyoqKSgnJiUlJCQkIyMjIiMlJiYmJSQhHh0cGxkXFhUTEhAP' +
  'DgwLCQgGBQQCAf/+/fv6+fj29fTz8vDv7u3t7Ovr6urp6ejo6Onp6erq6urr6+vs7Ozt7e3u7u7t7e3t7e3t7e3t7e7u7vHw7+/u7vHw8PHw8O/v7evp6Ojo' +
  '5OTj5OPj5OTk5OXl5ubm5ufn5+jo6enq6unp6uvr6+zs7Ozt7e3u7u7u7u3s7Ozt7u/v8PDx8vLz8/T09fX19fX19fX09PT09PT09PT19fb29/f4+Pj4+Pn6' +
  '+vv7/P3+/wABAgMEBQUFCQsKCgkJCwwMDA0NDAwLCwsKCggGBQUGBwYEBggGBAQGBgQDAwUKCwwNDw8QEBAQEBARExMUFBUVFhYXFxgYGRkaGhsbGxwcHBwb' +
  'GxsbGxsaGhobGxscHR4fICAhIiMjJCQlJiYmJSQlJSUmJygpKiwtLi8wMDAzMi8uLy0sLSsrKikpKScmJSUkIyMjIyMjIiIjJSgnJSMiIB4cGhgXFhQTERAP' +
  'DQwLCQgHBQQDAQD//fz7+vj39vTz8vHw7+7t7Ovr6+rp6ejo6Ojo6enp6enq6urq6+vs7O3t7e3t7Ozs7Ozs7Ozs7Ozs7O/t7ezr7O3t7e7u7ezr6ebl5eTk' +
  '4eDg4eHh4eHh4uLj4+Pk5OTl5ebm5+fo6Onp6enp6err6+vs7O3t7e7u7u7v7+7t7e7u7/Dx8fLy8/P09PT09PT09PT09PT08/P09PT09PX29vf39/f3+Pn6' +
  '+vv7/Pz9/v8AAgMEBQUEBAkMCgkKDAwMDAsKCQoLCgoKCQcHCQwNDAsLDA4ODg0OEBAPERISEQwMDQ0NDg4NDg8RExUVFRUVFhYWFxcXGBkZGRoaGxsbHBwc' +
  'GxsbGxwcGxsaGhsbHBwcHR0fHyAhIiMkJCQlIiMkJCQlJicoKSssLS8vLy8uLS0sLSsrLC0rKSkoJyYmJiUkJCMiIyMjIyMjIyMjIyIhHxsYFxgWFBQSERAO' +
  'DQwLCQgHBgQDAQD//vz7+vn39vX08vHw7+7t7Ozr6urp6ejo5+jo6Ojo6Onp6enp6urq6+zs7Ozt6+vr6+vr6+vq6urq7enq6eno6urq6uno6Obk4+Li4eHh' +
  '3t3d3d3e3t7f3+Dg4eHh4uLi4+Tl5ebm5+fo6Ojp6enp6enq6+vs7Ozt7e7u7u7u7u7u7/Dw8fHy8vPz8/Pz8/Pz8/Pz8/Pz8/Pz8/P09PX19vb29vb29vj5' +
  '+vv7+/z9/f7/AQIDBAUFAwMHCgsNDg4ODgwLDA0PERESEhEPDg4PDw8QEBAQEBAQEBEQERMVFxURCwwKCAcEAwgPEhQVFBQVFRUWFhYXFxgYGRkaGhsbGxsb' +
  'GxoaGhoaGhoZGRgYGBkaGxwdHh8gICEhISIhISIiIyMkJSYnKCkrLCwtLSwsLCwsKyopKSkpKCcnJiYlJSQkIyMjIyIjIyMjIiIiISEgHhwZFxUUExMSEQ8O' +
  'DQwKCQgHBQQCAgD//v37+vn39vX08/Hw7+7t7Ozr6urp6Ojn5+fn5+fn5+jn6Ojo6Onp6urr6+vr6+rq6urq6urp6enq6ebm5eXk5ebn5uTi4N/e3t/f397e' +
  '29va29vb29zc3d3e3t/f4ODh4uLi4+Tl5eXm5ufn6Ojo6Onp6enq6+vs7Ozs7Ozs7O3t7e7t7u/v8PHx8vLy8vLy8vHy8vLx8vLy8vLz9PT09fX19fX19vf3' +
  '+Pn5+vv8/f7+/wECAwQFBQUFBAYLDg8QDg0ODxAREhITEhESEhERERISEhIRERERERISExMTExQVFRUVFRUVEQUFDxMUFBUUFBQVFRYWFhcXGBgZGhkZGRkZ' +
  'GBgYGBgYFxYWFhYWFhcYGRobHB0dHh8fHx8gHyAhIiMjJCUlJicoKSkpKikpKSkpKSgoJycnJiYlJSUkJCMjIyMkJCMiIiEhISEgHx8eHRsYFhQTExIREA8O' +
  'DQwKCQgHBQQDAQD//vz7+vn39vX08/Hw7+7t7Ovr6unp6Ofn5ubm5ubm5ubm5ubm5+fn6Onp6erq6unp6eno6Ojo5+fm5eTk4+Hg4OHg397d3Nvb29vb29vb' +
  '2NjY2NnZ2dnZ2tvb3Nzd3d7f3+Dh4eLi4+Tk5eXl5ubm5+fn5+fn6Onp6urq6urr6+vs7Ozs7e3u7u3t7e7u7+/v7+/v8PDw8PDw8fHy8/Pz9PT09fX19vf3' +
  '9/j5+fr7/P3+/wABAgMEBQYGBwgICQwODQ4PEBESExQUFBQTEhMTEhISExMSExISEhMTFBQUFRUVFhcXFxcWFBAICRATFBQUFBQVFRUVFhYXFxgYGBkYFxcX' +
  'FxYWFhYVFBQTFBQUFBUWFxkZGhscHB0dHR0eHh8gICEiIiMkJCUmJycnJycnJycnJyYmJSUkJCQkJCQjIyMjIyMjIyMiIyIiIiAfHx4dHRwaFxQTEhEQEA8N' +
  'DAsKCQgGBQQCAf/+/fz7+fj39vX08vHw7+7t7Ovq6uno6Ofm5ubl5eXl5eXl5eXl5eXl5ufn5+jo6Ojo6Ojn5+fm5uLi5eLj4d/e3dzc29ra2dnY2NjY2NjY' +
  '1dXV1tbW19fX2NjZ2trb29zd3t7f3+Dh4eLi4+Pk5OTl5eXl5eXm5ubm5ufn5+jp6enq6uvr6+vr7Ozs7Ozt7Ozs7e3t7e3u7u/v7/Dw8fHy8vPz9PX19fb3' +
  '+Pj4+fr6+/z9/v8AAQEDBAUHCAoLDQ0PDxAQERITFBQUFBQUFBQTExMTFBQUFBQUExMUFBQUFRUWFhcYGBgXFhQPCg8SFBQUExMTExMTExMTFBUVFRUVFRUV' +
  'FRUUFBMTExMTExMTFBUWFxcYGRoaGxwbHBwdHR4fICAhISIiIyMkJSUlJSUlJiYlJSUkJCMjIyMjIyMiIiIiIiEgHyAfHx4eHh4eHh4dHBwaGRcVEhAPDw4N' +
  'DAoJCAcGBAMBAP/+/Pv6+fj39vXz8vHw7+7t7Ovq6ejo5+bm5eXk5OTj4+Pj4+Pj4+Tk5OXl5ebm5ubm5ubm5eXk5ODg5OHg3t3c29rZ2dfX1tbW1tbW1dXV' +
  '09TU1NTV1dXW1tfX19jZ2drb29zd3d7f3+Dg4eHi4uLi4+Pj4+Pk5OTk5eXl5eXl5ufn6Ojp6enp6urq6+vr6+vq6urq6+zs7ezt7u/v8PDw8fLy8/T09PX1' +
  '9vf3+Pn6+vv8/f7+/wECAwQGBwkLDA0PEBEREhMUExMUFRUUFBQUFBQUFBUVFRQUExQUFRQVFRYWFxcYGBgXFhQPCQ8SFBUVFRUVFRUUFBQUExMSEhISEhIS' +
  'EhISEREREhISExMUFRYWFxgYGRkaGhobHBwcHR0eHh4fICAhISIiIyMkJCQkJCQkIyMiIiIiIiIiIiIiISEhIB8gICAgHx4eHR0eHh4dHRsaGRgXExAODQwM' +
  'CgkIBwYFAwIA//79/Pr5+Pj39fTz8vHw7u3s6+rp6Ojn5uXl5OPj4uLi4uLh4eHh4eLi4uLj4+Pk5OTl5eXl5OPj4+Le3t/e3Nva2djX19bV1NTT09PT09PT' +
  '0tLS09PT1NTU1dXV1tfX2NjZ2drb29zd3d7e39/f4ODg4OHh4eHh4uLi4uLj4+Pk5OXl5eXm5ufn6Ojo6Onp6enp6enp6enq6+vs7Ozt7u7v8PDx8vLy8/T0' +
  '9fb39/j5+fr7/Pz+/wABAgQGBwgJDA0PEBEREhITFBUVFBQUFRUVFBQTEhMREBASFBUWFRQVFhcXFxgYGBcWEg0KDRIUFBUVFRUUExISEhEREBAQEA8PDxAP' +
  'DxAQEBARERESExQVFhcXGBgZGRkZGhoaGhscHB0dHR0dHh8gICAhISIiIiMiIiIiISEhISEhISEgICEhISAgHx8fHx8fHh0dHBsbGxwbGhoZGRgWFREODAsK' +
  'CQgHBQQDAgD//v38+/n5+Pf29fTy8fDv7uzr6uno5+bm5eTk4+Li4eHg4N/f39/f39/f3+Dg4eHh4uLi4uPj4uHh4eHh393c29rZ2NfW1dTU09LS0tHR0dHS' +
  '0NHR0dHS0tPT09TV1dXW1tfX2NjZ2drb29zc3d3d3d7e3t7e3t/f39/g4ODg4OHi4uLj4+Tk5OPk5eXm5ufn5+fn6Ojo6Ojp6urr6+vs7O3u7u/v8PHx8vLz' +
  '9PT19vf4+Pn6+/z9/gABAgMFBwgJCwwODxEREhISERAPEBUXGBgWFRUVFRcZGhoYFRIUFBUWFRYWFhYWFhYVExERERAREhISEREQEBAQDw8PDw8ODg4ODg4O' +
  'Dg8PDw8QERITFBUWFxgYGBgYGRkZGRkZGhoaGxwcHBwcHR0eHx8gICEhISEhISAgICAgHx8fHx8fHyAgIB8fHx4eHh4dHRwcGxsaGhkZGBgXFxYVExEODAsJ' +
  'CAYFAwIBAP/+/Pv6+fj49/b18/Lx8O/t7Ovq6ejn5uXk4+Li4eHg39/e3t3d3d3d3d3d3d3e3t7e39/f3+Dh4ODf39/f3t3c29rZ2NfV09PS0tHR0NDQ0NDQ' +
  'z8/P0NDQ0dHS0tPT1NTV1dbW1tfX2NjY2dna2trb29vb3Nzc3Nzc3N3d3d7e3t/f3+Dg4OHh4eLi4uPj5OXl5ebm5ubn5+fo6Onp6urr6+vs7e3u7/Dw8fHy' +
  '8/T09fb29/j5+vv9/v8BAgMEBgcICgwNDg8PDg4PEhUWFhYXFxYVFBQUFBUWFxYWFRMTExQUFBQTFBMUExMTExISEhEQEBAPDg4ODg0NDQ0NDQ0NDQ0NDQ0N' +
  'Dg4ODxAREhMUFBUWFxcYGBgYGBgYGBgYGBgZGRkaGhoaGxscHR4eHyAgICAgIB8fHx8fHx4eHx8fHx8fHx4eHh0cHBwcGxsaGhkZGBcWFhYVFRQTEQ8NDAoJ' +
  'BwYEAgEA//79+/r5+Pf39vXz8vHw7u3r6uno5+bl5OPi4eDg397e3d3c3Nzb29ra2tnZ2tvb29vb3Nzc3N3d3t3d3d3d3Nvb2tnZ2NfW1dPR0NDQ0M/Pz8/P' +
  'zs7Pz8/P0NDR0dHS0tPT09TU1NXV1dbW1tfX19jY2NjZ2dnZ2tra2trb29vb3Nzc3d3d3t/f3+Dg4eLi4uPj5OTk5eXm5ubn5+jo6enq6uvr7Ozt7u/v8PHy' +
  '8/P09PX29vj5+vv8/f8AAgMEBQYICQoMDQ4PDxETFRYXGBgXFhYVFBQTExMTExISEhISEhIREREREREREREQEA8PDg4ODQ0NDAwMCwsLCwsLDAwMDAwMDAwN' +
  'Dg4ODxARERISExQVFRYWFhYWFhYWFhYWFxcXFxgYGBkYGRobGxwdHR4eHx8eHh8fHh0dHR0dHR4eHh8eHh4dHR0cGxsaGhoZGRgYGBcWFRQSEhIREA4NDAoI' +
  'BwYEAwIA//79/Pr5+Pf29PPz8fDu7Ovq6eno5+Xk4+Lh4ODf3t7d3Nva2dnY2NjX19fX19jY2NjZ2dnZ2dna2tva2tva2tnY2NfW1tXV1NTT0tHPz87Ozs7O' +
  'zc3Ozs7Ozs/Pz9DQ0NDR0dHR0dLS09PT09PU1dXV1dbW1tbX19jY2NjZ2dnZ2dra29vc3N3d3t/f4ODh4eHi4uPj4+Tk5eXm5ufn6Ojp6enq6+vs7e7v7/Dx' +
  '8vPz9PT19vf4+vv8/f8AAQIDBAYHCAoLDhAREhITFRUVFRYWFBIRDw8QEBEREREREBAQEBAPDw8PDw8ODg4NDQwMDAwLCwsLCgoKCgoKCgoKCgoLCwsLCwwN' +
  'DQ4QERERERISEhITExQUFBUVFBQUFBUVFRUVFhYWFxcXFxgZGhsbHBwdHR0dHR0dHR0dHR0dHR0dHR4eHR0cHBsbGxoaGhkYFxcWFhYVFBMSEA8PDg0MCwoI' +
  'BwUEAwMCAgAAAP78+Pf29fTz8O7t7Ovq6urp5+Xk4uHg397d3Nvb2tnY2NfX19fX19fX1tXU1NXV1tbW1tbW19fX19fX19fW1dXU09PS0dHQ0NDQz87Ozs3N' +
  'zM3NzM3Nzc3Nzc3Ozs7Ozs/Pz8/Pz9DQ0NHR0dLS0tPT1NTV1dbW1tbW19fX19jY2dna29vc3d3e39/f4ODh4eHi4uLj5OTl5ubm5+fo6Onp6urr7Ozu7+/w' +
  '8fHy8/T19vf4+fr7/P7/AAECBAUGCAsNDg8PEBISEhISEhMTEA8PDg0NDg8ODg4ODg4ODg4ODg0MDQwMDAsLCwoKCgoKCgkJCQkJCQkJCQkJCQkKCgsLCwwM' +
  'Dg8RERERERERERESEhMTFBMTExMTExMTExMUFBQVFRUUFRcYGBkaGhobHBwcHB0eHh8eHh4fHx4eHh0dHBsbGxsbGhkZGRgXFhUUFBQTEhIQDw4ODg0MCwoI' +
  'BwYFBAQDAwEA///+/Pn49/X08/Hv7u3t7Ozr6ufl4+Hg4ODf397d3d3c3Nva2dfW1dTU1NTT09PT0tLS0tPT1NTU1NTU1NTU09LS0dHQz8/Ozc3MzMzMzMzM' +
  'ycrKy8rKysrKy8vLy8zMzMzMzMzMzc3Ozs7Ozs/P0NDR0dLT09PU1dXV1dXW1tbX19jZ2trb3Nzd3d7e3t/f4ODg4eLi4+Tk5eXm5ufn5+jo6enq6+zs7e3v' +
  '8PDx8vP09PX2+Pn5+/z9/gABAgUHCQoLDA0ODxAPDw4ODxAQDg0NDAsLCwwMDAwMDAwMDAwLCwsLCgoKCQkJCQkICAgICAgHBwcHCAgICAgICAkJCQoKCwsM' +
  'DQ4PDw8PDw8QEBEREhMSEhIRERESEhIRERISEhMTFBMTFhcXFxcXGBgZGRobGxwdHh4fISIjJSQiIB8eHBsaGRkZGRgYGBcWFRQUExIRDw8PEBAPDg0MDAoJ' +
  'CAcFAwEAAP/9/v/+/fr49vTy8vHx8O7t6+rp6Ofn5uXk4+Lh4N/d3Nzb29rZ2djX1tbW1tXU09PT0tLS09LRz9DR0dHR0dDQ0NDPz8/OzczMzMvKysnJycnJ' +
  'xsbFxsbHyMjIyMjJycnJysrKysrKysvLy8zMzM3Nzc3Oz8/Q0dHS0tLS09PU1NXW1tfY2dra29vc3Nzd3d3e3t/g4OHh4uPj4+Tk5eXl5ubn5+jp6uvr7O3u' +
  '7/Dw8vPz9PX29vf5+vv8/v8CBAUGCAkJCQoLDAwLCwsMDA0MCgkJCQkJCQkJCQoKCgkJCQkJCQkJCAgICAgHBwcHBwYGBgYGBwcHBwcHBwcHCAgICQkKCgsL' +
  'CwsMDQ0NDg8PDxAQEBAQEA8QEBAQEA8PEBARERISEhIUFhYWFxcXGBkaGhoaGx0fICEiJCcpKScjISAfHh4dHBsaGhgXGBkZGBYUExISEhEQEBAPDg4MCgoK' +
  'CQgIBgQDAf///v39+vj39fTz8e/u7u7v7urn5uXk5OTj4+Lh4N7c29vc29rZ2NjY2NjX1tXU09HQz8/Pz8/Pz8/Qz87Ozs3Nzc7OzczLy8vKysnIyMjHx8fG' +
  'xsXEw8PCw8TFxsbGxsbHx8fIyMjIyMjIyMnJycnKysvLzMzNzs7Pz9DQ0dLS09TU1dbX2NjZ2trb29zc3N3d3t/f4ODh4eLi4uPj5OTk5ebm5+jo6erq6+zt' +
  '7u/w8fLy8/T19fb3+Pn7/f8BAgMFBgcHCAgJCQkICQgJCgkIBwYGBwcHBwcHBwcHBwcHBwcHBwcHBgYGBQUFBQUFBQUFBQYGBgYGBgYGBgYHBwgICAkKCgoK' +
  'CwsLDAwMDQ0ODg8QDw4PDw8ODg8PDw8PEBAQEBEREhMWFxcXGBkZGRkZGBkaGhsdHiAjJCUmJiQiIiIgHx4eHh0cGxsZGBcVFBMSEREREhEQDw8ODQ0MCgoL' +
  'CQkKCQcGBAIB/v37+Pf19PPy8O/u7u7u7ero5+bm5eTj4+Pi4d7d3Nvb29vb2dfX19fX1dTT0tDPzs3MzMzLy8zNzc3Ny8vKycnJycnJycnIyMfHx8bGxcXF' +
  'w8PDwsHBwcHCw8PExMTExcXFxcXFxcbFxsbHx8fIyMnJysrLzMzNzc7Pz9DR0tPT1NXW1tfY2NnZ2tvc3Nzd3d7e3t/f4ODh4eHi4+Pk5OXm5ufn5+jq6+3v' +
  '8PDw8fLy8/T19/j5+fr8/f4AAwQFBgcJCwwLCQgHBwYHBwYFAwMDBAQEBQUEBAQEBAQFBQUFBQQEAwMDAwIDAwMDAwMDBAQEBQUFBQUGBgcHCAgJCgkJCQkK' +
  'CwoKCwsMDQ0ODg4PEA8PEBAQDw8PEBAQERESEhITFRcXFxgYFhUVFRcYGBkbHBwcGhsdHyEiIB4eHh0cHBsbHB0dGxkXFhQTEhEQEBAQEREREA8ODg0NDAsL' +
  'CgkJCAgHBQIA/vv6+Pb18/Hw7+7u7e3s6uno5+bm5eTj4uLh4N/d3Nvb29vb2NXV1tbV1NTS0dDOzc3My8vKysvLy8vKycnJyMfGxsbGxsbGxsbGxcTExMTD' +
  'wsLBwMDAwMDBwcHBwcHCwsLCwsLDw8PExMTExcbGx8fIyMnJysrLzMzNzs/Q0dHS09PU1dbX2NjY2Nna29zc3N3d3t7e39/f4ODh4eLj5OXm5uXl5efq6+rq' +
  '6+3v8fP09fb29vb3+fr8/P3+AAIEBQcKDA0NCwgGBQQEBAIB////AAABAQEBAgICAgMDAwMDAgICAgICAQICAgICAgICAgIDAwQEBAUGBwgJCgoKCgsLCgsN' +
  'Dg4ODw8PDw8ODg4OEBERERISERAQERMUFRUVFRQUFRUUFRYVFRQTFBUWFxkbGxobGxobGxwcHBsaGhoZGhoZGhwcGhgWFBERERERERAQEA8QEA8ODg0MCwsJ' +
  'CAgHBgQDAf/+/Pr59/b08/Lw7+7u7e3q6Ojn5uXk4+Li4eDg397e3Nvb2trZ1tTU1dXU09LRz83NzczKycnIx8jIyMjJycjHx8fHx8bFxcXFxsbFxcXExMPD' +
  'w8PCwcC/v7/Av76/wMDAwMHBwcHCwsLDw8PDxMTFxcbGx8fIyMnKy8vMzc3Oz9DR0dLT1NXV1tbX2NjY2dna2tvc3N3e3t/g4OLk5eXm5+jo6erq6uvs7u/v' +
  '8PHy8vLy8vP09fX29vj5+vz9/wADBAUHCgsLCggFBAMCAQEA//7+////////AAAAAAAAAAEBAQEBAQEBAAEBAQEBAQEBAQEBAQIDBQcICgsLCwsLCwoLCwsN' +
  'DQ0MDQ0ODg4NDAwLCwsMDQ4PEBAQEhQWFhYWFRQUFRYWFRUVFhYWFhYWFhcXFxcYGRkaGhkYFxcXFxYXFxYVFxkZGRcVEg8PEBAQEBAQDxAQDw8ODQwLCgkI' +
  'BwYFAwH//vz7+vn39vXz8vHv7u3s6ujn5uXl5OPi4eHg4N/e3t3d3Nva2dnY1tXU0tHQz8/OzczMzMvJyMfHx8bHx8fIysnHxcXExcbGxsfHxsXFxcXEw8PD' +
  'wsLCwsHAv76+vr6/v7+/v8DAwMDBwcHBwsLCw8PExMXFxcbHyMjJysrLzMzNzc7P0NHS09PU1NXW19jZ2tvd3t/f39/g4OHh4uLj5OXm5+jp6err6+rq6uzu' +
  '7+/v8PHx8fLz8/T09fb3+fr8/gACAgMEBgcHBgMBAP/////////////////+/v7+/v7+/v7///////////////////8AAAABAgQGBwgICAkKCgoMDg4NDQ0M' +
  'DA0NDhAREhEREA8QDw8QEBAREhEREhMUFRcXFRQVFhYWFhcZGhoaGhoZGRgWFRYXGBgYGBcVFRUVFBQUFBQUFBQVFRQSEA4NDQ0NDg8PDw8PDg0NDAsKCQgG' +
  'BQUEAwIB//37+vj39fTy8O/t7Oro5uXl5OPi4eDg4ODf3t3c29rb29rZ2NjX1tXT0M7Nzc7OzczMy8rJyMfHx8bHx8fIysvJyMfIycnIycvKyMbGxsXEw8PC' +
  'w8PCwcDAv7++vr6+vr+/v7+/v7/AwMDAwcHBwsLDw8TExcbGx8fIycnKy8zMzc7Oz9HS09TW2NjY2dra29zc3d3d3t7f3+Dg4eHj5OXm5+fo6erq6uvr6+zu' +
  '7u7u7+/v8PDx8fLz9PX29/j5+/3+/wABAgMDAv/9/Pz8+/z9/f7+/v7////+/v79/fz8/Pv7/Pz9/f3+/v7+/v7+/v8AAQIDBAYHBwcHCAgICQsNDw8ODQwN' +
  'DQ4PEBESEhMSEhISExMTExMUFBQUFBMTFBcXFhUVFRQVFhYWFRYWFxcYFxYWFRUVFhYVFRQUExMTExMTFBUVFBQUFBQTEQ4MDQ4PEBAODQ0NDAsLCgkIBwYF' +
  'BQQDAgAA//37+fj39fPx7+7s6ujl5OPk4+Lh4eDf397d3Nva2djY2tnX1dXV1dPS0M7Pz8/OzczLysnIx8fHxsbGxcbGyMnKzM3NzMnGxsfHxsbGxsXEw8PD' +
  'w8LBwcC/v7+/vr6/v7+/v7+/v7+/wMDAwcHBwcLCw8PExcXGxsfIycvNzs/Pz8/R09XV1dfY2dna2tvb29va2trc3d/g4eHi4uPk5OTl5ufo6err7O3t7e7u' +
  '7u/w8PDw7/Dw8vPz8/T19vj5+vr7/f7////+/Pr5+fn4+Pn5+vr7+/v7/Pz8/Pz8/Pz8/Pz9/f7//wAA/////v7//wABAQICAwMDBAUGBwcICQoLDQ4ODQ0M' +
  'CwsMDQ4ODw8QEBARERISEhITExMTExISEhITExMTEhISEhISEhISExMUFBQUFBMSEhITExISERERERERERERERESEhEQDgwMDA0NDQwLCgoJCQkICAcHBgUF' +
  'BAMBAP79/Pr5+Pf19PLx7+7s6+jm5eTj4+Lh4N/e3dzc29rZ2NfW1tbU0tHS09LRz87Ozs3NzMvJyMjHx8bGxsbFxcXGx8nLztDPy8jGxcbFxcXFxcXExMTD' +
  'wsLCwcHBwcHBwcHBwcHBwcDAwMDAwMDAwcHBwcLCwsPExsjKzM3Oz9DR0dLU1NTU1NXW2NnZ2dra29vb3Nzc29zd3+Dh4uLj4+Tl5ebm5ubn5+jp6uvr6+zs' +
  '7e3u7u/v7+/w8PHx8PHz9Pb3+Pn6+vv7+vf19fb29vb29vb29/f39/f4+Pj5+fr6+/v8/Pz9/f3+/v7+/v7+/v//////////AAIDBAUGCAkKCgoLCwsLCwsK' +
  'CQkJCgsLCwsMDQ0NDg4PDw8QEBAQEBAQEREREREREBAPDw8QEBAPDg8QEBAQEBAQDw8QEREQDw8PDg4ODQwMDA0NDQwLCgkJCQgICAgIBwcHBgYGBgYFBQUE' +
  'AgD+/fz7+vn49/X08vHw7+7t6+nn5uXj4uHg397d3Nzb29rZ19bW1dXT0tDQ0NDPzs3NzMvKycnIx8fHxsbGxsbGxsbFxsjKysnHxsbGxsbFxcXFxcXFxcTD' +
  'xMTExMTExcXFxcXFxcXFxMPCwsLBwcHBwcHDxMbHyMnKysvMzs/Q0dPU1dXW19fY19fY2tvc3Nzc3Nvb29zc3Nzd3+Dg4ODg4eLi4+Tk5eXm5ufn6Onp6urq' +
  '6+zt7e3t7e3u7u7u7e7u7+7u7/Hz8/Pz8vHx8vP09PPz9PT09PT09PX19fb29/f3+Pj4+Pj4+Pj4+fn5+fr6+/z9/f7+/////wABAwQFBQYGBgYHBwcHBwcG' +
  'BgYGBgYHBwgICAkJCgoKCwwMDA0NDQ4ODw8PDw8PDw4NDA0NDQ0MDAwNDQ0NDAwMDAwNDQ0ODQ0MDAsLCwsLCwsLCgkIBwcGBgYGBQUFBQUFBAQEBAQDBAQD' +
  'AP78+/v6+fj39vTz8fDv7u7t7Ovp6Obk4+Lg393d3Nvb2tnY19fX1tXT0tHPzs7Ozs3My8rJyMjHx8bGxsbHx8jIx8fIycrJx8bGxsfHx8fGxsbGx8bGxsXF' +
  'xsbGxsbGxsbGxsbGxsbFxcXFxsfHx8fIyMjIycnJycrLy8zNzs/Q0dLS09TV1dXW1tfY2drb3Nzb29rb29vb3Nzc3N3d3d3d3t7f4ODh4eLj5OXm5ufo6err' +
  '6+zt7u7u7Ozs7u/w7+3r6+zt7e7u7u/v7+/v8PHx8vLy8vLy8vLy8vLy8vPz8/T09PT09PT09PT19fb3+fv7/P39/v7+/////v8AAQICAgICAgICAgICAwIC' +
  'AgEBAgIDBAQEBQUGBgYGBwgJCQoKCgsLDAwNDQ0NDQwMCwsLCwsLCwsLCwsLCwoKCgoKCgoLCwsLCgoJCQoKCgkIBwcGBgUEBAQEBAQEBAQDAwICAgEBAAAA' +
  '//79/Pv5+Pf29PLw7u3t7e3s7Ovq6Obl4+Lg397d3Nva2djX1tbW1tTT09LQz87Ozs3My8rJyMjHx8bGx8fHyMjJycrLzMvKycnJycnJycjHx8jJycjIx8fH' +
  'yMjHx8fHx8jIx8fHx8jIyMjIyMjJysrKy8vLysrKy8zMzM3Nzc7Nzc3Nz9DR0tLT09TW19jY2djY2dna2tvc3N3d3d3e3t7e3t7e39/g4eHh4uPk5ebo6uvs' +
  '7e/x8/Hu6ujo6uvs7Ovr6+vs7e3t7e7u7+/v7+/v8PDw8PDw8PHw8PDx8vLy8vHx8fHx8vLy8/X29/f39/f4+Pj4+Pj5+vr6+/v7+/z8/Pz8/P39/f3+/v//' +
  '/v3+/v8AAAEBAgICAwMEBAQFBgYHBwcICAkJCQkJCQkJCAgICAgICAgJCQkJCQkJCQkJCQkKCgsKCgkJCQkICAcHBgYGBQQEBAQEBAQEBAQDAgIBAQD//v7+' +
  '/v38+/r49/b08/Lx7+7s6urq6uno5+bl4+Lg397d3Nva2djX1tbW1tXU1NPS0c/Ozs3NzMvKycnIyMfHx8jIyMnJysvMzMvKycnKy8vLysrKysrKysrKysnI' +
  'ysnJycnJycnJycnJycnJycrKy8vLy8vLy8vLy8vLzM3Nzs7Ozs7Nzc3Oz9DR0dLS09TV1tbX19fX2NjZ2drb29zc3Nzc3d3e3t7e3+Dh4eLj5OXm5ufp6uvs' +
  '7e7w8e/s6efn6Onp6enp6erq6uvs7Ozs7e3u7u7u7u7u7u7u7u7u7u/v8PHx8fHw8PDw8PHx8fHy8fHx8vP09fX19fX19fX29vb29/f39/j4+Pn5+vr7+/v7' +
  '+/v7/P39/v7//wAAAAEBAgICAwMDBAQEBQUGBgYGBgYFBQUFBQUFBQYGBgcHBwcHBwcHBwgJCQoKCgoJCAgHBwYGBQUFBQUFBQUFBQUFBQQEAwMCAgEAAP/+' +
  '/v39+/n49vX09PPx8O/u7ezr6uno5uXk4+Lh4N/e3dzb2tnY19fX1tbV1NTT0tHQz87NzczMy8vLy8vLy8vLy8vLzMzLysjHx8jJysvLy8zMy8vLzMzLy8rK' +
  'y8vLy8vLy8vLy8vMzMvLy8vLy8vMzMzMzMvLzMzMzc3Nzc7Oz8/P0NDQ0dHR0tLT1NbW19fX19fY2NjZ2dra2tra2tra2tvc3d7f3+Dh4uPk5ebm5+fo6enq' +
  '6unp6erq6urp6Ofn5+jo6enp6enq6uvr6+vr7Ozs6+vr6urq6urr6+zt7u/v7+/u7u7u7u/v7+/u7e3u7/Dx8fHx8fHy8vPz8/T09PX19fX29vf39/f4+Pn5' +
  '+fn5+vr7+/z8/f39/v7+//8AAAEBAQECAgMDBAQEBAQDAwICAgMDAwQEBQUFBQUFBQYGBgYGBwgJCQkICAcHBwYFBQQEBAUFBQUFBgYGBQQEAwMCAgEAAP//' +
  '/v38+vn49vX08/Lx8O/u7ezr6uno5+Xk4+Li4eDf3t3c29rZ2djY2NfW1tXU1NPS0dDPzs7Ozs7Ozs7Ozs7Nzc3Nzc3My8rJysrLzM3Nzc3Nzc3Nzc3MzMzM' +
  'zs7Nzc3Nzc3Nzc3Nzc3Nzc7Ozs7Ozs7Ozs7Ozs7Ozs/Pz9DQ0NHR0dLS0tLT09TU1dbX19fX19fY2NjY2dna2tvb29zc3N3d3t/g4ODh4eLj5OTl5eXl5ubm' +
  '5ubm5eXl5eXl5eXl5eXl5ubn5+fn6Ojp6enp6eno6Ojo5+fn5+fn5+jo6enq6urr6+zs7Ozs7O3t7u7v8PDw8PDx8fHy8vPz8/Pz9PT09PT09fX19fb29vb2' +
  '9/f39/j4+fn5+fn6+vr6+/v8/f3+/v//AAABAgIDAwMCAgIBAQECAgICAgICAgICAgMDAwMDBAUFBgYFBQUFBAQEBAMEBAQEBQUFBQUFBAMCAgEBAP////79' +
  '/Pv6+Pf29fXz8vHx8O/u7ezr6+ro5+bl5OPi4uHg39/e3dzb2tnZ2NjY19fW1dTT0tLR0dHR0dHQ0NDQ0M/Pzs/Q0dPT0tHQzs7Ozs/Pzs7Ozs7Ozs7Ozs7O' +
  '0NDQ0NDPz8/Pz8/Pz8/Pz8/Pz8/P0NDQ0NDQ0dHR0tLS0tLT09PT09PU1NTV1dXW1tbW1tbX19fY2dna2tvb3Nzd3d3e3t/f3+Dg4eHi4uLi4uLi4+Pj5OTk' +
  '5OTk5OPj4+Pj4+Pk5OPj4+Tk5OXl5eXm5ufn5+fn5+fn5+fn5+fo6Onp6eno6Ojp6uvs7Ozs7e3t7u/v7+/v7+/w8fLz9PT09PT19fX19vb29vb29vb29vX1' +
  '9fX29vb29vf39/f39/f4+Pj5+fr6+/v8/f7/AAABAQEBAQEAAAD///////////////////8AAAAAAQEBAQEBAQEBAQEBAQICAgICAgEBAAD///79/fz8+/r6' +
  '+fj39vX08/Lx8PDv7u3t7Ovr6uno5+bm5eTj4uHh4N/f3t3c29rZ2NfX2NjX19bV1NTU1NTU1NTU1NTU1NTU1dXW19jY19bU09PS0tLR0dHR0dHR0NDQ0NDQ' +
  '09PS0tLS0tLS0tHR0tLS0tLS0tLS0tLS0tLS0tLT09TU1NTU1NTV1dXV1tbW1tbW1tfX19fX2NjY2dna2trb29zc3d3e3+Dg4eHi4uPj4+Pi4uLi4uLj4+Pj' +
  '4+Pj4+Pj4+Pj4+Tk5OTk5OTk5eXm5ubm5ubm5ubm5+jo6erq6+vs7Ozr6+vr6+vs7O3t7u7u7u/v7+/v7u7u7u7v8PDx8vLy8vPz8/T09PT09PT09PT09PT0' +
  '8/Pz8/T09PT09PX19fb29vX19fX29vf4+vv7/P39/v7+/v7+/v79/f38/Pv7+/v7+/v7+/v8/Pz8/f39/f39/f39/f7+/v7+/f38/Pv7+vr6+fn4+Pf39vb1' +
  '9fT08/Lx8fDv7u7t7Ozr6urp6ejn5+bl5OTj4uHh4ODf3t7d3Nvb2tnZ2dnZ2dnY2NfX19fX19jY2NjY2NjZ2drb29zc3Nva2tnZ2NjX19bW1dTU1NPT09PT' +
  '1NPT09PT09PU1NTU09PT09TU1NTU1NTU09PT09TU1NTV1dXV1tbW19fX19fX2NjY2NjZ2dnZ2dnZ2tra29vc3Nzc3N3d3t7f4ODh4eLi4uLi4+Pj5OTk5OTk' +
  '5OTk5OPj4+Pj4+Pj5OTl5ebm5ufn6Ojo6Ojn5+bm5ufn6Onp6enp6enp6enq6uvr7O3t7u7u7u7u7u7u7e3t7e7u7u7v7+/w8PDx8fHx8vLy8vLy8vLy8vLy' +
  '8fHx8fHx8fLy8vLz8/P09PT09PT09PX19vf3+Pn5+fr6+vr6+vr6+fn5+fj4+Pj4+fn5+fn5+fn6+vr6+fn5+fn6+vr6+vr6+fn4+Pf39vb29fX09PPz8/Ly' +
  '8fHw8O/v7u7t7ezs6+rq6unp6Ojn5ubl5OTj4uLh4N/f3t3d3dzc3Nzb29vb29va2tra2tra2tra2tra2tvb29zc3d3e3t7e3t7e3dzb2tnX19bW1tbW1tXV' +
  '29rZ2djY2NnZ2dnZ2NjX19fW1tbW1tbW1tbW1dXV1dbW1tfX19jY2NjZ2dna2trb29ra2tra2tvb3N3d3t7e3t7e3t3d3t7f4ODh4uLj4+Pj5OTk5eXl5ubm' +
  '5uXl5OTj4+Li4uLj4+Pk5OXl5ufn6Onp6urp6ejo5+fn5+fn5+fo5+fn5+fn5+jp6uvt7u7v7+/u7u7t7e3t7u7u7+/v7+/v7+/v8PDw8PDw8PDw8PDw8PDw' +
  '8fHx8fDw8PDw8PDx8fHy8vLy8vLy8vLz8/P09PT19fX29vb29vf39/f39/b29vb29vb29vb29vb29vb29vb29vb29vX19fX19fX09PTz8/Ly8vHx8PDw7+/u' +
  '7u3t7Ozs6+vr6urq6eno6Ojn5+bm5uXk5OPj4uLh4ODg39/e3t7d3d3d3d3d3Nzc3Nzc3Nzb29vb3Nzc3Nzb29vb29vb3Nzc3d3c3Nvb2tra29vc3d3e3t3c' +
  '39/e3t7e3t7e3t3d3d3d3d3c3Nzc3Nzb29vb29vb29vc3N3d3t7f3+Dg4ODg4ODf397e3t7e3t/f4ODh4eHh4eHg4ODg4ODg4eHi4+Pk5OTk5OTk5OPj4+Pj' +
  '4+Pj4+Pj4+Pj4+Pj5OTl5ebm5+jo6enp6enp6enp6Ojo6Ojn5+fn5ubm5uXl5ubm5+jo6err6+zs7O3t7e3t7e3t7e3t7u7u7u7u7u7u7u7u7u7u7u7u7u7u' +
  '7u7u7u7u7u7u7u/v7+/w8PDw8PDw8PDw8PDw8fHx8fLy8vLy8vLy8vLy8vLy8vLy8vLx8fHx8fHx8fHx8fHx8fHw8PDw8O/v7+/v7u7u7u7t7e3s7Ozs6+vr' +
  '6urq6enp6ejo6Ojn5+fm5uXl5eTk5OPj4+Li4uHh4eDg4ODg39/f39/f3t7e3t7e3t7d3d3d3d3d3d3d3d3d3Nzc3Nzc3Nzc3Nzd3d3d3t7e3t/f39/f39/f' +
  '4ODg4ODg4ODg4ODg4OHh4eHh4eHh4eHg4ODg4ODg4ODg4ODh4eHh4eHh4eHh4eHh4eHh4eLi4uLi4uPj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pk5OTk5OTk5OTk5OPj' +
  '4+Pj4+Pk5OTk5eXl5ebm5ubn5+fn5+jo6Ojo6Ojo6Ojn5+fn5+bm5ubm5ubm5ubm5+fn6Ojo6enp6urq6urq6urq6urq6urq6urq6urq6urq6urq6urq6urq' +
  '6urq6urq6+vr6+vr7Ozs7Ozs7Ozs7Ozs7Ozt7e3t7e3u7u7u7u7u7u7u7u7t7e3t7e3t7e3t7ezs7Ozs7Ozs7Ovr6+vr6+rq6urq6urq6unp6enp6ejo6Ojo' +
  '6Ofn5+fn5ubm5uXl5eXk5OTk5OPj4+Pi4uLi4uLi4eHh4eHh4eHh4ODg4ODg4ODg4ODf39/f39/f39/f39/f39/f39/f39/f39/f39/f39/f39/g4ODg4ODg' +
  '4uLi4+Pj4+Pj4+Pj4+Pj4+Pk5OTk5OPj4+Pj4+Pj4+Pj4+Pj4+Li4uLi4uLi4uLi4uLi4uLi4uLi4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj5OTk5OTk' +
  '5OTk5OTk5OXl5eXl5eXl5eXl5ubm5ubm5ubm5ubm5ubm5uXl5eXl5eXl5eXl5ubm5ubm5ubm5+fn5+fn5+fn5+fn5+fn5+fn5+fn5+fn5+fn5+fn5+fn5+fn' +
  '5+fn5+fn6Ojo6Ojo6Ojo6Ojo6Ojo6Onp6enp6enp6enp6enp6enp6enp6enp6enp6eno6Ojo6Ojo6Ojo6Ofn5+fn5+fn5+fn5+fn5+fn5+bm5ubm5ubm5uXl' +
  '5eXl5eXl5OTk5OTk5OTk4+Pj4+Pj4+Pj4+Pi4uLi4uLi4uLi4uLi4uHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4uLi4uLi' +
  '4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLh4eHh4eHh4eHh4eHh4eHh4eHi4uLi4uLi4uLi4uLi4uLi4uLi' +
  '4uLi4uLi4uLi4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Tk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk' +
  '5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTj4+Pj4+Pj4+Pj4+Pj4+Pj' +
  '4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi' +
  '4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi' +
  '4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi' +
  '4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi' +
  '4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi';
// END EGM96 GRID
