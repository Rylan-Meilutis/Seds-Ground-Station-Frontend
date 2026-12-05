// A synthetic station for the performance smoke: serves a built web bundle,
// answers the API with the contract examples, streams TelemetryBatch frames
// over /ws at a chosen rate and serves flat imagery tiles, a synthetic
// heightmap and synthetic buildings for the maps. Loopback only; nothing
// leaves the machine.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import zlib from 'node:zlib';
import {createHash} from 'node:crypto';

const ui = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const example = name => JSON.parse(fs.readFileSync(path.join(ui, 'docs/api-examples', name + '.json'), 'utf8'));
const fixture = name => JSON.parse(fs.readFileSync(path.join(ui, 'tests/fixtures/backend-contract', name + '.json'), 'utf8'));

export const PAD = (() => {
  const p = fixture('replay-trajectory/flight').points[0];
  return {lat: p.latitude, lon: p.longitude, alt: p.altitude_m};
})();

/** A flat 256x256 PNG (served for any imagery tile; browsers sniff the type). */
function flatPng(r, g, b) {
  const crc = buf => zlib.crc32(buf);
  const chunk = (type, data) => {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type), data]);
    const sum = Buffer.alloc(4); sum.writeUInt32BE(crc(body) >>> 0);
    return Buffer.concat([len, body, sum]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(256, 0); ihdr.writeUInt32BE(256, 4); ihdr[8] = 8; ihdr[9] = 2;
  const row = Buffer.alloc(1 + 256 * 3);
  for (let x = 0; x < 256; x++) { row[1 + x * 3] = r; row[2 + x * 3] = g; row[3 + x * 3] = b; }
  const raw = Buffer.concat(Array.from({length: 256}, () => row));
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
const TILE = flatPng(0x8a, 0x7a, 0x5c);

/** A synthetic heightmap in the station's gs26.heightmap encoding (the app also asks for the inner 3 km). */
function heightmap(extent = 12000, size = 129) {
  const base = Math.floor(PAD.alt - 30), bytes = Buffer.alloc(size * size * 2);
  for (let r = 0; r < size; r++) for (let c = 0; c < size; c++) {
    const e = -extent / 2 + c * extent / (size - 1), n = extent / 2 - r * extent / (size - 1);
    const h = PAD.alt + 60 * Math.exp(-(((e + 1800) / 1200) ** 2 + ((n - 1500) / 900) ** 2)) + 8 * Math.sin(e / 700) * Math.cos(n / 900);
    bytes.writeUInt16LE(Math.max(0, Math.round((h - base) / 0.1)), (r * size + c) * 2);
  }
  return {available: true, format: 'gs26.heightmap', version: 1, lat_deg: PAD.lat, lon_deg: PAD.lon, extent_m: extent, size, spacing_m: extent / (size - 1), zoom: 12,
    min_m: base, max_m: base + 110, encoding: 'u16le-base64', base_m: base, scale_m: 0.1, values: bytes.toString('base64'), exact_fraction: 1, coverage: 1,
    source: 'synthetic', attribution: 'Terrain: synthetic test grid'};
}

/**
 * Synthetic buildings around the pad in the station's gs26.buildings reply: v2 (with appearance:
 * types, levels, materials, a pitched roof on every third block) when the app asks for it.
 */
function buildings(v2) {
  const z = 15, n = 2 ** z, rad = PAD.lat * Math.PI / 180;
  const fx = (PAD.lon + 180) / 360 * n, fy = (1 - Math.log(Math.tan(rad) + 1 / Math.cos(rad)) / Math.PI) / 2 * n;
  const tiles = []; let total = 0;
  for (let dx = -2; dx <= 2; dx++) for (let dy = -2; dy <= 2; dy++) {
    const out = [0x47, 0x53, 0x42, v2 ? 0x32 : 0x31], varint = v => { while (v >= 0x80) { out.push((v & 0x7f) | 0x80); v = Math.floor(v / 128); } out.push(v); };
    const zig = v => (v < 0 ? -2 * v - 1 : 2 * v), list = [];
    for (let i = 0; i < 8; i++) for (let j = 0; j < 8; j++) {
      const x = 200 + i * 470, y = 200 + j * 470, h = 4 + ((i * 7 + j * 13 + dx * 5 + dy * 3 + 40) % 9) * 3;
      // L-shaped blocks; with v2 every third is a four-cornered house (it gets a pitched roof).
      list.push({top: h, ring: v2 && list.length % 3 === 0 ? [[x, y], [x + 260, y], [x + 260, y + 180], [x, y + 180]] : [[x, y], [x + 260, y], [x + 260, y + 180], [x + 120, y + 180], [x + 120, y + 300], [x, y + 300]]});
    }
    varint(list.length);
    for (const b of list) { varint(b.top * 10); varint(0); varint(b.ring.length); let px = 0, py = 0; for (const [x, y] of b.ring) { varint(zig(x - px)); varint(zig(y - py)); px = x; py = y; } }
    // Every third a house with a gabled roof, the others a type, levels and a wall material.
    if (v2) list.forEach((b, i) => out.push(...(i % 3 === 0 ? [0b0010_1001, 1, 1 + (i % 7), 2] : [0b0000_1011, 2 + (i % 3), 1 + (i % 4), 1 + (i % 7)])));
    tiles.push({x: Math.floor(fx) + dx, y: Math.floor(fy) + dy, count: list.length, data: Buffer.from(out).toString('base64')}); total += list.length;
  }
  return {available: true, format: 'gs26.buildings', version: 1, encoding: v2 ? 'gs26-bldg-v2-base64' : 'gs26-bldg-v1-base64', tile_zoom: z, extent: 4096, lat_deg: PAD.lat, lon_deg: PAD.lon,
    radius_m: 6000, buildings: total, truncated: false, tiles, source: 'synthetic', attribution: 'Buildings: synthetic test blocks', license: 'test'};
}

function frame(msg) {
  const body = Buffer.from(JSON.stringify(msg));
  let header;
  if (body.length < 126) header = Buffer.from([0x81, body.length]);
  else if (body.length < 65536) header = Buffer.from([0x81, 126, body.length >> 8, body.length & 255]);
  else { header = Buffer.alloc(10); header[0] = 0x81; header[1] = 127; header.writeBigUInt64BE(BigInt(body.length), 2); }
  return Buffer.concat([header, body]);
}

// A flight-like mix (share of rows): accelerometer at half the rate, the
// rest shared; GPS walks the target north-east so the maps have to follow.
const MIX = [['FC', 'ACCEL_DATA', 3, 0.4], ['FC', 'GYRO_DATA', 3, 0.05], ['DAQ', 'LOADCELL_WEIGHT_KG', 1, 0.15], ['DAQ', 'COMBUSTION_CHAMBER_PRESSURE', 1, 0.15],
  ['FC', 'GPS_DATA', 3, 0.05], ['VB', 'VALVE_STATE', 3, 0.05], ['FC', 'BAROMETER_DATA', 3, 0.1], ['PB', 'BATTERY_VOLTAGE', 1, 0.05]];

export async function startStation({bundle, layout = example('layout.full'), tileDelayMs = 0} = {}) {
  const root = path.resolve(bundle);
  const session = {...example('auth-session.anonymous'), authenticated: true, anonymous: false, username: 'perf', roles: [], permissions: {view_data: true, send_commands: false}};
  const replies = {
    '/api/auth/session': session,
    '/api/layout': layout,
    '/api/map_config': {...example('map-config'), default_center_lat: PAD.lat, default_center_lon: PAD.lon, default_zoom: 13},
    '/api/network_topology': example('network-topology'),
    '/api/action_policy': example('action-policy'),
    '/api/vehicle': {},
  };
  let terrain = null, blocks = null;
  const requests = new Map();
  const sockets = new Set();
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://localhost'), pathname = url.pathname;
    requests.set(pathname, (requests.get(pathname) || 0) + 1);
    if (pathname.startsWith('/tiles/')) {
      res.setHeader('Content-Type', 'image/png'); res.setHeader('Cache-Control', 'max-age=3600');
      // tileDelayMs: a station over Wi-Fi rather than loopback.
      if (tileDelayMs > 0) setTimeout(() => res.end(TILE), tileDelayMs); else res.end(TILE);
      return;
    }
    // Mission Live's programme page and its scripts (station_ui), with a flight in progress.
    const programme = {'/program': 'pages/program.html', '/assets/program-art.js': 'scripts/program-art.js', '/assets/stream-sequence-visuals.js': 'scripts/stream-sequence-visuals.js',
      '/assets/program-diagram.js': 'scripts/program-diagram.js', '/assets/program-studio.js': 'scripts/program-studio.js', '/assets/program-audio.js': 'scripts/program-audio.js',
      '/assets/stay-awake.js': 'scripts/stay-awake.js', '/assets/hls.min.js': 'vendor/hls.min.js'}[pathname];
    if (programme) {
      res.setHeader('Content-Type', pathname === '/program' ? 'text/html' : 'text/javascript');
      res.end(fs.readFileSync(path.join(ui, 'station_ui', programme)));
      return;
    }
    if (pathname.startsWith('/api/')) {
      res.setHeader('Content-Type', 'application/json');
      let data = replies[pathname];
      if (pathname === '/api/system/time') data = {utc_ms: Date.now()};
      else if (pathname === '/api/terrain/heightmap') {
        const extent = Number(url.searchParams.get('extent_m')) || 12000, size = Number(url.searchParams.get('size')) || 129;
        data = (terrain ||= new Map()).get(`${extent}/${size}`) || terrain.set(`${extent}/${size}`, heightmap(extent, size)).get(`${extent}/${size}`);
      }
      else if (pathname === '/api/terrain/status') data = {available: true, coverage: 1, exact_fraction: 1};
      else if (pathname === '/api/buildings') {
        const v2 = url.searchParams.get('encoding') === 'gs26-bldg-v2';
        data = (blocks ||= new Map()).get(v2) || blocks.set(v2, buildings(v2)).get(v2);
      }
      else if (pathname === '/api/flight_phases') data = flightTrack();
      else if (pathname === '/api/media-assets/program/state') data = programState(url);
      else if (pathname === '/api/media-assets/program/audio') data = {enabled: false, generation: 1, cursor: 0, frames: []};
      res.end(JSON.stringify(data === undefined ? [] : data));
      return;
    }
    // The station serves the 3D modules from this repository's station_ui.
    const three = path.join(ui, 'station_ui/rendering/three');
    const [base, relative] = pathname.startsWith('/assets/three/') ? [three, pathname.slice('/assets/three/'.length)]
      : [root, pathname === '/' || !path.extname(pathname) ? 'index.html' : pathname.slice(1)];
    const file = path.resolve(base, relative);
    if (!file.startsWith(base + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) { res.statusCode = 404; res.end(); return; }
    const mime = {'.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.json': 'application/json', '.glb': 'model/gltf-binary'};
    res.setHeader('Content-Type', mime[path.extname(file)] || 'application/octet-stream');
    res.end(fs.readFileSync(file));
  });
  server.on('upgrade', (req, socket) => {
    if (!req.url.startsWith('/ws')) { socket.destroy(); return; }
    const accept = createHash('sha1').update(req.headers['sec-websocket-key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
    socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
    sockets.add(socket);
    socket.on('close', () => sockets.delete(socket)); socket.on('error', () => sockets.delete(socket)); socket.on('data', () => {});
    socket.write(frame({ty: 'NetworkTime', data: {timestamp_ms: Date.now()}}));
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const origin = `http://127.0.0.1:${server.address().port}`;

  let seq = 0, timer = null, sent = 0;
  // The track's clock: a point keeps its timestamp, so the track changes only
  // when telemetry adds points (a real station's does not move while idle).
  const trackT0 = Date.now();
  // The station's phase-segmented track: the streamed GPS path so far, every 200th row.
  const flightTrack = () => {
    const points = [];
    for (let i = 0; i <= seq; i += 200) points.push({timestamp_ms: trackT0 + i * 2, latitude: PAD.lat + i * 2e-7, longitude: PAD.lon + i * 2e-7, altitude_m: PAD.alt + (i % 4000) / 4, phase: 'coast'});
    return {points: points.slice(-500), phases: [{phase: 'coast', start_ms: trackT0, end_ms: null}], events: [], source_sender_id: 'FC', current_phase: 'coast'};
  };
  const batch = (count, now) => {
    const rows = [];
    for (let i = 0; i < count; i++) {
      // A fixed low-discrepancy pick keeps every run's mix identical.
      const pick = (seq * 0.618034) % 1; let acc = 0, chosen = MIX[0];
      for (const m of MIX) { acc += m[3]; if (pick < acc) { chosen = m; break; } }
      const [sender, ty, n] = chosen, t = now - 50 + Math.floor(i * 50 / count);
      const values = Array.from({length: n}, (_, k) => ty === 'GPS_DATA' ? [PAD.lat + seq * 2e-7, PAD.lon + seq * 2e-7, PAD.alt + (seq % 4000) / 4][k]
        : ty === 'VALVE_STATE' ? (seq >> (k + 9)) & 1 : ty === 'BATTERY_VOLTAGE' ? 14 + Math.sin(seq / 900) : Math.sin(seq / 50 + k) * 100);
      rows.push({timestamp_ms: t, sender_id: sender, data_type: ty, values});
      seq++;
    }
    return rows;
  };
  // The programme in flight, no camera: its trajectory grows one point per 100 streamed rows
  // (4 Hz at the default rate) and stands still while nothing streams, like a station's.
  const programState = url => {
    const n = Math.floor(seq / 100), [cycle, after] = String(url.searchParams.get('trajectory_after') || '').split('.').map(Number), from = cycle === 1 ? after : 0, points = [];
    for (let i = from; i < n; i++) { const s = i * 0.25; points.push({t_ms: trackT0 + i * 250, lat: PAD.lat + s * 2e-6, lon: PAD.lon + s * 4e-6, alt_m: PAD.alt + Math.max(5, 120 * s - 4.9 * s * s), track: 'stage-1'}); }
    return {server_now_ms: Date.now(), streams: [], diagram_topology: null, studio: null, vehicle_geometry_hash: null,
      broadcast: {label: 'Perf flight', layout: 'hero', featured_stream_id: null, hidden_stream_ids: [], delay_seconds: 0, replay: null, comms_audio_enabled: false, commentary_audio_enabled: false, tiles: []},
      telemetry: {phase: 'InFlight', test_fire_mode: false, profile: 'flight', stats: [], cycle_seconds: 5, stats_per_page: 3, t_clock: 'T+ 00:30'},
      trajectory: url.searchParams.has('trajectory_after') ? {schema: 'gs26.program_trajectory', version: 1, cycle: 1, reset: cycle !== 1, cursor: '1.' + Math.max(n, from || 0),
        config: {liftoff_altitude_m: 30, stages: [{id: 'stage-1', label: 'Single stage', separates: false, tracked: false}], events: []},
        pad: {lat: PAD.lat, lon: PAD.lon, alt_m: PAD.alt}, points, events: [{id: 'liftoff', kind: 'liftoff', label: 'Liftoff', stage_id: 'stage-1', t_ms: trackT0, lat: PAD.lat, lon: PAD.lon, alt_m: PAD.alt}], predicted: null} : null};
  };
  const broadcast = msg => { const f = frame(msg); for (const s of sockets) s.write(f); };
  return {
    origin, session, sockets, requests,
    broadcast,
    /** Streams `rate` rows per second in 50 ms batches until stopped. */
    stream(rate) {
      this.stop();
      const per = Math.max(1, Math.round(rate / 20));
      timer = setInterval(() => { const rows = batch(per, Date.now()); sent += rows.length; broadcast({ty: 'TelemetryBatch', data: rows}); }, 50);
    },
    stop() { if (timer) clearInterval(timer); timer = null; },
    get sent() { return sent; },
    /** Imagery tiles served so far. */
    get tilesServed() { let n = 0; for (const [p, c] of requests) if (p.startsWith('/tiles/')) n += c; return n; },
    close() { this.stop(); for (const s of sockets) s.destroy(); return new Promise(resolve => server.close(resolve)); },
  };
}
