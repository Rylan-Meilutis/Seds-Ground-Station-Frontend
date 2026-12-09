// Serve a built web bundle on loopback, falling back to index.html.
// Usage: node scripts/serve-static.mjs <bundle-dir> <port> [rendering-dir]
// With rendering-dir (station_ui/rendering), /assets/three/ and /assets/models/ are served
// from it, as a station serves them next to the bundle (the maps' and replay's modules).
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const [root, port, rendering] = process.argv.slice(2);
if (!root || !port) {
  console.error('usage: serve-static.mjs <bundle-dir> <port>');
  process.exit(2);
}
const base = path.resolve(root);
const types = {
  '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css',
  '.svg': 'image/svg+xml', '.png': 'image/png', '.json': 'application/json',
};
http.createServer((req, res) => {
  const pathname = decodeURIComponent(new URL(req.url, 'http://localhost').pathname);
  if (rendering && /^\/assets\/(three|models)\//.test(pathname)) {
    const assets = path.resolve(rendering), asset = path.join(assets, pathname.slice('/assets/'.length));
    if (asset.startsWith(assets + path.sep) && fs.existsSync(asset) && fs.statSync(asset).isFile()) {
      res.setHeader('Content-Type', asset.endsWith('.js') ? 'text/javascript' : asset.endsWith('.glb') ? 'model/gltf-binary' : 'application/octet-stream');
      res.end(fs.readFileSync(asset));
      return;
    }
  }
  let file = path.join(base, pathname);
  if (!file.startsWith(base) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
    file = path.join(base, 'index.html');
  }
  res.setHeader('Content-Type', types[path.extname(file)] || 'application/octet-stream');
  res.end(fs.readFileSync(file));
}).listen(Number(port), '127.0.0.1');
