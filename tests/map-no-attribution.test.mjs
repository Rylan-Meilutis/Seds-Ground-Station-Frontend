// Map credits (imagery, terrain, buildings) are listed on the About page and in
// the watch apps' Settings, never drawn on a map. Every map the app creates
// turns MapLibre's attribution control off, and no map code draws credit text.
import assert from 'node:assert/strict';
import {readFileSync, readdirSync, statSync} from 'node:fs';
import {join, relative} from 'node:path';
import test from 'node:test';

const root = new URL('..', import.meta.url).pathname;
const skip = new Set(['vendor', 'target', 'node_modules']);

function files(dir, exts) {
  const out = [];
  for (const name of readdirSync(dir)) {
    if (skip.has(name)) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) out.push(...files(path, exts));
    else if (exts.some(e => name.endsWith(e))) out.push(path);
  }
  return out;
}

const sources = [...files(join(root, 'static'), ['.js']), ...files(join(root, 'src'), ['.rs', '.js'])]
  .map(path => ({path: relative(root, path), text: readFileSync(path, 'utf8')}));

test('every MapLibre map turns the attribution control off', () => {
  let maps = 0;
  for (const {path, text} of sources) {
    for (const match of text.matchAll(/new\s+(?:window\.)?maplibre(?:gl)?\.Map\(\s*\{/g)) {
      maps++;
      // The options object: from its opening brace to the matching close.
      let depth = 0, end = match.index + match[0].length - 1;
      for (; end < text.length; end++) {
        if (text[end] === '{') depth++;
        else if (text[end] === '}' && --depth === 0) break;
      }
      const options = text.slice(match.index, end + 1);
      assert.match(options, /attributionControl\s*:\s*false/, `${path}: a map without attributionControl:false`);
    }
  }
  assert.ok(maps >= 2, `expected the ground map and the dashboard map card, found ${maps}`);
});

test('map code draws no credit text', () => {
  const mapCode = sources.filter(({path}) => /ground_map|map_3d|map-3d|\/map\/|special_cards/.test(path));
  assert.ok(mapCode.length > 0);
  for (const {path, text} of mapCode) {
    const code = text.split('\n').filter(line => !/^\s*(\/\/|\*|\/\*)/.test(line)).join('\n');
    assert.doesNotMatch(code, /addControl\([^)]*Attribution/, `${path}: adds an attribution control`);
    assert.doesNotMatch(code, /customAttribution/, `${path}: sets a custom attribution`);
  }
});
