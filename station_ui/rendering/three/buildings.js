// 3D buildings for the map tab's 3D view: the station's offline OpenStreetMap footprints
// (GET /api/buildings, docs/backend-contract.md "3D buildings"), extruded and stood on the
// terrain. Only the station's high-detail regions have buildings; elsewhere the reply has no
// tiles and nothing is drawn. Nothing here knows any region: it draws what the station sends.
//
// Tile encoding `gs26-bldg-v1` (one z15 tile, base64 in the reply): "GSB1", varint count, then
// per building varint top and base (decimetres above ground), varint point count and
// zigzag-varint (dx, dy) deltas in tile units (0..extent across the tile, x east, y south).
//
// Phones: one merged mesh per tile, built lazily nearest the view first, a few per frame; tiles
// beyond a radius around the view centre are hidden and far ones freed; the layer hides when
// zoomed far out.
//
// Shading is baked into vertex colours (an unlit material): light warm walls, each wall face lit
// by its direction to a low sun in the south-west and darkened towards its foot (a cheap ambient
// occlusion), and dark slate roofs, so buildings read against satellite imagery whatever the
// scene's lights do to the ground. The station's tiles carry footprints and heights only (no roof
// colour or material), so the colours are the same for every building.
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
export const WALL_COLOR = 0xe2d9c8, ROOF_COLOR = 0x5a6270;
/** Light for the baked wall shading: from the south-west, low (x east, z south). */
export const SUN_DIRECTION = Object.freeze([-0.6, 0, 0.8]);
/** Wall brightness: shade = WALL_AMBIENT + (1 - WALL_AMBIENT) * max(0, n . sun); feet darkened by WALL_FOOT. */
export const WALL_AMBIENT = 0.55, WALL_FOOT = 0.72;
/** The baked brightness of a wall whose outward normal is (nx, nz). */
export function wallShade(nx, nz) {
  const len = Math.hypot(nx, nz) || 1, d = (nx * SUN_DIRECTION[0] + nz * SUN_DIRECTION[2]) / len;
  return WALL_AMBIENT + (1 - WALL_AMBIENT) * Math.max(0, d);
}
const MAGIC = [0x47, 0x53, 0x42, 0x31]; // GSB1

function base64Bytes(text) {
  if (typeof atob === 'function') {const s = atob(text), b = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i); return b;}
  return new Uint8Array(Buffer.from(text, 'base64'));
}

/** Decodes one gs26-bldg-v1 tile: [{height_m, min_height_m, ring: Int32Array [x0, y0, x1, y1, ...]}]; null when malformed. */
export function decodeBuildingsTile(bytes) {
  try {
    if (!(bytes instanceof Uint8Array) || bytes.length < 5 || MAGIC.some((m, i) => bytes[i] !== m)) return null;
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
      out[i] = {height_m: top, min_height_m: Math.min(base, top), ring};
    }
    return at === bytes.length ? out : null;
  } catch {return null;}
}

