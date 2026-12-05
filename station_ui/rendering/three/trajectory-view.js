// Mission Live's trajectory view: a 3D side view of the flight over the map ground, so the path
// reads as an arc. The flown path of each stage (solid), the station's prediction beyond it
// (dashed, lighter, eased from one prediction to the next), the rocket, and the flight's events
// (observed ones pop in when the drawn path reaches them; predicted ones ghosted). Everything comes
// from the station (TrajectoryModel, trajectory-path.js); nothing here knows a vehicle.
//
//   const view = await mount(host);   view.update(model)   view.setVisible(bool)   view.destroy()
//
// It draws only when something changed or is moving (a new sample growing the path, a prediction
// easing, the camera reframing): no frame loop otherwise, nothing at all while hidden, and
// destroy() releases the GL context, textures, tile requests and observers.
import * as THREE from './three.module.js';
import {imageryPlan, worldPixel} from './terrain.js';
import {framePacer, whenVisible, PHONE_FRAME_MS} from './replay-scene.js';
import {GrowthClock, PredictionEaser, joinPrediction} from './trajectory-path.js';
// The page needs only this module: the model and the layout rule come with it.
export {TrajectoryModel, trajectoryActive} from './trajectory-path.js';

const STAGE_COLORS = ['#67d5c8', '#ebc87b', '#c39bff', '#ff9f8a', '#8bc8ff'];
const SKY = 0x0b1725, GROUND = 0x1d2a22;
const CAMERA_TWEEN_MS = 500;
const ELEVATION = 10 * Math.PI / 180;

// Screen-space ribbon: each point is two vertices pushed apart across the line on screen, so the
// line is `width` CSS pixels wide at any zoom (WebGL lines are one pixel on most devices).
const RIBBON_VERTEX = `
uniform vec2 resolution; uniform float width;
attribute vec3 prevPos; attribute vec3 nextPos; attribute float side; attribute float dist;
varying float vDist;
void main(){
  mat4 m = projectionMatrix * modelViewMatrix;
  vec4 c = m * vec4(position, 1.0), p = m * vec4(prevPos, 1.0), n = m * vec4(nextPos, 1.0);
  vec2 half_ = resolution * 0.5;
  vec2 dir = n.xy / n.w * half_ - p.xy / p.w * half_;
  dir = length(dir) < 1e-5 ? vec2(1.0, 0.0) : normalize(dir);
  c.xy += vec2(-dir.y, dir.x) * side * width / resolution * c.w;
  vDist = dist; gl_Position = c;
}`;
const RIBBON_FRAGMENT = `
uniform vec3 color; uniform float opacity; uniform float dash;
varying float vDist;
void main(){
  if (dash > 0.0 && mod(vDist, dash * 2.0) > dash) discard;
  gl_FragColor = vec4(color, opacity);
}`;

