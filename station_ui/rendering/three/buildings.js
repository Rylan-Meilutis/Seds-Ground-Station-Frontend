// 3D buildings for the map tab's 3D view and the 3D flight replay: the station's offline
// OpenStreetMap footprints (GET /api/buildings, docs/backend-contract.md "3D buildings"), extruded
// and stood on the terrain. Only the station's high-detail regions have buildings; elsewhere the
// reply has no tiles and nothing is drawn. Nothing here knows any region: it draws what the
// station sends. The station markers that stand among the buildings (the ground station, RRLS and
// pad models, stationModel, and the height they stand at, markerStandHeight) are built here too.
//
// Tile encodings (one z15 tile, base64 in the reply). The app asks for `encoding=gs26-bldg-v2`;
// a station that predates it answers v1, and a v2 reply mixes both tile kinds:
// - `GSB1` (gs26-bldg-v1): varint count, then per building varint top and base (decimetres above
//   ground), varint point count and zigzag-varint (dx, dy) deltas in tile units (0..extent across
//   the tile, x east, y south).
// - `GSB2` (gs26-bldg-v2): the same, followed by one appearance record per building, in order: a
//   flags byte, then one byte for each field whose bit is set (bit 0 kind, 1 levels, 2 roof levels,
//   3 wall material, 4 roof material, 5 roof shape) and three bytes (R, G, B) each for bit 6 (wall
//   colour) and bit 7 (roof colour). The code tables are KINDS, WALL_MATERIALS, ROOF_MATERIALS
//   and ROOF_SHAPES below.
//
// Look: walls get a procedural facade (FACADES: brick, concrete, glass, metal, wood, plaster, stone
// and window-less sheds, barns and outbuildings) picked from the wall material, else inferred from
// the building type or its size, tinted with its colour, with one row of windows per level
// (`building:levels`, else about 3.2 m per storey) and window bays a few metres wide whatever the
// wall's length. Roofs show the satellite imagery the ground is draped with, projected by position
// (the terrain's own texture: no second download); where that imagery has no tile, or there is no
// imagery, the roof's material texture tinted with its colour. Tagged or typical pitched roofs
// (gabled, hipped, pyramidal) are built on four-cornered and convex footprints. Every facade is one
// layer of a single texture array generated here at startup (no image is downloaded or shipped).
// Buildings are lit by the scene's lights (the terrain's TERRAIN_LIGHT sky and low sun) like the
// ground, and fogged like it.
//
// Phones: one merged mesh (one draw call) per tile, built lazily nearest the view first, a few per
// frame; tiles beyond a radius around the view centre are hidden and far ones freed; the layer
// hides when zoomed far out.
export const BUILDINGS_DEFAULTS = Object.freeze({
  radius_m: 6000,          // what the app requests around the pad
  maxBuildings: 40000,     // per request (the station caps the reply)
  lowPowerMaxBuildings: 15000,
  showWithin_m: 4500,      // tiles drawn within this distance of the view centre
  lowPowerShowWithin_m: 3500,
  hideAbove_m: 16000,      // camera distance above which the layer hides
  lowPowerHideAbove_m: 12000,
  buildPerUpdate: 6,       // tile meshes built per rendered frame
});
/** What the app asks the station for (it answers v1 when it predates v2). */
export const BUILDINGS_ENCODING = 'gs26-bldg-v2';
export const BUILDINGS_ENCODINGS = Object.freeze(['gs26-bldg-v1-base64', 'gs26-bldg-v2-base64']);
// Appearance codes (index = the byte on the wire; 0 = not tagged). The station's
// map_downloader/src/buildings/appearance.rs keeps the same tables.
export const KINDS = Object.freeze(['', 'house', 'residential', 'commercial', 'industrial', 'civic', 'religious', 'outbuilding', 'farm', 'parking', 'greenhouse', 'roof']);
export const WALL_MATERIALS = Object.freeze(['', 'brick', 'concrete', 'glass', 'metal', 'wood', 'plaster', 'stone']);
export const ROOF_MATERIALS = Object.freeze(['', 'tiles', 'concrete', 'metal', 'asphalt', 'slate', 'glass', 'grass', 'wood', 'gravel', 'stone', 'thatch']);
export const ROOF_SHAPES = Object.freeze(['', 'flat', 'gabled', 'hipped', 'pyramidal', 'skillion', 'dome', 'gambrel', 'mansard', 'half-hipped', 'round', 'onion', 'cone', 'saltbox', 'sawtooth']);

/** The facade texture array's layers (walls first, then the roof materials used without imagery). */
export const FACADES = Object.freeze(['plaster', 'brick', 'concrete', 'glass', 'metal', 'wood', 'stone', 'plain', 'shed', 'barn',
  'roof-asphalt', 'roof-tiles', 'roof-metal', 'roof-flat', 'roof-slate', 'roof-grass']);
const LAYER = Object.freeze(Object.fromEntries(FACADES.map((name, i) => [name, i])));
/** Texels per layer side: one storey high and one window bay wide. */
export const FACADE_SIZE = 128;
/** Metres per window bay across a wall (the texture repeats once per bay). */
export const BAY_M = Object.freeze({plaster: 3, brick: 3, concrete: 3.6, glass: 3, metal: 4, wood: 3, stone: 3, plain: 4, shed: 4, barn: 4});
/** Storey height used when the station gives no level count. */
export const STOREY_M = 3.2;
/** Metres per repeat of a roof material texture. */
export const ROOF_TILE_M = 4;
/** Untagged colours (sRGB) of each wall facade and roof material. */
export const WALL_TINT = Object.freeze({plaster: 0xe9e0cf, brick: 0xa8604a, concrete: 0xc4bfb5, glass: 0x9aa9b4, metal: 0xb4b9bd, wood: 0xdcd2bf, stone: 0xcdbfa3, plain: 0xd8d0c0, shed: 0xaab0b5, barn: 0x9a503d});
export const ROOF_TINT = Object.freeze({tiles: 0xa5583d, concrete: 0xb3b0a9, metal: 0x8f979e, asphalt: 0x5e6166, slate: 0x515864, glass: 0x9aa9b4, grass: 0x6b8748, wood: 0x7a6047, gravel: 0xa09b92, stone: 0x857e74, thatch: 0xb09a64, flat: 0xa8a7a2});
const ROOF_LAYER = Object.freeze({tiles: 'roof-tiles', concrete: 'roof-flat', metal: 'roof-metal', asphalt: 'roof-asphalt', slate: 'roof-slate', glass: 'glass', grass: 'roof-grass', wood: 'barn', gravel: 'roof-flat', stone: 'roof-slate', thatch: 'roof-grass', flat: 'roof-flat'});
/** Facades a building type is drawn with (one picked per building, steadily). */
const KIND_WALLS = Object.freeze({house: ['wood', 'plaster', 'brick'], residential: ['brick', 'plaster', 'concrete'], commercial: ['glass', 'concrete', 'brick'],
  industrial: ['shed', 'metal', 'concrete'], civic: ['brick', 'concrete', 'stone'], religious: ['stone', 'brick'], outbuilding: ['plain', 'shed', 'barn'],
  farm: ['barn', 'shed'], parking: ['concrete'], greenhouse: ['glass'], roof: ['plain']});
const PITCHED_KINDS = new Set(['house', 'farm', 'religious']);
const MAGIC_V1 = [0x47, 0x53, 0x42, 0x31], MAGIC_V2 = [0x47, 0x53, 0x42, 0x32]; // GSB1, GSB2

function base64Bytes(text) {
  if (typeof atob === 'function') {const s = atob(text), b = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i); return b;}
  return new Uint8Array(Buffer.from(text, 'base64'));
}

/**
 * Decodes one gs26-bldg-v1 or -v2 tile: [{height_m, min_height_m, ring: Int32Array [x0, y0, x1, y1, ...],
 * look}], look = {kind, levels, roofLevels, wall, roof, shape, wallColour, roofColour} (names from the
 * code tables, colours [r, g, b] or null) for a v2 tile, null for v1. Null when malformed.
 */