/** Decodes a `gs26.buildings` reply; null when unavailable or malformed. Bad tiles are skipped. */
export function decodeBuildingsDoc(doc) {
  try {
    if (typeof doc === 'string') doc = JSON.parse(doc);
    if (!doc || doc.available !== true || doc.format !== 'gs26.buildings' || doc.version !== 1 || doc.encoding !== 'gs26-bldg-v1-base64') return null;
    const z = doc.tile_zoom, extent = doc.extent;
    if (!Number.isInteger(z) || z < 1 || z > 22 || !(extent > 0) || !Array.isArray(doc.tiles)) return null;
    const tiles = [];
    let count = 0;
    for (const t of doc.tiles) {
      if (!Number.isInteger(t?.x) || !Number.isInteger(t?.y) || typeof t.data !== 'string') continue;
      const buildings = decodeBuildingsTile(base64Bytes(t.data));
      if (!buildings) continue;
      tiles.push({x: t.x, y: t.y, buildings}); count += buildings.length;
    }
    return {z, extent, tiles, count, truncated: doc.truncated === true, attribution: typeof doc.attribution === 'string' ? doc.attribution : ''};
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

/**
 * One tile's merged mesh geometry: per building one wall quad per edge (its own four vertices, so
 * each face gets its own shade) and a roof on its own ring. Group 0 = walls, group 1 = roofs.
 * Colours are baked per vertex (see the header). heightAt(x, z) = terrain height; the base stands
 * on the lowest ground under the footprint.
 */
export function buildTileGeometry(T, buildings, frame, heightAt) {
  const pos = [], col = [], walls = [], roofs = [];
  const wall = new T.Color(WALL_COLOR), roof = new T.Color(ROOF_COLOR);
  let drawn = 0;
  for (const b of buildings) {
    const n = b.ring.length / 2, pts = new Array(n);
    let ground = Infinity, area = 0;
    for (let k = 0; k < n; k++) {
      const p = frame.map(b.ring[2 * k], b.ring[2 * k + 1]);pts[k] = p;
      const h = heightAt(p[0], p[1]);if (Number.isFinite(h) && h < ground) ground = h;
    }
    if (!Number.isFinite(ground)) continue;
    for (let k = 0; k < n; k++) {const p = pts[k], q = pts[(k + 1) % n]; area += p[0] * q[1] - q[0] * p[1];}
    if (Math.abs(area) < 1) continue;
    // Walls face outward: wind the ring counter-clockwise seen from above (x east, z south).
    if (area > 0) pts.reverse();
    const base = ground + (b.min_height_m > 0 ? b.min_height_m : -0.5), top = ground + Math.max(b.height_m, b.min_height_m + 0.5);
    const foot = b.min_height_m > 0 ? 1 : WALL_FOOT;
    for (let k = 0; k < n; k++) {
      const p = pts[k], q = pts[(k + 1) % n], at = pos.length / 3;
      // Outward normal of the edge p -> q (counter-clockwise from above, x east, z south).
      const shade = wallShade(q[1] - p[1], p[0] - q[0]);
      pos.push(p[0], base, p[1], q[0], base, q[1], p[0], top, p[1], q[0], top, q[1]);
      for (const s of [shade * foot, shade * foot, shade, shade]) col.push(wall.r * s, wall.g * s, wall.b * s);
      walls.push(at, at + 1, at + 2, at + 1, at + 3, at + 2);
    }
    const roofAt = pos.length / 3;
    for (const p of pts) {pos.push(p[0], top, p[1]);col.push(roof.r, roof.g, roof.b);}
    let faces = [];
    try {faces = T.ShapeUtils.triangulateShape(pts.map(p => new T.Vector2(p[0], -p[1])), []);} catch {faces = [];}
    for (const f of faces) roofs.push(roofAt + f[0], roofAt + f[1], roofAt + f[2]);
    drawn++;
  }
  if (!drawn) return null;
  const g = new T.BufferGeometry();
  g.setAttribute('position', new T.Float32BufferAttribute(pos, 3));
  g.setAttribute('color', new T.Float32BufferAttribute(col, 3));
  g.setIndex(walls.concat(roofs));
  g.addGroup(0, walls.length, 0);g.addGroup(walls.length, roofs.length, 1);
  g.computeBoundingSphere();
  g.userData = {buildings: drawn, vertices: pos.length / 3};
  return g;
}

/** The buildings layer of a Map3dView. */
export class BuildingsLayer {
  constructor(T, opts = {}) {
    this.T = T; this.lowPower = !!opts.lowPower; this.enabled = opts.enabled !== false;
    this.group = new T.Group(); this.group.name = 'buildings';
    // Unlit, with the shading baked into the vertex colours (buildTileGeometry); fogged like the ground.
    const mat = () => new T.MeshBasicMaterial({vertexColors: true, side: T.DoubleSide});
    this.materials = [mat(), mat()];
    this.entries = []; this.data = null; this.stats = {tiles: 0, built: 0, shown: 0, buildings: 0};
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
    this.stats = {tiles: this.entries.length, built: 0, shown: 0, buildings: data.count};
    return this.stats;
  }

  setEnabled(on) {this.enabled = !!on; if (!this.enabled) this.group.visible = false;}

  /** Shows tiles near the view centre, builds a few more; returns true while builds are pending. */
  update(target, distance) {
    const show = this.lowPower ? BUILDINGS_DEFAULTS.lowPowerShowWithin_m : BUILDINGS_DEFAULTS.showWithin_m;
    const hide = this.lowPower ? BUILDINGS_DEFAULTS.lowPowerHideAbove_m : BUILDINGS_DEFAULTS.hideAbove_m;
    if (!this.enabled || !this.entries.length || !(distance < hide)) {this.group.visible = false; return false;}
    this.group.visible = true;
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
    for (const e of wanted.slice(0, BUILDINGS_DEFAULTS.buildPerUpdate)) {
      const g = buildTileGeometry(this.T, e.tile.buildings, e.frame, this.heightAt || (() => 0));
      e.mesh = g ? new this.T.Mesh(g, this.materials) : new this.T.Group();
      e.mesh.name = `buildings-${e.tile.x}-${e.tile.y}`;
      this.group.add(e.mesh); this.stats.built++; shown++;
    }
    this.stats.shown = shown;
    return wanted.length > BUILDINGS_DEFAULTS.buildPerUpdate;
  }

  free(e) {if (!e.mesh) return; this.group.remove(e.mesh); e.mesh.geometry?.dispose?.(); e.mesh = null; this.stats.built--;}
  clear() {for (const e of this.entries) this.free(e); this.entries = []; this.data = null; this.stats = {tiles: 0, built: 0, shown: 0, buildings: 0};}
  dispose() {this.clear(); for (const m of this.materials) m.dispose(); this.group.removeFromParent?.();}
}
