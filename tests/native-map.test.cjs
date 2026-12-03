const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');

test('native raster mode initializes tiles and markers without MapLibre or WebGL', () => {
    const elements = [];
    function element(tag) {
        const node = { tagName: tag, style: {}, children: [], listeners: {}, clientWidth: 800, clientHeight: 600,
            appendChild(child) { this.children.push(child); child.parentNode=this; },
            get lastChild() {return this.children.at(-1);},
            remove() { if(this.parentNode)this.parentNode.children=this.parentNode.children.filter(n=>n!==this); },
            attributes: {}, dataset: {},
            setAttribute(k, v) { this.attributes[k] = String(v); }, getAttribute(k) { return this.attributes[k] ?? null; },
            querySelector() { return null; }, get firstChild() { return this.children[0] || null; },
            addEventListener(name,fn) {this.listeners[name]=fn;}, removeEventListener() {},
            getBoundingClientRect() { return { width: 800, height: 600 }; },
            classList: { add() {}, remove() {}, toggle() {} },
        };
        elements.push(node);
        return node;
    }
    const container = element('div');
    const document = { getElementById(id) { return id === 'ground-map' ? container : null; },
        createElement: element, head: element('head'), body: element('body'),
        documentElement: element('html'), addEventListener() {}, querySelector() { return null; },
    };
    const window = { __gs26_prefer_raster_map: true,
        localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        addEventListener() {}, dispatchEvent() {}, matchMedia() { return { matches: false }; },
        location: { protocol: 'dioxus:' },
    };
    const context = vm.createContext({ window, document, navigator: {}, console,
        setTimeout() { return 1; }, clearTimeout() {}, setInterval() { return 1; }, clearInterval() {},
        requestAnimationFrame() { return 1; }, cancelAnimationFrame() {},
        CustomEvent: class {}, URL, performance: { now: () => 0 },
    });
    vm.runInContext((d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(path.join(d,f),'utf8')).join(''))(path.join(__dirname,'../static/ground_map')), context);
    // Call the implementation directly so its public error guard cannot hide failure.
    vm.runInContext('initGroundMap("gs26://local/tiles/{z}/{x}/{y}.jpg", 42, -78, 10, 15, "Rocket")', context);
    assert.equal(window.__gs26_map_fallback_mode, 'raster');
    const images = elements.filter(node => node.tagName === 'img');
    assert.ok(images.length > 0);
    assert.ok(images.every(image => /^gs26:\/\/local\/tiles\/10\//.test(image.src)));
    vm.runInContext('applyGroundMapMarkers(42, -78, 42.001, -78.001)', context);
    assert.ok(elements.some(node => node.textContent === '🚀'));
    assert.ok(elements.some(node => node.textContent === '🧍'));
    assert.equal(elements.filter(node=>node.tagName==='img').length, images.length,
        'telemetry updates must reuse decoded tile images');
    const before=vm.runInContext('rasterFallbackCenterLon',context);
    container.listeners.pointerdown({clientX:100,clientY:100,button:0,pointerId:1});
    container.listeners.pointermove({clientX:180,clientY:100,pointerId:1});
    container.listeners.pointerup({pointerId:1});
    assert.notEqual(vm.runInContext('rasterFallbackCenterLon',context),before);
    // Scroll zooms smoothly (a 450 px wheel turn is a level, as MapLibre); + and - step whole levels.
    container.listeners.wheel({deltaY:-100,preventDefault(){}});
    assert.ok(Math.abs(vm.runInContext('rasterFallbackZoom',context)-(10+100/450))<1e-9);
    container.listeners.keydown({key:'-',preventDefault(){}});
    assert.equal(vm.runInContext('rasterFallbackZoom',context),9);
    vm.runInContext('renderRasterFallbackMap();renderRasterFallbackMap();', context);
    assert.deepEqual(elements.filter(n=>n.tagName==='button').map(n=>n.className),
        ['gs26-raster-zoom-in','gs26-raster-zoom-out','gs26-map-center-control','gs26-map-north-control'],'zoom, locate and compass, not duplicated');
});

test('tab navigation hides overlay scrollbars without disabling scrolling', () => {
    const source = fs.readFileSync(path.join(__dirname, '../src/telemetry_dashboard/dashboard_component.rs'), 'utf8');
    assert.match(source, /gs26-tab-nav[^\n]+overflow-x:auto[^\n]+scrollbar-width:none/);
    assert.match(source, /gs26-tab-nav::-webkit-scrollbar[^\n]+display:none/);
});

test('embedded media grants scripts/forms/downloads without popup or top-navigation authority',()=>{
    const source=fs.readFileSync(path.join(__dirname,'../src/telemetry_dashboard/media/media_tool_tab.rs'),'utf8');
    assert.match(source,/"sandbox"\s*:\s*"allow-scripts allow-same-origin allow-forms allow-downloads"/);
    assert.doesNotMatch(source,/allow-popups|allow-top-navigation/);
});

test('GroundStation and RRLS markers show live and saved positions on both renderers', () => {
    const elements = [];
    function element(tag) {
        const node = { tagName: tag, style: {}, children: [], listeners: {}, clientWidth: 800, clientHeight: 600,
            appendChild(child) { this.children.push(child); child.parentNode=this; },
            get lastChild() {return this.children.at(-1);},
            remove() { if(this.parentNode)this.parentNode.children=this.parentNode.children.filter(n=>n!==this); },
            attributes: {}, dataset: {},
            setAttribute(k, v) { this.attributes[k] = String(v); }, getAttribute(k) { return this.attributes[k] ?? null; },
            querySelector() { return null; }, get firstChild() { return this.children[0] || null; },
            addEventListener(name,fn) {this.listeners[name]=fn;}, removeEventListener() {},
            getBoundingClientRect() { return { width: 800, height: 600 }; },
            classList: { add() {}, remove() {}, toggle() {} },
        };
        elements.push(node);
        return node;
    }
    const container = element('div');
    const document = { getElementById(id) { return id === 'ground-map' ? container : null; },
        createElement: element, head: element('head'), body: element('body'),
        documentElement: element('html'), addEventListener() {}, querySelector() { return null; },
    };
    const window = { __gs26_prefer_raster_map: true,
        localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        addEventListener() {}, dispatchEvent() {}, matchMedia() { return { matches: false }; },
        location: { protocol: 'dioxus:' },
        __gs26_pending_stations: [{role:'gs',lat:42.0005,lon:-78.0005,live:false}],
    };
    const context = vm.createContext({ window, document, navigator: {}, console,
        setTimeout() { return 1; }, clearTimeout() {}, setInterval() { return 1; }, clearInterval() {},
        requestAnimationFrame() { return 1; }, cancelAnimationFrame() {},
        CustomEvent: class {}, URL, performance: { now: () => 0 },
    });
    vm.runInContext((d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(path.join(d,f),'utf8')).join(''))(path.join(__dirname,'../static/ground_map')), context);
    // Stations pushed before the map script loaded are picked up at load.
    assert.equal(vm.runInContext('stationMarkers.length', context), 1);
    vm.runInContext('initGroundMap("gs26://local/tiles/{z}/{x}/{y}.jpg", 42, -78, 10, 15, "Rocket")', context);
    const visible = () => container.children.flatMap(function walk(n){return [n,...(n.children||[]).flatMap(walk)];})
        .filter(n => n.textContent === 'GS' || n.textContent === 'RRLS' || n.textContent === 'Pad');
    assert.deepEqual(visible().map(n => [n.textContent, n.style.border]), [['GS', '2px dashed #fbbf24']]);
    window.setGroundMapStations([{role:'gs',lat:42.0005,lon:-78.0005,live:true},{role:'rrls',lat:41.999,lon:-77.999,live:false},
        {role:'rocket',lat:42,lon:-78},{role:'rrls',lat:95,lon:0},{role:'pad',lat:42.0002,lon:-77.9995,live:false}]);
    assert.deepEqual(visible().map(n => [n.textContent, n.style.border]),
        [['GS', '2px solid #f8fafc'], ['RRLS', '2px dashed #fbbf24'], ['Pad', '2px dashed #fbbf24']], 'unknown roles, duplicates and bad coordinates are ignored; the served pad is a saved badge');
    const features = JSON.parse(JSON.stringify(vm.runInContext('overlayFeatureCollection(null, null, NaN, stationMarkers)', context).features));
    assert.deepEqual(features.map(f => [f.properties.role, f.properties.station, f.properties.icon, f.geometry.coordinates]), [
        ['station', 'gs', 'gs26-station-gs-live', [-78.0005, 42.0005]],
        ['station', 'rrls', 'gs26-station-rrls-saved', [-77.999, 41.999]],
        ['station', 'pad', 'gs26-station-pad-saved', [-77.9995, 42.0002]],
    ]);
    const style = vm.runInContext('makeMapStyle("gs26://local/tiles/{z}/{x}/{y}.jpg", 12)', context);
    const ids = style.layers.map(layer => layer.id);
    assert.ok(ids.indexOf('gs26-station-layer') < ids.indexOf('gs26-rocket-layer'), 'rocket draws above stations');
    window.setGroundMapStations([]);
    assert.deepEqual(visible(), []);
});