export function decodeBuildingsTile(bytes) {
  try {
    if (!(bytes instanceof Uint8Array) || bytes.length < 5) return null;
    const v2 = MAGIC_V2.every((m, i) => bytes[i] === m);
    if (!v2 && MAGIC_V1.some((m, i) => bytes[i] !== m)) return null;
    let at = 4;
    const varint = () => {
      let v = 0, mul = 1;
      for (let i = 0; i < 8; i++) {
        if (at >= bytes.length) throw Error('truncated');
        const b = bytes[at++]; v += (b & 0x7f) * mul;
        if (b < 0x80) return v;
        mul *= 128;
      }
      throw Error('varint');
    };
    const unzig = v => (v % 2 ? -(v + 1) / 2 : v / 2);
    const count = varint();
    if (count > 1e6) return null;
    const out = new Array(count);
    for (let i = 0; i < count; i++) {
      const top = varint() / 10, base = varint() / 10, n = varint();
      if (n < 3 || n > 512) return null;
      const ring = new Int32Array(n * 2);
      let x = 0, y = 0;
      for (let k = 0; k < n; k++) {x += unzig(varint()); y += unzig(varint()); ring[2 * k] = x; ring[2 * k + 1] = y;}
      out[i] = {height_m: top, min_height_m: Math.min(base, top), ring, look: null};
    }
    if (v2) {
      const byte = () => {if (at >= bytes.length) throw Error('truncated'); return bytes[at++];};
      const rgb = () => [byte(), byte(), byte()];
      for (let i = 0; i < count; i++) {
        const f = byte(), field = bit => (f & (1 << bit) ? byte() : 0);
        const kind = field(0), levels = field(1), roofLevels = field(2), wall = field(3), roof = field(4), shape = field(5);
        out[i].look = {kind: KINDS[kind] || '', levels, roofLevels, wall: WALL_MATERIALS[wall] || '', roof: ROOF_MATERIALS[roof] || '',
          shape: ROOF_SHAPES[shape] || '', wallColour: f & 64 ? rgb() : null, roofColour: f & 128 ? rgb() : null};
      }
    }
    return at === bytes.length ? out : null;
  } catch {return null;}
}

/** Decodes a `gs26.buildings` reply (v1 or v2); null when unavailable or malformed. Bad tiles are skipped. */
export function decodeBuildingsDoc(doc) {
  try {
    if (typeof doc === 'string') doc = JSON.parse(doc);
    if (!doc || doc.available !== true || doc.format !== 'gs26.buildings' || doc.version !== 1 || !BUILDINGS_ENCODINGS.includes(doc.encoding)) return null;
    const z = doc.tile_zoom, extent = doc.extent;
    if (!Number.isInteger(z) || z < 1 || z > 22 || !(extent > 0) || !Array.isArray(doc.tiles)) return null;
    const tiles = [];
    let count = 0, styled = 0;
    for (const t of doc.tiles) {
      if (!Number.isInteger(t?.x) || !Number.isInteger(t?.y) || typeof t.data !== 'string') continue;
      const buildings = decodeBuildingsTile(base64Bytes(t.data));
      if (!buildings) continue;
      tiles.push({x: t.x, y: t.y, buildings}); count += buildings.length;
      if (buildings[0]?.look) styled += buildings.length;
    }
    return {z, extent, tiles, count, styled, truncated: doc.truncated === true, attribution: typeof doc.attribution === 'string' ? doc.attribution : ''};
  } catch {return null;}
}

/** Tile corner (fractional tile coordinates) to [lat, lon]. */
export function tileToGps(z, tx, ty) {
  const n = 2 ** z;
  return [Math.atan(Math.sinh(Math.PI * (1 - 2 * ty / n))) * 180 / Math.PI, tx / n * 360 - 180];
}

/**
 * Local x/z of a tile's four corners (toLocal(lat, lon) -> [x, y, z]); returns a bilinear map
 * from tile units to local metres. Over one z15 tile (~1 km) the mercator-to-local error is
 * well under a centimetre.
 */
export function tileFrame(z, x, y, extent, toLocal) {
  const c = [[0, 0], [1, 0], [0, 1], [1, 1]].map(([u, v]) => {const [la, lo] = tileToGps(z, x + u, y + v); return toLocal(la, lo);});
  if (c.some(p => !p)) return null;
  const [p00, p10, p01, p11] = c;
  const map = (qx, qy) => {
    const u = qx / extent, v = qy / extent, a = (1 - u) * (1 - v), b = u * (1 - v), d = (1 - u) * v, e = u * v;
    return [a * p00[0] + b * p10[0] + d * p01[0] + e * p11[0], a * p00[2] + b * p10[2] + d * p01[2] + e * p11[2]];
  };
  const centre = map(extent / 2, extent / 2), corner = map(0, 0);
  return {map, centre, radius: Math.hypot(corner[0] - centre[0], corner[1] - centre[1])};
}

// ---------------------------------------------------------------- facade textures

/** A steady pseudo-random number in [0, 1) for integers (texel noise, per-building picks). */
export function hash01(a, b = 0, c = 0) {
  let h = Math.imul(a | 0, 374761393) ^ Math.imul(b | 0, 668265263) ^ Math.imul(c | 0, 2147483647);
  h = Math.imul(h ^ (h >>> 13), 1274126177); h ^= h >>> 16;
  return (h >>> 0) / 4294967296;
}

/**
 * The facade texture array as RGBA bytes: FACADES.length layers of FACADE_SIZE^2 texels, row 0 at
 * the foot of the storey. RGB is the pattern (near white where the tint shows), alpha how much
 * of the tint applies: 255 on walls and roofs, 0 on window glass and frames (never tinted).
 */