class Ribbon {
  constructor(scene, {color, opacity = 1, width = 3, dashed = false}) {
    this.scene = scene; this.capacity = 0; this.points = 0; this.dashed = dashed;
    this.material = new THREE.ShaderMaterial({
      vertexShader: RIBBON_VERTEX, fragmentShader: RIBBON_FRAGMENT, transparent: opacity < 1, depthWrite: opacity >= 1,
      uniforms: {resolution: {value: new THREE.Vector2(1, 1)}, width: {value: width}, color: {value: new THREE.Color(color)}, opacity: {value: opacity}, dash: {value: 0}},
    });
    this.mesh = null;
    this.#allocate(64);
  }
  #allocate(points) {
    const cap = Math.max(64, points), geometry = new THREE.BufferGeometry();
    const attr = (size) => new THREE.BufferAttribute(new Float32Array(cap * 2 * size), size).setUsage(THREE.DynamicDrawUsage);
    geometry.setAttribute('position', attr(3)); geometry.setAttribute('prevPos', attr(3)); geometry.setAttribute('nextPos', attr(3));
    geometry.setAttribute('dist', attr(1));
    const side = new Float32Array(cap * 2); for (let i = 0; i < cap * 2; i++) side[i] = i % 2 ? -1 : 1;
    geometry.setAttribute('side', new THREE.BufferAttribute(side, 1));
    const index = new Uint32Array(Math.max(1, cap - 1) * 6);
    for (let i = 0; i < cap - 1; i++) index.set([2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 1, 2 * i + 3, 2 * i + 2], i * 6);
    geometry.setIndex(new THREE.BufferAttribute(index, 1));
    geometry.setDrawRange(0, 0);
    geometry.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 1e9);
    const old = this.mesh;
    this.mesh = new THREE.Mesh(geometry, this.material);
    this.mesh.frustumCulled = false;
    this.scene.add(this.mesh);
    if (old) { this.scene.remove(old); old.geometry.dispose(); }
    this.capacity = cap; this.points = 0;
  }
  /** Writes points [from, count) of xyz (three's frame) from `get(i)`; point from-1's neighbour too. */
  write(count, from, get) {
    if (count <= 0) { this.points = 0; this.show(0); return; }
    if (count > this.capacity) { this.#allocate(count * 2); from = 0; }
    const g = this.mesh.geometry, pos = g.attributes.position.array, prev = g.attributes.prevPos.array, next = g.attributes.nextPos.array, dist = g.attributes.dist.array;
    const start = Math.max(0, Math.min(from, this.points) - 1);
    const at = i => get(Math.max(0, Math.min(count - 1, i)));
    let d = start > 0 ? dist[2 * start] : 0, last = at(start);
    for (let i = start; i < count; i++) {
      const c = at(i), p = at(i - 1), n = at(i + 1);
      if (this.dashed && i > start) d += Math.hypot(c[0] - last[0], c[1] - last[1], c[2] - last[2]);
      last = c;
      for (let s = 0; s < 2; s++) {
        const v = 2 * i + s;
        pos.set(c, v * 3); prev.set(p, v * 3); next.set(n, v * 3); dist[v] = d;
      }
    }
    for (const name of ['position', 'prevPos', 'nextPos', 'dist']) {
      const a = g.attributes[name], size = a.itemSize;
      a.clearUpdateRanges(); a.addUpdateRange(start * 2 * size, (count - start) * 2 * size); a.needsUpdate = true;
    }
    this.points = count;
    this.show(count);
  }
  show(points) { this.mesh.geometry.setDrawRange(0, Math.max(0, Math.min(points, this.points) - 1) * 6); }
  set resolution(v) { this.material.uniforms.resolution.value.copy(v); }
  set dash(v) { this.material.uniforms.dash.value = this.dashed ? v : 0; }
  dispose() { this.scene.remove(this.mesh); this.mesh.geometry.dispose(); this.material.dispose(); }
}

const toThree = p => [p[0], p[2], -p[1]];