export function facadePixels(size = FACADE_SIZE) {
  const out = new Uint8Array(FACADES.length * size * size * 4);
  const s = size, f = v => Math.max(0, Math.min(255, Math.round(v)));
  for (let layer = 0; layer < FACADES.length; layer++) {
    const name = FACADES[layer], base = layer * s * s * 4;
    const put = (x, y, r, g, b, a = 255) => {const i = base + (y * s + x) * 4; out[i] = f(r); out[i + 1] = f(g); out[i + 2] = f(b); out[i + 3] = f(a);};
    const grey = (x, y, v, a = 255) => put(x, y, v, v, v, a);
    // One window per bay: glass with a sky gradient, a light frame and a sill (untinted).
    const win = (x0, x1, y0, y1) => (x, y) => {
      if (x < x0 * s || x >= x1 * s || y < y0 * s || y >= y1 * s) return false;
      const fx = (x - x0 * s) / ((x1 - x0) * s), fy = (y - y0 * s) / ((y1 - y0) * s), edge = Math.min(x - x0 * s, (x1 * s) - 1 - x, y - y0 * s, (y1 * s) - 1 - y);
      if (edge < 2) {put(x, y, 226, 223, 214, 0); return true;}
      const bar = Math.abs(fx - 0.5) * (x1 - x0) * s < 1;
      if (bar) {put(x, y, 214, 211, 203, 0); return true;}
      const glint = (fx + fy * 0.6) % 0.7 < 0.08 ? 22 : 0, n = hash01(x, y, 77) * 8;
      put(x, y, 38 + fy * 34 + glint + n, 52 + fy * 40 + glint + n, 66 + fy * 46 + glint + n, 0);
      return true;
    };
    const sill = (x0, x1, y) => (x, yy) => yy >= y * s - 3 && yy < y * s && x >= x0 * s - 2 && x < x1 * s + 2;
    const houseWin = win(0.32, 0.68, 0.3, 0.8), houseSill = sill(0.32, 0.68, 0.3);
    for (let y = 0; y < s; y++) for (let x = 0; x < s; x++) {
      const n = hash01(x, y, layer) - 0.5;
      switch (name) {
        case 'plaster': case 'plain': {
          if (name === 'plaster' && (houseWin(x, y))) break;
          if (name === 'plaster' && houseSill(x, y)) {grey(x, y, 238); break;}
          grey(x, y, (y < 6 && name === 'plain' ? 200 : 232) + n * 12);
          break;
        }
        case 'brick': {
          if (houseWin(x, y)) break;
          if (houseSill(x, y) || (y >= 0.8 * s && y < 0.8 * s + 5 && x >= 0.3 * s && x < 0.7 * s)) {put(x, y, 236, 230, 218, 0); break;}
          // Courses of about 15 cm; the mortar mostly takes the tint too, so a wall far away
          // averages to its brick colour rather than to pink.
          const row = Math.floor(y / 6), off = row % 2 ? 7 : 0, col = Math.floor((x + off) / 14);
          const mortar = y % 6 === 5 || (x + off) % 14 === 13;
          grey(x, y, mortar ? 236 : 200 + (hash01(col, row, 5) - 0.5) * 34 + n * 8, mortar ? 170 : 255);
          break;
        }
        case 'concrete': {
          if (win(0.12, 0.88, 0.32, 0.86)(x, y)) break;
          const joint = x < 2 || y < 2 || (y >= 0.9 * s && y < 0.9 * s + 2);
          grey(x, y, (joint ? 175 : 222) + n * 10 + (hash01(Math.floor(x / 32), Math.floor(y / 32), 9) - 0.5) * 10);
          break;
        }
        case 'glass': {
          const mull = x % (s / 2) < 3, transom = y < 5;
          if (mull || transom) {grey(x, y, 214 + n * 6); break;}
          const fy = y / s, sweep = ((x / s + fy * 0.5) % 1) < 0.18 ? 26 : 0;
          put(x, y, 70 + fy * 60 + sweep + n * 6, 95 + fy * 62 + sweep + n * 6, 115 + fy * 66 + sweep + n * 6, 90);
          break;
        }
        case 'metal': case 'shed': {
          if (name === 'metal' && y >= 0.55 * s && y < 0.78 * s && x % 32 > 3) {
            const fy = (y - 0.55 * s) / (0.23 * s);put(x, y, 44 + fy * 30, 58 + fy * 34, 70 + fy * 40, 0); break;
          }
          grey(x, y, 214 + 26 * Math.sin(x / 8 * Math.PI * 2) * (x % 8 < 2 ? 1 : 0.35) + n * 6);
          break;
        }
        case 'wood': {
          if (houseWin(x, y)) break;
          if (houseSill(x, y)) {put(x, y, 240, 238, 232, 0); break;}
          const lap = y % 6, v = lap === 0 ? 168 : 236 - lap * 3;
          grey(x, y, v + n * 8);
          break;
        }
        case 'barn': {
          const gap = x % 11 === 0;
          grey(x, y, (gap ? 150 : 214 + (hash01(Math.floor(x / 11), 0, 13) - 0.5) * 30) + n * 10);
          break;
        }
        case 'stone': {
          if (houseWin(x, y)) break;
          if (houseSill(x, y)) {put(x, y, 232, 226, 214, 0); break;}
          const row = Math.floor(y / 16), w = 18 + Math.floor(hash01(row, 3, 21) * 16), col = Math.floor((x + row * 7) / w);
          const mortar = y % 16 < 2 || (x + row * 7) % w < 2;
          grey(x, y, mortar ? 236 : 198 + (hash01(col, row, 11) - 0.5) * 40 + n * 10);
          break;
        }
        case 'roof-asphalt': {
          const row = Math.floor(y / 8), off = row % 2 ? 6 : 0, tab = Math.floor((x + off) / 12);
          const line = y % 8 === 0 || ((x + off) % 12 === 0 && y % 8 < 5);
          grey(x, y, line ? 150 : 205 + (hash01(tab, row, 31) - 0.5) * 40 + n * 22);
          break;
        }
        case 'roof-tiles': {
          const row = Math.floor(y / 10), off = row % 2 ? 6 : 0, u = ((x + off) % 12) / 12;
          grey(x, y, y % 10 === 0 ? 150 : 165 + 75 * Math.sin(u * Math.PI) + n * 10);
          break;
        }
        case 'roof-metal': grey(x, y, (x % 16 < 2 ? 245 : 210) + n * 6); break;
        case 'roof-flat': grey(x, y, 222 + n * 26 + (x % 64 === 0 || y % 64 === 0 ? -30 : 0)); break;
        case 'roof-slate': {
          const row = Math.floor(y / 7), off = row % 2 ? 5 : 0, slate = Math.floor((x + off) / 10);
          grey(x, y, y % 7 === 0 || (x + off) % 10 === 0 ? 150 : 200 + (hash01(slate, row, 41) - 0.5) * 36 + n * 8);
          break;
        }
        case 'roof-grass': grey(x, y, 190 + n * 90 + (hash01(x >> 3, y >> 3, 51) - 0.5) * 40); break;
      }
    }
  }
  return out;
}

/** The facade texture array (one texture for every building and roof material). */
export function facadeTexture(T, pixels = facadePixels(FACADE_SIZE)) {
  const tex = new T.DataArrayTexture(pixels, FACADE_SIZE, FACADE_SIZE, FACADES.length);
  tex.format = T.RGBAFormat; tex.type = T.UnsignedByteType; tex.colorSpace = T.SRGBColorSpace;
  tex.wrapS = tex.wrapT = T.RepeatWrapping; tex.magFilter = T.LinearFilter; tex.minFilter = T.LinearMipmapLinearFilter;
  tex.generateMipmaps = true; tex.anisotropy = 4; tex.needsUpdate = true;
  return tex;
}

// ---------------------------------------------------------------- appearance

/** sRGB [r, g, b] bytes (or a 0xRRGGBB number) to linear 0..255 tint bytes, scaled by `k`. */
function tintBytes(T, colour, k = 1) {
  const c = Array.isArray(colour) ? new T.Color(colour[0] / 255, colour[1] / 255, colour[2] / 255) : new T.Color(colour);
  if (Array.isArray(colour)) c.convertSRGBToLinear();
  return [c.r, c.g, c.b].map(v => Math.max(0, Math.min(255, Math.round(Math.min(1, v * k) * 255))));
}

/**
 * How one building is drawn: {wall, wallTint, roof, roofTint, shape, levels, roofHeight_m}.
 * wall/roof are FACADES names; tints are sRGB numbers or [r, g, b]. Untagged buildings are inferred
 * from their type, else their size (tall: glass and concrete; large and low: sheds; small: houses),
 * picked steadily per building (`seed`) so neighbours differ.
 */
export function buildingStyle(b, area_m2, corners, seed = 0) {
  const look = b.look || {}, height = Math.max(0.5, b.height_m - (b.min_height_m || 0));
  let kind = look.kind || '';
  if (!kind) kind = b.height_m >= 25 ? 'tall' : area_m2 >= 2500 && b.height_m <= 14 ? 'big' : area_m2 <= 30 ? 'tiny' : area_m2 <= 200 && b.height_m <= 10 ? 'small' : 'mid';
  const inferred = {tall: ['glass', 'concrete'], big: ['shed', 'concrete', 'metal'], tiny: ['plain'], small: ['wood', 'plaster', 'brick'], mid: ['brick', 'plaster', 'concrete']};
  const choices = KIND_WALLS[kind] || inferred[kind] || ['plaster'];
  let wall = look.wall || choices[Math.floor(hash01(seed, 7) * choices.length) % choices.length];
  if ((kind === 'outbuilding' || kind === 'farm') && look.wall) wall = look.wall === 'wood' ? 'barn' : look.wall === 'metal' ? 'shed' : look.wall;
  let shape = look.shape || '';
  if (!shape) shape = corners === 4 && ((PITCHED_KINDS.has(kind) && area_m2 < 600) || ((kind === 'small' || kind === 'residential') && area_m2 < 250)) ? 'gabled' : 'flat';
  const pitched = !['flat', 'sawtooth', 'skillion', ''].includes(shape);
  const roofMat = look.roof || (pitched ? 'asphalt' : 'flat');
  // A steady 0.9-1.06 brightness per building, so a street of untagged houses is not one colour.
  const jitter = 0.9 + hash01(seed, 19) * 0.16;
  return {kind, wall, wallTint: look.wallColour || WALL_TINT[wall], roof: ROOF_LAYER[roofMat] || 'roof-flat', roofTint: look.roofColour || ROOF_TINT[roofMat] || ROOF_TINT.flat,
    shape, levels: look.levels || 0, roofLevels: look.roofLevels || 0, jitter, height};
}

// ---------------------------------------------------------------- geometry

/** Merged attribute arrays of one tile (one draw call): position, normal, uv, tint, look. */
class TileBuffers {
  constructor() {this.pos = []; this.nor = []; this.uv = []; this.tint = []; this.look = []; this.idx = [];}
  vertex(p, n, uv, tint, layer, roof) {
    this.pos.push(p[0], p[1], p[2]); this.nor.push(n[0], n[1], n[2]); this.uv.push(uv[0], uv[1]);
    this.tint.push(tint[0], tint[1], tint[2]); this.look.push(layer, roof);
    return this.pos.length / 3 - 1;
  }
  /** A triangle facing `n` (wound counter-clockwise seen from that side). */
  tri(a, b, c, n) {
    const P = i => [this.pos[i * 3], this.pos[i * 3 + 1], this.pos[i * 3 + 2]], A = P(a), B = P(b), C = P(c);
    const u = [B[0] - A[0], B[1] - A[1], B[2] - A[2]], v = [C[0] - A[0], C[1] - A[1], C[2] - A[2]];
    const cx = u[1] * v[2] - u[2] * v[1], cy = u[2] * v[0] - u[0] * v[2], cz = u[0] * v[1] - u[1] * v[0];
    if (cx * n[0] + cy * n[1] + cz * n[2] < 0) this.idx.push(a, c, b); else this.idx.push(a, b, c);
  }
}

const unit3 = v => {const l = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l];};
function faceNormal(a, b, c) {
  const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
  const n = unit3([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]);
  return n[1] < 0 ? n.map(x => -x) : n;
}
function convex(pts) {
  let sign = 0;
  for (let i = 0; i < pts.length; i++) {
    const a = pts[i], b = pts[(i + 1) % pts.length], c = pts[(i + 2) % pts.length];
    const cr = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
    if (Math.abs(cr) < 1e-9) continue;
    if (sign && Math.sign(cr) !== sign) return false;
    sign = Math.sign(cr);
  }
  return true;
}

/**
 * A pitched roof over pts ([x, z], wound with negative x/z area) between eave and top:
 * {faces: [[p3...]] (roof planes, first edge along the eave), gables: [{edge, tri: [p3, p3, p3]}]}, or
 * null when the shape does not fit the footprint (the roof stays flat).
 */
export function pitchedRoof(pts, eave, top, shape) {
  const n = pts.length, P = (p, y) => [p[0], y, p[1]];
  const kind = ['gabled', 'gambrel', 'saltbox', 'round'].includes(shape) ? 'gabled' : ['hipped', 'half-hipped', 'mansard'].includes(shape) ? 'hipped'
    : ['pyramidal', 'dome', 'onion', 'cone'].includes(shape) ? 'pyramidal' : null;
  if (!kind || n < 3 || !convex(pts) || !(top > eave)) return null;
  if (kind === 'pyramidal' || n !== 4) {
    if (n > 12) return null;
    const c = pts.reduce((a, p) => [a[0] + p[0] / n, a[1] + p[1] / n], [0, 0]), apex = P(c, top);
    return {faces: pts.map((p, i) => [P(p, eave), P(pts[(i + 1) % n], eave), apex]), gables: []};
  }
  const len = (a, b) => Math.hypot(b[0] - a[0], b[1] - a[1]);
  let q = pts;
  if (len(q[0], q[1]) + len(q[2], q[3]) < len(q[1], q[2]) + len(q[3], q[0])) q = [q[1], q[2], q[3], q[0]];
  const mid = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  let r1 = mid(q[1], q[2]), r3 = mid(q[3], q[0]);
  if (kind === 'hipped') {
    const half = (len(q[1], q[2]) + len(q[3], q[0])) / 4, ridge = len(r1, r3), t = Math.min(0.45, half / Math.max(ridge, 1e-6));
    [r1, r3] = [[r1[0] + (r3[0] - r1[0]) * t, r1[1] + (r3[1] - r1[1]) * t], [r3[0] + (r1[0] - r3[0]) * t, r3[1] + (r1[1] - r3[1]) * t]];
    return {faces: [[P(q[0], eave), P(q[1], eave), P(r1, top), P(r3, top)], [P(q[2], eave), P(q[3], eave), P(r3, top), P(r1, top)],
      [P(q[1], eave), P(q[2], eave), P(r1, top)], [P(q[3], eave), P(q[0], eave), P(r3, top)]], gables: []};
  }
  return {faces: [[P(q[0], eave), P(q[1], eave), P(r1, top), P(r3, top)], [P(q[2], eave), P(q[3], eave), P(r3, top), P(r1, top)]],
    gables: [{edge: [q[1], q[2]], tri: [P(q[1], eave), P(q[2], eave), P(r1, top)]}, {edge: [q[3], q[0]], tri: [P(q[3], eave), P(q[0], eave), P(r3, top)]}]};
}

/**
 * One tile's merged mesh geometry (one material, one draw call): per building one textured wall
 * quad per edge (with its outward normal), gable ends, and a flat or pitched roof. Attributes:
 * position, normal, uv (walls: bays across, storeys up; roofs: ROOF_TILE_M repeats), tint (linear
 * RGB bytes) and look ([facade layer, 1 on roofs]). heightAt(x, z) = terrain height; the base
 * stands on the lowest ground under the footprint.
 */
/**
 * A building's heights (local y) over its lowest ground: floor (its base when it starts above the
 * ground), base (a little under the ground otherwise), top, and roofHeight, the pitched roof's
 * rise (0 for a flat roof). Pitched roofs take their height from the roof levels, else a ~30 degree
 * pitch, leaving 2 m of wall. buildTileGeometry draws with these, roofAt places markers with them.
 */
export function buildingLevels(b, pts, ground, style) {
  const floor = ground + (b.min_height_m > 0 ? b.min_height_m : 0), base = b.min_height_m > 0 ? floor : ground - 0.5;
  const top = ground + Math.max(b.height_m, b.min_height_m + 0.5), n = pts.length;
  let roofHeight = 0;
  if (!['flat', ''].includes(style.shape)) {
    const short = Math.min(...pts.map((p, i) => Math.hypot(pts[(i + 1) % n][0] - p[0], pts[(i + 1) % n][1] - p[1])));
    const rh = Math.min(style.roofLevels > 0 ? style.roofLevels * 3 : Math.min(8, Math.max(1, short * 0.29)), top - floor - 2);
    if (rh >= 0.8) roofHeight = rh;
  }
  return {floor, base, top, roofHeight};
}

/** Whether a point (x, z) is inside a ring of [x, z] points (even-odd rule). */
export function insideRing(pts, x, z) {
  let inside = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, zi] = pts[i], [xj, zj] = pts[j];
    if ((zi > z) !== (zj > z) && x < (xj - xi) * (z - zi) / (zj - zi) + xi) inside = !inside;
  }
  return inside;
}

/**
 * The roof under a point among one tile's buildings (local y), as buildTileGeometry draws them:
 * the flat roof's height, or the eave of a pitched roof (a point under the slope is inside the
 * building, never above it); the highest when footprints overlap. null when no footprint holds it.
 */