/** Mounts the view in `host` (positioned, sized by its page). */
export async function mount(host, {fetchImage = defaultImage} = {}) {
  host.replaceChildren();
  Object.assign(host.style, {position: host.style.position || 'absolute', overflow: 'hidden', background: '#0b1725'});
  const css = document.createElement('style');
  css.textContent = `.gs26-trj-label{position:absolute;left:0;top:0;transform:translate(-50%,-100%);pointer-events:none;font:600 11px system-ui;color:#e4ebf0;white-space:nowrap;text-shadow:0 1px 3px #000;padding-bottom:calc(12px + var(--lift,0px))}
.gs26-trj-label::after{content:"";position:absolute;left:50%;bottom:0;width:10px;height:10px;margin-left:-5px;border-radius:50%;background:var(--c);box-shadow:0 0 0 2px #0b1725}
.gs26-trj-label[data-state=predicted]{opacity:.6;font-weight:400}.gs26-trj-label[data-state=predicted]::after{background:transparent;border:2px dashed var(--c);box-shadow:none;box-sizing:border-box}
.gs26-trj-label[data-fresh=true]::before{content:"";position:absolute;left:50%;bottom:-11px;width:32px;height:32px;margin-left:-16px;border-radius:50%;border:2px solid var(--c);animation:gs26-trj-pop 1.2s ease-out forwards}
@keyframes gs26-trj-pop{from{transform:scale(.2);opacity:1}to{transform:scale(1.8);opacity:0}}
.gs26-trj-rocket{position:absolute;left:0;top:0;width:12px;height:12px;margin:-6px 0 0 -6px;border-radius:50%;background:#fff;box-shadow:0 0 0 3px var(--c),0 0 12px var(--c);pointer-events:none}`;
  const canvasBox = document.createElement('div'); canvasBox.style.cssText = 'position:absolute;inset:0';
  const overlay = document.createElement('div'); overlay.style.cssText = 'position:absolute;inset:0;pointer-events:none;overflow:hidden';
  const status = document.createElement('div'); status.setAttribute('role', 'status');
  status.style.cssText = 'position:absolute;left:10px;top:10px;padding:6px 10px;border-radius:8px;background:#101923d9;font:12px system-ui;color:#dbeafe;max-width:calc(100% - 20px)';
  const legend = document.createElement('div'); legend.setAttribute('aria-label', 'Trajectory legend');
  legend.style.cssText = 'position:absolute;right:10px;bottom:10px;padding:6px 10px;border-radius:8px;background:#101923d9;font:11px system-ui;color:#c9d6e0;display:flex;flex-direction:column;gap:3px';
  host.append(css, canvasBox, overlay, status, legend);
  host.setAttribute('aria-label', 'Flight trajectory, side view: flown path and prediction');

  let destroyed = false, renders = 0, model = null, seenVersion = -1, seenPredicted = -1;
  let renderer = null;
  try {
    renderer = new THREE.WebGLRenderer({antialias: true, powerPreference: 'low-power'});
  } catch {
    status.textContent = '3D trajectory unavailable on this device';
    return {update() {}, setVisible() {}, requestRender() {}, destroy() { destroyed = true; host.replaceChildren(); }, stats: () => ({renders: 0, unavailable: true})};
  }
  renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));
  renderer.setClearColor(SKY);
  canvasBox.append(renderer.domElement);
  renderer.domElement.style.cssText = 'display:block;width:100%;height:100%';
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(35, 1, 1, 400000);
  const resolution = new THREE.Vector2(1, 1);
  const groundMaterial = new THREE.MeshBasicMaterial({color: GROUND});
  let ground = null, groundSize = 0, groundTexture = null, tileImages = [];
  const pad = new THREE.Mesh(new THREE.ConeGeometry(1, 3, 12), new THREE.MeshBasicMaterial({color: 0xd9e3ea}));
  scene.add(pad);

  const stages = new Map(); // id -> {flown: Ribbon, predicted: Ribbon, easer, color, rocket}
  const growth = new GrowthClock();
  const labels = new Map();
  let framing = null, cameraFrom = null, cameraTo = null, cameraStart = 0, downrange = [1, 0], lookAt = null;

  // The primary (last, upper) stage keeps the first colour whatever the stage count.
  function stage(id, index, count) {
    let s = stages.get(id);
    if (!s) {
      const color = STAGE_COLORS[Math.max(0, count - 1 - index) % STAGE_COLORS.length];
      const rocket = document.createElement('div'); rocket.className = 'gs26-trj-rocket'; rocket.style.setProperty('--c', color); rocket.hidden = true;
      rocket.setAttribute('aria-label', 'Rocket position'); overlay.append(rocket);
      s = {flown: new Ribbon(scene, {color, width: 3.5}), predicted: new Ribbon(scene, {color, opacity: 0.6, width: 2.5, dashed: true}), easer: new PredictionEaser(), color, rocket, joined: []};
      s.flown.resolution = resolution; s.predicted.resolution = resolution;
      stages.set(id, s);
    }
    return s;
  }

  function resize() {
    const w = Math.max(1, host.clientWidth), h = Math.max(1, host.clientHeight);
    renderer.setSize(w, h, false);
    camera.aspect = w / h; camera.updateProjectionMatrix();
    resolution.set(w, h);
    for (const s of stages.values()) { s.flown.resolution = resolution; s.predicted.resolution = resolution; }
    if (framing) cameraTo = cameraFor(framing.bounds);
    requestRender();
  }
  const resized = new ResizeObserver(resize);
  resized.observe(host);

  // The 3D views' shared pacer (replay-scene.js framePacer): one frame per change; while something
  // moves at most 30 a second on every device (a 120 Hz display does not draw a growing path 120
  // times a second); nothing while the page is hidden; nothing after destroy. Tile loads wait
  // while hidden (whenVisible) and end with the view (life).
  const life = new AbortController();
  const pacer = framePacer(() => {
    if (destroyed) return;
    const moving = draw(performance.now());
    renders++;
    if (moving) pacer.request();
  }, {minMs: PHONE_FRAME_MS});
  function requestRender() {
    if (!destroyed) pacer.request();
  }

  // Camera: from the side of the downrange direction, a little above, the whole flight in frame.
  function cameraFor(b) {
    const right = new THREE.Vector3(downrange[0], 0, -downrange[1]).normalize();
    const forward = new THREE.Vector3(0, 1, 0).cross(right).normalize();
    const width = Math.max(200, b.maxD - b.minD), height = Math.max(200, b.maxU);
    const vfov = camera.fov * Math.PI / 180, hfov = 2 * Math.atan(Math.tan(vfov / 2) * camera.aspect);
    const dist = 1.2 * Math.max(height / 2 / Math.tan(vfov / 2), width / 2 / Math.tan(hfov / 2));
    const centre = right.clone().multiplyScalar((b.minD + b.maxD) / 2).add(new THREE.Vector3(0, height * 0.45, 0));
    centre.addScaledVector(new THREE.Vector3(b.side[0], 0, -b.side[1]), 1);
    const eye = centre.clone().addScaledVector(forward, -dist * Math.cos(ELEVATION)).add(new THREE.Vector3(0, dist * Math.sin(ELEVATION), 0));
    return {eye, target: centre, dist};
  }
  function bounds(paths) {
    const pts = [];
    for (const p of paths) pts.push(p);
    let far = null;
    for (const p of pts) if (!far || Math.hypot(p[0], p[1]) > Math.hypot(far[0], far[1])) far = p;
    if (far && Math.hypot(far[0], far[1]) > 50) {
      const next = [far[0] / Math.hypot(far[0], far[1]), far[1] / Math.hypot(far[0], far[1])];
      // Keep the side we look from unless the flight turned well away (no swinging camera).
      if (next[0] * downrange[0] + next[1] * downrange[1] < Math.cos(25 * Math.PI / 180)) downrange = next;
    }
    let minD = 0, maxD = 0, maxU = 0, sideSum = [0, 0];
    for (const p of pts) {
      const d = p[0] * downrange[0] + p[1] * downrange[1];
      minD = Math.min(minD, d); maxD = Math.max(maxD, d); maxU = Math.max(maxU, p[2]);
      const off = p[0] * -downrange[1] + p[1] * downrange[0];
      sideSum[0] += -downrange[1] * off; sideSum[1] += downrange[0] * off;
    }
    const n = Math.max(1, pts.length);
    return {minD, maxD, maxU, side: [sideSum[0] / n, sideSum[1] / n]};
  }
  // Reframe only when the flight leaves the frame or fills well under half of it, with headroom
  // when it grows, so the camera moves now and then instead of every sample.
  function reframe(b, now) {
    const span = Math.max(b.maxD - b.minD, b.maxU);
    if (framing) {
      const f = framing.bounds, fits = b.minD >= f.minD && b.maxD <= f.maxD && b.maxU <= f.maxU;
      const fspan = Math.max(f.maxD - f.minD, f.maxU);
      if (fits && span > fspan * 0.35) return;
    }
    const grow = 1.35;
    const mid = (b.minD + b.maxD) / 2, half = Math.max(100, (b.maxD - b.minD) / 2 * grow);
    const next = {minD: mid - half, maxD: mid + half, maxU: Math.max(150, b.maxU * grow), side: b.side};
    const first = !framing || !lookAt;
    framing = {bounds: next};
    cameraTo = cameraFor(next);
    cameraFrom = first ? null : {eye: camera.position.clone(), target: lookAt.clone()};
    cameraStart = now;
    ensureGround(Math.max(next.maxD - next.minD, next.maxU) * 2.5);
  }

  function ensureGround(size) {
    size = Math.max(2000, Math.min(60000, size));
    if (ground && size <= groundSize) return;
    groundSize = Math.max(size, groundSize * 2);
    if (ground) { scene.remove(ground); ground.geometry.dispose(); }
    for (const img of tileImages) { img.onload = img.onerror = null; img.src = ''; }
    tileImages = [];
    groundTexture?.dispose(); groundTexture = null;
    const geometry = new THREE.PlaneGeometry(groundSize, groundSize, 8, 8);
    geometry.rotateX(-Math.PI / 2);
    ground = new THREE.Mesh(geometry, groundMaterial);
    ground.position.y = -0.5;
    scene.add(ground);
    const frame = model?.frame;
    if (!frame) return;
    const {lat, lon} = frame.origin;
    const plan = imageryPlan(lat, lon, groundSize, {maxTiles: 16, maxImageryZoom: 16, maxTextureSize: 1024});
    const canvas = document.createElement('canvas'); canvas.width = plan.width; canvas.height = plan.height;
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#1d2a22'; ctx.fillRect(0, 0, canvas.width, canvas.height);
    const texture = new THREE.CanvasTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    // Each vertex's place on the mercator window (the plane is in local metres around the pad).
    const pos = geometry.attributes.position, uv = geometry.attributes.uv;
    for (let i = 0; i < pos.count; i++) {
      const g = frame.toGeo(pos.getX(i), -pos.getZ(i), 0), [px, py] = worldPixel(g.lat, g.lon, plan.z);
      uv.setXY(i, (px - plan.x0) / (plan.x1 - plan.x0), 1 - (py - plan.y0) / (plan.y1 - plan.y0));
    }
    uv.needsUpdate = true;
    groundTexture = texture;
    const material = new THREE.MeshBasicMaterial({map: texture, color: 0xb0b0b0});
    ground.material = material;
    const mine = ground;
    for (const [z, x, y] of plan.tiles) {
      // Not asked for while the page is hidden; never after the view or this ground went.
      whenVisible(life.signal).then(() => {
        if (destroyed || life.signal.aborted || ground !== mine) return;
        const img = fetchImage(`/tiles/${z}/${x}/${y}.jpg`, () => {
          if (destroyed || ground !== mine) return;
          try { ctx.drawImage(img, (x * 256 - plan.x0) * plan.scale, (y * 256 - plan.y0) * plan.scale, 256 * plan.scale + 0.5, 256 * plan.scale + 0.5); } catch { return; }
          texture.needsUpdate = true; requestRender();
        });
        if (img) tileImages.push(img);
      });
    }
  }

  function project(p, out) {
    const v = new THREE.Vector3(...toThree(p)).project(camera);
    out.x = (v.x + 1) / 2 * resolution.x; out.y = (1 - v.y) / 2 * resolution.y; out.on = v.z < 1 && v.z > -1;
    return out;
  }
  function place(node, p) {
    const s = project(p, {}), transform = `translate(${s.x.toFixed(1)}px, ${s.y.toFixed(1)}px)`;
    if (node.style.transform !== transform) node.style.transform = transform;
    if (node.hidden !== !s.on) node.hidden = !s.on;
  }

  function draw(now) {
    let moving = false;
    const t = growth.time(now) ?? -Infinity;
    moving ||= growth.animating(now);
    const joined = new Map(), all = [[0, 0, 0]];
    const ids = model ? model.stageIds() : [];
    ids.forEach((id, index) => {
      const s = stage(id, index, ids.length), track = model.tracks.get(id);
      let head = null;
      if (track?.length) {
        s.flown.show(track.buffer.indexAt(t) + 1);
        const ht = Math.min(t, track.endT);
        head = {t_ms: ht, pos: track.positionAt(ht), vel: track.velocityAt(ht)};
        for (let i = 0; i < track.buffer.count; i += 8) all.push([track.buffer.positions[i * 3], track.buffer.positions[i * 3 + 1], track.buffer.positions[i * 3 + 2]]);
        place(s.rocket, head.pos);
      } else if (!s.rocket.hidden) s.rocket.hidden = true;
      const sample = s.easer.sample(now);
      moving ||= sample.animating;
      const path = head ? joinPrediction(sample.points, head) : sample.points;
      s.joined = path;
      joined.set(id, path);
      s.predicted.write(path.length, 0, i => toThree(path[i].pos));
      for (let i = 0; i < path.length; i += 4) all.push(path[i].pos);
    });
    if (model?.frame) reframe(bounds(all), now);
    if (cameraTo) {
      const k = cameraFrom ? Math.min(1, (now - cameraStart) / CAMERA_TWEEN_MS) : 1, e = k < 1 ? 1 - (1 - k) ** 3 : 1;
      const eye = cameraFrom ? cameraFrom.eye.clone().lerp(cameraTo.eye, e) : cameraTo.eye;
      const target = cameraFrom ? cameraFrom.target.clone().lerp(cameraTo.target, e) : cameraTo.target;
      camera.position.copy(eye); camera.lookAt(target); lookAt = target.clone();
      camera.near = Math.max(1, cameraTo.dist / 500); camera.far = cameraTo.dist * 20 + groundSize; camera.updateProjectionMatrix();
      const scale = cameraTo.dist / 400;
      pad.scale.setScalar(scale); pad.position.y = scale * 1.5;
      for (const s of stages.values()) s.predicted.dash = cameraTo.dist / 90;
      moving ||= k < 1;
    }
    camera.updateMatrixWorld();
    // Events at the displayed time: observed ones pop in, predicted ones ghosted.
    const events = model ? model.placeEvents(t, joined) : [];
    const keep = new Set(), placed = [];
    for (const e of events) {
      keep.add(e.id);
      let node = labels.get(e.id);
      if (!node) {
        node = document.createElement('div'); node.className = 'gs26-trj-label'; overlay.append(node); labels.set(e.id, node);
        // Observed during this visit (not history the page joined with): it pops in.
        node.dataset.fresh = String(e.state === 'observed' && e.seenAt > 0 && Date.now() - e.seenAt < 3000);
      }
      if (node.dataset.state !== e.state) node.dataset.state = e.state;
      if (node.dataset.kind !== e.kind) node.dataset.kind = e.kind;
      const color = stages.get(e.stage_id)?.color || STAGE_COLORS[0];
      if (node.style.getPropertyValue('--c') !== color) node.style.setProperty('--c', color);
      if (node.textContent !== e.label) node.textContent = e.label;
      const at = project(e.pos, {});
      placed.push({node, x: at.x, y: at.y, on: at.on});
    }
    // Labels close together stack upwards instead of overprinting (events seconds apart).
    placed.sort((a, b) => b.y - a.y);
    for (let i = 0; i < placed.length; i++) {
      const p = placed[i];
      let lift = 0;
      for (let j = 0; j < i; j++) {
        const q = placed[j];
        if (Math.abs(q.x - p.x) < 90 && Math.abs(q.y - q.lift - (p.y - lift)) < 15) lift = p.y - (q.y - q.lift) + 15;
      }
      p.lift = lift;
      // The text rises, the dot stays on the path.
      const transform = `translate(${p.x.toFixed(1)}px, ${p.y.toFixed(1)}px) translate(-50%, -100%)`, liftPx = lift.toFixed(1) + 'px';
      if (p.node.style.transform !== transform) p.node.style.transform = transform;
      if (p.node.style.getPropertyValue('--lift') !== liftPx) p.node.style.setProperty('--lift', liftPx);
      if (p.node.hidden !== !p.on) p.node.hidden = !p.on;
    }
    for (const [id, node] of labels) if (!keep.has(id)) { node.remove(); labels.delete(id); }
    renderer.render(scene, camera);
    updateText(t, moving);
    return moving;
  }

  let textAt = 0;
  function updateText(t, moving) {
    // While the path grows the height is written four times a second, not every frame.
    const now = performance.now();
    if (moving && now - textAt < 250 && legend.dataset.key) return;
    textAt = now;
    const primary = model?.tracks.get(model.primary);
    const text = !model?.frame ? 'Waiting for the rocket’s position' : primary?.length
      ? `Altitude ${Math.round(primary.positionAt(Math.min(t, primary.endT))[2]).toLocaleString()} m above the pad`
      : 'Waiting for the rocket’s position';
    if (status.textContent !== text) status.textContent = text;
    const multi = stages.size > 1;
    const key = [...stages.keys()].join('|') + multi;
    if (legend.dataset.key !== key) {
      legend.dataset.key = key; legend.replaceChildren();
      const row = (color, label, dashed) => {
        const r = document.createElement('div'), sw = document.createElement('span');
        sw.style.cssText = `display:inline-block;width:18px;margin-right:6px;vertical-align:middle;border-top:3px ${dashed ? 'dashed' : 'solid'} ${color};opacity:${dashed ? .7 : 1}`;
        r.append(sw, label); legend.append(r);
      };
      const names = new Map((model?.config.stages || []).map(s => [s.id, s.label]));
      if (multi) for (const [id, s] of stages) row(s.color, names.get(id) || id, false);
      else row(STAGE_COLORS[0], 'Flown', false);
      row('#c9d6e0', 'Predicted', true);
    }
  }

  return {
    update(next) {
      if (destroyed || !next) return;
      if (next !== model) { model = next; seenVersion = -1; seenPredicted = -1; }
      if (model.version === seenVersion) return;
      seenVersion = model.version;
      const now = performance.now(), ids = model.stageIds();
      // A new flight (or configuration) drops the stages it no longer has.
      for (const [id, s] of stages) if (!ids.includes(id)) { s.flown.dispose(); s.predicted.dispose(); s.rocket.remove(); stages.delete(id); }
      ids.forEach((id, index) => {
        const s = stage(id, index, ids.length), track = model.tracks.get(id);
        if (track) { const {from, count} = track.buffer.take(); if (count) s.flown.write(count, from, i => toThree([track.buffer.positions[i * 3], track.buffer.positions[i * 3 + 1], track.buffer.positions[i * 3 + 2]])); }
        if (model.predictedVersion !== seenPredicted) s.easer.set(model.predictedPoints(id), now);
      });
      seenPredicted = model.predictedVersion;
      const last = model.lastRealT();
      if (Number.isFinite(last)) growth.update(last, now);
      if (model.frame && !ground) ensureGround(2000);
      requestRender();
    },
    // The pacer follows the page's visibility itself; a shown view draws once more.
    setVisible(on) {
      if (on) requestRender();
    },
    requestRender,
    /** For tests: what is drawn. */
    stats() {
      const out = {renders, animating: pacer.pending, stages: {}, events: [...labels.values()].map(n => ({kind: n.dataset.kind, state: n.dataset.state, label: n.textContent, fresh: n.dataset.fresh === 'true'}))};
      for (const [id, s] of stages) out.stages[id] = {flown: s.flown.points, flownShown: s.flown.mesh.geometry.drawRange.count / 6 + 1, predicted: s.predicted.points, predictedStartT: s.joined[0]?.t_ms ?? null};
      return out;
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      for (const step of [() => pacer.dispose(), () => life.abort()]) try { step(); } catch { /* keep going */ }
      for (const step of [
        () => resized.disconnect(),
        () => { for (const img of tileImages) { img.onload = img.onerror = null; img.src = ''; } tileImages = []; },
        () => { for (const s of stages.values()) { s.flown.dispose(); s.predicted.dispose(); } stages.clear(); },
        () => { if (ground) { ground.geometry.dispose(); ground.material.dispose(); } groundTexture?.dispose(); groundMaterial.dispose(); },
        () => { pad.geometry.dispose(); pad.material.dispose(); },
        () => { renderer.dispose(); renderer.forceContextLoss(); },
        () => host.replaceChildren(),
      ]) try { step(); } catch { /* a dying document: the other steps still run */ }
    },
  };
}

function defaultImage(url, onload) {
  const img = new Image();
  img.decoding = 'async';
  img.onload = onload;
  img.onerror = () => {};
  img.src = url;
  return img;
}