export function roofHeightAt(buildings, frame, heightAt, x, z, seedBase = 0) {
  let best = null;
  for (let bi = 0; bi < buildings.length; bi++) {
    const b = buildings[bi], n = b.ring.length / 2, pts = new Array(n);
    for (let k = 0; k < n; k++) pts[k] = frame.map(b.ring[2 * k], b.ring[2 * k + 1]);
    if (!insideRing(pts, x, z)) continue;
    let ground = Infinity, area = 0;
    for (let k = 0; k < n; k++) {const p = pts[k], q = pts[(k + 1) % n], h = heightAt(p[0], p[1]); if (Number.isFinite(h) && h < ground) ground = h; area += p[0] * q[1] - q[0] * p[1];}
    if (!Number.isFinite(ground) || Math.abs(area) < 1) continue;
    const style = buildingStyle(b, Math.abs(area) / 2, n, seedBase + b.ring[0] * 31 + b.ring[1] * 17 + bi);
    const lv = buildingLevels(b, pts, ground, style), roof = lv.top - lv.roofHeight;
    if (best == null || roof > best) best = roof;
  }
  return best;
}

export function buildTileGeometry(T, buildings, frame, heightAt, seedBase = 0) {
  const buf = new TileBuffers();
  let drawn = 0, pitchedCount = 0, styled = 0;
  for (let bi = 0; bi < buildings.length; bi++) {
    const b = buildings[bi], n = b.ring.length / 2, pts = new Array(n);
    let ground = Infinity, area = 0;
    for (let k = 0; k < n; k++) {
      const p = frame.map(b.ring[2 * k], b.ring[2 * k + 1]);pts[k] = p;
      const h = heightAt(p[0], p[1]);if (Number.isFinite(h) && h < ground) ground = h;
    }
    if (!Number.isFinite(ground)) continue;
    for (let k = 0; k < n; k++) {const p = pts[k], q = pts[(k + 1) % n]; area += p[0] * q[1] - q[0] * p[1];}
    if (Math.abs(area) < 1) continue;
    // One winding for every ring: negative x/z area (counter-clockwise seen from above).
    if (area > 0) pts.reverse();
    const style = buildingStyle(b, Math.abs(area) / 2, n, seedBase + b.ring[0] * 31 + b.ring[1] * 17 + bi);
    if (b.look) styled++;
    const {floor, base, top, roofHeight: rh} = buildingLevels(b, pts, ground, style);
    let roof = null, eave = top;
    if (rh > 0) {roof = pitchedRoof(pts, top - rh, top, style.shape); if (roof) {eave = top - rh; pitchedCount++;}}
    const wallH = eave - floor, levels = style.levels > 0 ? style.levels : Math.max(1, Math.round(wallH / STOREY_M));
    const storey = Math.max(0.5, wallH / levels) || STOREY_M;
    const wallLayer = LAYER[style.wall], wallTint = tintBytes(T, style.wallTint, style.jitter), bay = BAY_M[style.wall] || 3;
    const wallUv = (edge, x, z, y) => {
      const [p, q] = edge, len = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1, bays = Math.max(1, Math.round(len / bay));
      return [((x - p[0]) * (q[0] - p[0]) + (z - p[1]) * (q[1] - p[1])) / (len * len) * bays, (y - floor) / storey];
    };
    for (let k = 0; k < n; k++) {
      const p = pts[k], q = pts[(k + 1) % n], dx = q[0] - p[0], dz = q[1] - p[1], l = Math.hypot(dx, dz) || 1;
      // Outward: the ring runs counter-clockwise seen from above (x east, z south).
      const nrm = [-dz / l, 0, dx / l], e = [p, q];
      const a = buf.vertex([p[0], base, p[1]], nrm, wallUv(e, p[0], p[1], base), wallTint, wallLayer, 0);
      const bq = buf.vertex([q[0], base, q[1]], nrm, wallUv(e, q[0], q[1], base), wallTint, wallLayer, 0);
      const c = buf.vertex([p[0], eave, p[1]], nrm, wallUv(e, p[0], p[1], eave), wallTint, wallLayer, 0);
      const d = buf.vertex([q[0], eave, q[1]], nrm, wallUv(e, q[0], q[1], eave), wallTint, wallLayer, 0);
      buf.tri(a, bq, c, nrm); buf.tri(bq, d, c, nrm);
    }
    const roofLayer = LAYER[style.roof], roofTint = tintBytes(T, style.roofTint, style.jitter);
    if (roof) {
      for (const g of roof.gables) {
        const [p, q] = g.edge, dx = q[0] - p[0], dz = q[1] - p[1], l = Math.hypot(dx, dz) || 1, nrm = [-dz / l, 0, dx / l];
        const ids = g.tri.map(v => buf.vertex(v, nrm, wallUv(g.edge, v[0], v[2], v[1]), wallTint, wallLayer, 0));
        buf.tri(ids[0], ids[1], ids[2], nrm);
      }
      for (const face of roof.faces) {
        const nrm = faceNormal(face[0], face[1], face[2]), ex = face[1][0] - face[0][0], ez = face[1][2] - face[0][2], el = Math.hypot(ex, ez) || 1;
        const ux = ex / el, uz = ez / el;
        const ids = face.map(v => buf.vertex(v, nrm, [(v[0] * ux + v[2] * uz) / ROOF_TILE_M, (-v[0] * uz + v[2] * ux) / ROOF_TILE_M], roofTint, roofLayer, 1));
        for (let i = 1; i + 1 < ids.length; i++) buf.tri(ids[0], ids[i], ids[i + 1], nrm);
      }
    } else {
      const up = [0, 1, 0], at = buf.pos.length / 3;
      for (const p of pts) buf.vertex([p[0], top, p[1]], up, [p[0] / ROOF_TILE_M, p[1] / ROOF_TILE_M], roofTint, roofLayer, 1);
      let faces = [];
      try {faces = T.ShapeUtils.triangulateShape(pts.map(p => new T.Vector2(p[0], -p[1])), []);} catch {faces = [];}
      for (const f of faces) buf.tri(at + f[0], at + f[1], at + f[2], up);
    }
    drawn++;
  }
  if (!drawn) return null;
  const g = new T.BufferGeometry();
  g.setAttribute('position', new T.Float32BufferAttribute(buf.pos, 3));
  g.setAttribute('normal', new T.Float32BufferAttribute(buf.nor, 3));
  g.setAttribute('uv', new T.Float32BufferAttribute(buf.uv, 2));
  g.setAttribute('tint', new T.Uint8BufferAttribute(buf.tint, 3, true));
  g.setAttribute('look', new T.Uint8BufferAttribute(buf.look, 2));
  g.setIndex(buf.idx);
  g.computeBoundingSphere();
  g.userData = {buildings: drawn, vertices: buf.pos.length / 3, pitched: pitchedCount, styled};
  return g;
}

// ---------------------------------------------------------------- material

/** No imagery yet: a transparent texel, so a roof falls back to its material. */
function emptyTexture(T) {const t = new T.DataTexture(new Uint8Array(4), 1, 1); t.needsUpdate = true; return t;}

/**
 * The buildings' material: Lambert (lit by the scene's sky and sun, fogged) with the facade
 * texture array for walls, and for roofs the terrain's imagery (near, then far texture: local x/z
 * to uv by each plan's affine transform) wherever a tile was drawn there (its alpha is 1; the
 * texture's unpainted background is half transparent), else the roof material.
 */
export function buildingsMaterial(T, facades) {
  const empty = emptyTexture(T);
  const uniforms = {facadeMap: {value: facades}, imageryNear: {value: empty}, imageryFar: {value: empty},
    nearXf: {value: new T.Matrix3()}, farXf: {value: new T.Matrix3()}, imageryOn: {value: new T.Vector2(0, 0)}, nearWrap: {value: new T.Vector3(0, 0, 0)}};
  const material = new T.MeshLambertMaterial({color: 0xffffff, side: T.DoubleSide});
  material.onBeforeCompile = shader => {
    Object.assign(shader.uniforms, uniforms);
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nattribute vec3 tint;\nattribute vec2 look;\nvarying vec3 vTint;\nvarying vec2 vLook;\nvarying vec2 vFacadeUv;\nvarying vec2 vGround;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvTint = tint; vLook = look; vFacadeUv = uv; vGround = position.xz;');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>
uniform highp sampler2DArray facadeMap;
uniform sampler2D imageryNear;
uniform sampler2D imageryFar;
uniform mat3 nearXf;
uniform mat3 farXf;
uniform vec2 imageryOn;
uniform vec3 nearWrap;
varying vec3 vTint;
varying vec2 vLook;
varying vec2 vFacadeUv;
varying vec2 vGround;
float gsInside(vec2 uv) {return step(0.0, uv.x) * step(0.0, uv.y) * step(uv.x, 1.0) * step(uv.y, 1.0);}`)
      .replace('#include <map_fragment>', `
// Gradients first (uniform control flow), then only the texture this fragment needs: one fetch
// for a wall, usually one for a roof.
vec2 gsNearUv = (nearXf * vec3(vGround, 1.0)).xy, gsFarUv = (farXf * vec3(vGround, 1.0)).xy;
vec2 gsNdx = dFdx(gsNearUv), gsNdy = dFdy(gsNearUv), gsFdx = dFdx(gsFarUv), gsFdy = dFdy(gsFarUv);
vec2 gsUdx = dFdx(vFacadeUv), gsUdy = dFdy(vFacadeUv);
vec4 gsPhoto = vec4(0.0);
if (vLook.y > 0.5) {
  // A clipmap level's texture wraps, rows top-down (terrain.js ImageryClipmap): read at its offset.
  if (imageryOn.x > 0.5 && gsInside(gsNearUv) > 0.5) gsPhoto = nearWrap.z > 0.5
    ? textureGrad(imageryNear, vec2(gsNearUv.x + nearWrap.x, nearWrap.y + 1.0 - gsNearUv.y), vec2(gsNdx.x, -gsNdx.y), vec2(gsNdy.x, -gsNdy.y))
    : textureGrad(imageryNear, gsNearUv, gsNdx, gsNdy);
  if (gsPhoto.a < 0.75 && imageryOn.y > 0.5 && gsInside(gsFarUv) > 0.5) gsPhoto = textureGrad(imageryFar, gsFarUv, gsFdx, gsFdy);
}
vec3 gsColour;
if (gsPhoto.a >= 0.75) gsColour = gsPhoto.rgb;
else {
  vec4 gsFacade = textureGrad(facadeMap, vec3(vFacadeUv, vLook.x), gsUdx, gsUdy);
  gsColour = mix(gsFacade.rgb, gsFacade.rgb * vTint, gsFacade.a);
}
diffuseColor.rgb *= gsColour;`);
  };
  material.customProgramCacheKey = () => 'gs26-buildings-3';
  material.userData.uniforms = uniforms;
  material.userData.empty = empty;
  return material;
}

// ---- what stands on the ground besides buildings: station markers (the 3D map's stations and pad)
/**
 * The height a station marker stands at: the roof of the building drawn under it when there is one
 * above the ground, else the ground (a point inside a footprint is on its roof or, under a pitched
 * roof's slope, inside the building). Never a GPS altitude: markers never float.
 */
export function markerStandHeight(ground, roof) {return Number.isFinite(roof) && roof > ground ? roof : ground;}

/**
 * A station's model at true scale, standing at its group's origin (the ground or a roof), drawn
 * like its badge's glyph (STATION_GLYPHS), at a marker's size: the ground station an open laptop,
 * the pad a concrete pad with its launch tower and rail, the RRLS a backpack (the relay is carried), any other station
 * a relay mast with an antenna. Teal when the station's own GPS placed it (live), grey for a saved
 * position. T is three.js.
 */
export function stationModel(T, role, live = false) {
  const g = new T.Group(), accent = new T.MeshLambertMaterial({color: live ? 0x0f766e : 0x64748b}), light = new T.MeshLambertMaterial({color: 0xe2e8f0});
  const add = (geometry, material, x, y, z, rx = 0, rz = 0) => {const m = new T.Mesh(geometry, material);m.position.set(x, y, z);m.rotation.set(rx, 0, rz);g.add(m);return m;};
  if (role === 'gs') {
    // A laptop: the keyboard base and, hinged at its back edge and leaning back, the lid with its
    // screen (the accent) facing the front.
    add(new T.BoxGeometry(10, 0.8, 7), light, 0, 0.4, 0);
    add(new T.BoxGeometry(7, 0.12, 3.6), accent, 0, 0.86, 0.6);
    const lean = -0.28, h = 6.6;
    add(new T.BoxGeometry(10, h, 0.5), light, 0, 0.8 + Math.cos(lean) * h / 2, -3.5 + Math.sin(lean) * h / 2, lean);
    add(new T.BoxGeometry(9, h - 1, 0.1), accent, 0, 0.8 + Math.cos(lean) * h / 2, -3.5 + Math.sin(lean) * h / 2 + 0.3, lean);
  } else if (role === 'rrls') {
    // A backpack: its body with a rounded top, a front pocket with its flap, the carry handle.
    add(new T.BoxGeometry(5, 6, 3), accent, 0, 3, 0);
    add(new T.CylinderGeometry(2.5, 2.5, 3, 16, 1, false, -Math.PI / 2, Math.PI), accent, 0, 6, 0, -Math.PI / 2);
    add(new T.BoxGeometry(3.6, 2.8, 0.8), light, 0, 1.9, 1.8);
    add(new T.BoxGeometry(3.8, 0.5, 1), accent, 0, 3.4, 1.8);
    add(new T.TorusGeometry(0.8, 0.18, 6, 12, Math.PI), light, 0, 8.4, 0);
  } else if (role === 'pad') {
    // A launch pad: a concrete disc on the ground with a dark rim and a blast plate, a solid square
    // lattice tower beside its centre (four legs braced every 3 m, an arm at the top) and the rail.
    const concrete = new T.MeshLambertMaterial({color: 0xd6dde6}), rim = new T.MeshLambertMaterial({color: 0x334155});
    const steel = new T.MeshLambertMaterial({color: 0x94a3b8}), rail = new T.MeshLambertMaterial({color: 0xf8fafc});
    add(new T.CylinderGeometry(7.6, 7.6, 0.5, 40), rim, 0, 0.25, 0);
    add(new T.CylinderGeometry(7, 7, 0.62, 40), concrete, 0, 0.31, 0);
    add(new T.BoxGeometry(3.2, 0.2, 3.2), rim, 0, 0.72, 0);
    const H = 17, s = 0.9, tx = -3.4, base = 0.62;
    for (const [dx, dz] of [[-s, -s], [s, -s], [s, s], [-s, s]]) add(new T.BoxGeometry(0.24, H, 0.24), steel, tx + dx, base + H / 2, dz);
    for (let y = 2; y < H; y += 3) {
      for (const dz of [-s, s]) add(new T.BoxGeometry(2 * s + 0.24, 0.16, 0.16), steel, tx, base + y, dz);
      for (const dx of [-s, s]) add(new T.BoxGeometry(0.16, 0.16, 2 * s + 0.24), steel, tx + dx, base + y, 0);
    }
    add(new T.BoxGeometry(2.3, 0.22, 0.22), steel, tx + s + 1.1, base + H - 1.5, 0);
    add(new T.BoxGeometry(0.28, H - 1, 0.28), rail, -1.15, base + (H - 1) / 2, 0);
  } else {
    add(new T.CylinderGeometry(0.25, 0.45, 18, 6), accent, 0, 9, 0);
    for (const a of [0, 2.1, 4.2]) add(new T.CylinderGeometry(0.12, 0.12, 8.5, 4), accent, Math.cos(a) * 1.9, 3.6, Math.sin(a) * 1.9, Math.sin(a) * 0.46, -Math.cos(a) * 0.46);
    add(new T.BoxGeometry(3.2, 0.25, 0.25), light, 0, 16.5, 0);add(new T.BoxGeometry(2.2, 0.25, 0.25), light, 0, 15, 0);
  }
  g.userData.role = role;
  return g;
}

// ---- station badges: glyphs and styles (the 3D map's labels)
// The station badges' glyphs (24 x 24 strokes in the badge's text colour), shared with the 2D map
// (static/ground_map/00_state_and_runtime.js GS26_STATION_GLYPHS; tests/map-3d.test.mjs checks they
// stay identical): the ground station is a laptop, the pad a rocket on its launch stand beside the tower, the RRLS
// a backpack (the relay is carried). A role without one (another station kind) has its name only.
export const STATION_GLYPHS = Object.freeze({
  gs: 'M4.5 15.5V6A1.5 1.5 0 0 1 6 4.5H18A1.5 1.5 0 0 1 19.5 6V15.5M2 18.5H22L20.5 15.5H3.5ZM10.5 17H13.5',
  pad: 'M2.5 21.5H21.5M5.5 21.5V18.5H18.5V21.5M12 2.5C14 4.2 15 6.8 15 9.8V18.5H9V9.8C9 6.8 10 4.2 12 2.5ZM9 14L7 16.5V18.5M15 14L17 16.5V18.5M4 21.5V5.5M4 8.5H9.2',
  rrls: 'M4.5 21.5V11.5A7.5 7.5 0 0 1 19.5 11.5V21.5ZM9.5 4.6V2.5H14.5V4.6M8 21.5V15H16V21.5M8 18H16M10 10.5H14',
});
/** A station's glyph as inline SVG ('' for a role without one). */
export function stationGlyphSvg(role, size = 15) {
  const d = STATION_GLYPHS[role];
  return d ? `<svg viewBox="0 0 24 24" width="${size}" height="${size}" aria-hidden="true" focusable="false" style="display:block;flex:none" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${d}"/></svg>` : '';
}
/**
 * The labels: station badges and marker labels as the app's panels draw them (theme background,
 * text and border, rounded, a soft shadow), readable over light and dark imagery alike. A station
 * badge is a pill with one part per station (a grouped badge lists several): the station's glyph
 * on a disc (teal when its own GPS placed it, slate for a saved position) and its name. Solid
 * borders only. A lifted label keeps a thin leader line down to its point.
 */
export const LABEL_CSS = `
.gs26-map3d-label{position:absolute;transform:translate(-50%,-120%);padding:2px 7px;border-radius:6px;background:var(--gs26-panel-background,#0b1628);color:var(--gs26-app-text,#edf3ff);border:1px solid var(--gs26-border,#314156);box-shadow:0 1px 4px #0006;white-space:nowrap;font:600 11px/1.3 system-ui,sans-serif;pointer-events:none}
.gs26-map3d-station::after,.gs26-map3d-label::after{content:"";position:absolute;left:50%;top:100%;width:2px;height:var(--gs26-lead,0px);margin-left:-1px;background:var(--gs26-app-text,#f8fafc);opacity:.85;box-shadow:0 0 2px #0009}
.gs26-map3d-station{position:absolute;box-sizing:border-box;height:24px;transform:translate(-50%,-50%);display:flex;align-items:center;gap:6px;padding:0 8px 0 2px;border-radius:999px;background:var(--gs26-panel-background,#0b1628);color:var(--gs26-app-text,#edf3ff);border:1px solid var(--gs26-border,#314156);box-shadow:0 2px 6px #0007;font:600 12px/1 system-ui,sans-serif;white-space:nowrap;pointer-events:none}
.gs26-map3d-station b{display:inline-flex;align-items:center;gap:4px;font-weight:600}
.gs26-map3d-station b+b{padding-left:6px;border-left:1px solid var(--gs26-border,#314156)}
.gs26-map3d-station i{display:grid;place-items:center;width:18px;height:18px;border-radius:50%;background:#64748b;color:#fff;flex:none}
.gs26-map3d-station b[data-live="true"] i{background:#0f766e}
.gs26-map3d-station b:not([data-glyph]):first-child{padding-left:6px}
`;
/** A station badge's inner HTML: one part per station [{role, label, live}] (names set as text after). */
export function stationBadgeHtml(parts) {
  return parts.map(p => {const glyph = stationGlyphSvg(p.role, 13);return `<b data-live="${p.live === true}"${glyph ? ' data-glyph=""' : ''}>${glyph ? `<i>${glyph}</i>` : ''}<span></span></b>`;}).join('');
}
// ---- the station badges' place on screen (the 3D map's labels; positions are computed, not measured)
/** Which label wins a place first (lower first): the pad, then the ground station, then the RRLS. */
export const STATION_PRIORITY = Object.freeze({pad: 1, gs: 2, rrls: 3});
/** Station badges whose points are closer than this on screen (px) are drawn as one badge. */
export const STATION_GROUP_PX = 36;
/** One station's part of a badge (px): the glyph disc (18) and its gap, the name (600 12px). */
const badgePart = (text, glyph) => Math.ceil(String(text ?? '').length * 7.2 + (glyph ? 22 : 0));
/**
 * A label's size on screen (px) from its text, as its CSS draws it (no layout read). A station
 * badge: a pill 24 px high (map-3d.js LABEL_CSS); `text` may be a list of [name, glyph] parts
 * (a grouped badge, the parts 13 px apart with a divider).
 */
export function labelBox(kind, text, glyph = false) {
  if (kind !== 'station') return {w: Math.ceil(String(text ?? '').length * 6.4 + 18), h: 19};
  const parts = Array.isArray(text) ? text : [[text, glyph]];
  return {w: parts.reduce((w, [t, g]) => w + badgePart(t, g), 0) + 13 * (parts.length - 1) + 12, h: 24};
}
/**
 * Station badges a few metres apart on the ground, or close on screen, become one badge listing
 * each (pad first): items [{x, y, priority, w?, h?}] → groups of items, each sorted by priority. An
 * item joins a group when its point is within STATION_GROUP_PX of a member's, or its own badge
 * (w, h) would overlap a member's within two rows: badges never hide behind each other.
 */
export function groupStationLabels(items, px = STATION_GROUP_PX) {
  const groups = [];
  const near = (o, it) => Math.hypot(o.x - it.x, o.y - it.y) < px
    || (Number.isFinite(o.w) && Number.isFinite(it.w) && Math.abs(o.x - it.x) * 2 < o.w + it.w && Math.abs(o.y - it.y) < (o.h + it.h));
  for (const it of [...items].sort((a, b) => a.priority - b.priority)) {
    const g = groups.find(members => members.some(o => near(o, it)));
    if (g) g.push(it); else groups.push([it]);
  }
  return groups;
}
/** The lifts a label tries, in px: in place, then stacked one, two and three rows up. */
const LABEL_LIFTS = Object.freeze([0, 1, 2, 3]);
/**
 * Screen-space label decluttering (cheap: at most a few dozen labels, four places each). items:
 * [{x, cy (the label's centre at its point), w, h, priority (lower placed first; 0 never hides),
 * dy? (its last lift, tried first so labels do not jump)}]; obstacles: [{x, y, w, h}] (the rocket,
 * the viewer) no label may cover. Each item gets dy (0 or negative: lifted up with a leader line)
 * and hidden (no place free). Returns items.
 */
export function declutterLabels(items, obstacles = []) {
  const placed = [];
  const free = (x0, y0, x1, y1) => {
    for (const b of placed) if (x0 < b[2] && b[0] < x1 && y0 < b[3] && b[1] < y1) return false;
    for (const o of obstacles) if (x0 < o.x + o.w / 2 && o.x - o.w / 2 < x1 && y0 < o.y + o.h / 2 && o.y - o.h / 2 < y1) return false;
    return true;
  };
  items.sort((a, b) => a.priority - b.priority || a.cy - b.cy);
  for (const it of items) {
    const step = it.h + 3, prev = Number.isFinite(it.dy) ? Math.round(-it.dy / step) : 0;
    it.hidden = true;
    for (const k of [prev, ...LABEL_LIFTS.filter(l => l !== prev)]) {
      if (!LABEL_LIFTS.includes(k)) continue;
      const cy = it.cy - k * step, x0 = it.x - it.w / 2, y0 = cy - it.h / 2;
      if (free(x0, y0, x0 + it.w, y0 + it.h)) {it.dy = k ? -k * step : 0;it.hidden = false;placed.push([x0, y0, x0 + it.w, y0 + it.h]);break;}
    }
    if (it.hidden && it.priority === 0) {it.dy = 0;it.hidden = false;}
    if (it.hidden) it.dy = 0;
  }
  return items;
}

let facadeCache = null;

/** The buildings layer of a Map3dView or a flight replay scene. */
export class BuildingsLayer {
  constructor(T, opts = {}) {
    this.T = T; this.lowPower = !!opts.lowPower; this.enabled = opts.enabled !== false;
    this.group = new T.Group(); this.group.name = 'buildings';
    this.facades = null; this.material = null; this.imagery = [];
    this.entries = []; this.data = null; this.stats = {tiles: 0, built: 0, shown: 0, buildings: 0, styled: 0, imagery: 0};
  }

  /** doc = GET /api/buildings (or null); toLocal(lat, lon) = scene metres [x, y, z]; heightAt = the terrain sampler. */
  setData(doc, toLocal, heightAt) {
    this.clear();
    const data = decodeBuildingsDoc(doc);
    this.data = data; this.heightAt = heightAt;
    if (!data || typeof toLocal !== 'function') return this.stats;
    for (const t of data.tiles) {
      const frame = tileFrame(data.z, t.x, t.y, data.extent, toLocal);
      if (frame) this.entries.push({tile: t, frame, mesh: null});
    }
    this.stats = {tiles: this.entries.length, built: 0, shown: 0, buildings: data.count, styled: data.styled, imagery: this.stats.imagery || 0};
    return this.stats;
  }

  /**
   * The terrain's imagery textures (terrain.js `imagery`: [{xf: [a, b, c, d, e, f], texture, attached}],
   * near first): roofs show them once a texture is drawn. Read again at every update.
   */
  setImagery(slots) {this.imagery = Array.isArray(slots) ? slots.slice(0, 2) : []; this.syncImagery();}

  /** The material and its facade texture, made with the first building (the pixels once per page). */
  ensureMaterial() {
    if (this.material) return this.material;
    facadeCache ||= facadePixels(FACADE_SIZE);
    this.facades = facadeTexture(this.T, facadeCache);
    this.material = buildingsMaterial(this.T, this.facades);
    this.syncImagery();
    return this.material;
  }

  syncImagery() {
    if (!this.material) return;
    const u = this.material.userData.uniforms, on = [0, 0];
    [[u.imageryNear, u.nearXf], [u.imageryFar, u.farXf]].forEach(([tex, xf], i) => {
      const s = this.imagery[i];
      if (s?.attached && s.texture && Array.isArray(s.xf)) {
        if (tex.value !== s.texture) tex.value = s.texture;
        const [a, b, c, d, e, f] = s.xf; xf.value.set(a, b, c, d, e, f, 0, 0, 1); on[i] = 1;
        if (i === 0) u.nearWrap.value.set(s.wrap?.[0] || 0, s.wrap?.[1] || 0, s.wrap ? 1 : 0);
      } else if (tex.value !== this.material.userData.empty) tex.value = this.material.userData.empty;
    });
    u.imageryOn.value.set(on[0], on[1]);
    this.stats.imagery = on[0] + on[1];
  }

  setEnabled(on) {this.enabled = !!on; if (!this.enabled) this.group.visible = false;}

  /**
   * The roof over a point (local x/z), as drawn: {height (roofHeightAt over the tiles around it),
   * entry (its tile)}, or null (no building there, no data). Markers stand on it while it is drawn
   * (roofShown; map-3d.js). Kept per point until new data.
   */
  roofAt(x, z) {
    if (!this.data || !Number.isFinite(x) || !Number.isFinite(z)) return null;
    const key = `${x.toFixed(1)},${z.toFixed(1)}`;
    if (this.roofs?.has(key)) return this.roofs.get(key);
    let best = null;
    for (const e of this.entries) {
      if (Math.hypot(x - e.frame.centre[0], z - e.frame.centre[1]) > e.frame.radius * 1.01) continue;
      const h = roofHeightAt(e.tile.buildings, e.frame, this.heightAt || (() => 0), x, z, e.tile.x * 7919 + e.tile.y);
      if (h != null && (!best || h > best.height)) best = {height: h, entry: e};
    }
    (this.roofs ||= new Map()).set(key, best);
    return best;
  }
  /** Whether a roof from roofAt is drawn now (the layer on, its tile built and near the view). */
  roofShown(roof) {return !!roof && this.enabled && this.group.visible && !!roof.entry.mesh?.visible;}

  /** Shows tiles near the view centre, builds a few more; returns true while builds are pending. */
  update(target, distance) {
    const show = this.lowPower ? BUILDINGS_DEFAULTS.lowPowerShowWithin_m : BUILDINGS_DEFAULTS.showWithin_m;
    const hide = this.lowPower ? BUILDINGS_DEFAULTS.lowPowerHideAbove_m : BUILDINGS_DEFAULTS.hideAbove_m;
    if (!this.enabled || !this.entries.length || !(distance < hide)) {this.group.visible = false; return false;}
    this.group.visible = true;
    this.syncImagery();
    const tx = target?.x || 0, tz = target?.z || 0;
    // Nearer the ground, a smaller radius is enough; never below 1.2 km.
    const within = Math.min(show, Math.max(1200, distance * 1.5));
    const wanted = [];
    let shown = 0;
    for (const e of this.entries) {
      const d = Math.hypot(e.frame.centre[0] - tx, e.frame.centre[1] - tz) - e.frame.radius;
      e.d = d;
      if (d <= within) {if (e.mesh) {e.mesh.visible = true; shown++;} else wanted.push(e);}
      else if (e.mesh) {
        e.mesh.visible = false;
        if (d > show * 2) this.free(e);
      }
    }
    wanted.sort((a, b) => a.d - b.d);
    if (wanted.length) this.ensureMaterial();
    for (const e of wanted.slice(0, BUILDINGS_DEFAULTS.buildPerUpdate)) {
      const g = buildTileGeometry(this.T, e.tile.buildings, e.frame, this.heightAt || (() => 0), e.tile.x * 7919 + e.tile.y);
      e.mesh = g ? new this.T.Mesh(g, this.material) : new this.T.Group();
      e.mesh.name = `buildings-${e.tile.x}-${e.tile.y}`;
      this.group.add(e.mesh); this.stats.built++; shown++;
    }
    this.stats.shown = shown;
    return wanted.length > BUILDINGS_DEFAULTS.buildPerUpdate;
  }

  free(e) {if (!e.mesh) return; this.group.remove(e.mesh); e.mesh.geometry?.dispose?.(); e.mesh = null; this.stats.built--;}
  clear() {for (const e of this.entries) this.free(e); this.entries = []; this.data = null; this.roofs = null; this.stats = {tiles: 0, built: 0, shown: 0, buildings: 0, styled: 0, imagery: this.stats?.imagery || 0};}
  dispose() {this.clear(); this.material?.dispose(); this.material?.userData.empty.dispose(); this.facades?.dispose(); this.material = this.facades = null; this.group.removeFromParent?.();}
}
