// Cache-only, top-down map for webviews without textured WebGL. All positions
// share the C13 Mercator projection. The caller owns playback and supplies time.
(() => {
    if (window.GS26RecordedRaster) return;

    async function decode(bytes) {
        const blob = new Blob([bytes]);
        try {
            if (typeof createImageBitmap === 'function') return await createImageBitmap(blob);
        } catch { /* Some webviews support image elements for more raster formats. */ }
        const url = URL.createObjectURL(blob);
        try {
            const image = new Image();
            image.src = url;
            await image.decode();
            return image;
        } finally {
            URL.revokeObjectURL(url);
        }
    }

    async function create(surface, prepared, imagery, rows, extent, signal) {
        const {hm, modules, buildingData} = prepared;
        const zoom = 16, world = 256 * 2 ** zoom;
        const origin = prepared.origin ?? rows[0].gps;
        const [ox, oy] = modules.terrain.worldPixel(origin[0], origin[1], zoom);
        const localX = x => ((x - ox + 1.5 * world) % world) - world / 2;
        const project = ([lat, lon]) => {
            const [x, y] = modules.terrain.worldPixel(lat, lon, zoom);
            return [localX(x), y - oy];
        };
        // Tile indices and footprint vertices refer to the same saved tile grid.
        const tiles = [];
        const canvas = document.createElement('canvas');
        const ctx = canvas.getContext('2d');
        if (!ctx) return null;
        function dispose() {
            for (const tile of tiles) tile.image.close?.();
            canvas.remove();
        }
        try {
            for (const [key, bytes] of imagery) {
                if (signal.aborted) { dispose(); return null; }
                const [z, x, y] = key.split('/').map(Number);
                const size = 256 * 2 ** (zoom - z);
                let image;
                try { image = await decode(bytes); } catch { continue; }
                tiles.push({x: localX(x * size), y: y * size - oy, size, image});
            }
            tiles.sort((a, b) => b.size - a.size);
            const centre = project([hm.lat, hm.lon]);
            const metresPerPixel = 2 * Math.PI * 6371008.8 * Math.cos(hm.lat * Math.PI / 180) / world;
            const halfArea = hm.extent_m / (2 * metresPerPixel);
            const coversLocal = ([x, y]) => Math.abs(x - centre[0]) <= halfArea &&
                Math.abs(y - centre[1]) <= halfArea &&
                tiles.some(t => x >= t.x && y >= t.y && x < t.x + t.size && y < t.y + t.size);
            if (signal.aborted || !tiles.length || (!prepared.fromCache && !coversLocal([0, 0]))) { dispose(); return null; }

            const outlines = [];
            const side = 256 * 2 ** (zoom - buildingData.z);
            const unit = side / buildingData.extent;
            for (const tile of buildingData.tiles) {
                const x = localX(tile.x * side), y = tile.y * side - oy;
                if (x > centre[0]+halfArea || y > centre[1]+halfArea ||
                    x+side < centre[0]-halfArea || y+side < centre[1]-halfArea) continue;
                const outline = new Path2D();
                let count = 0;
                for (const {ring} of tile.buildings) {
                    if (ring.length < 6) continue;
                    outline.moveTo(x + ring[0] * unit, y + ring[1] * unit);
                    for (let i = 2; i < ring.length; i += 2) {
                        outline.lineTo(x + ring[i] * unit, y + ring[i+1] * unit);
                    }
                    outline.closePath();
                    count++;
                }
                if (count) outlines.push({outline, x, y});
            }
            if (!outlines.length) { dispose(); return null; }
            const points = rows.map(row => project(row.gps));
            const span = Math.min(hm.extent_m * .5, Math.max(120, extent * 1.35)) / metresPerPixel;
            canvas.style.cssText = 'position:absolute;inset:0;width:100%;height:100%;display:block';
            surface.append(canvas);
            return {
                kind: 'flat', canvas, dispose,
                covers: gps => coversLocal(project(gps)),
                attribution: [prepared.imageryAttribution, buildingData.attribution].filter(Boolean).join(' · '),
                draw(index, marker, angle, anchor) {
                    const w = Math.max(1,surface.clientWidth), h = Math.max(1,surface.clientHeight);
                    const dpr = Math.min(devicePixelRatio || 1, 2);
                    if (canvas.width !== Math.round(w*dpr) || canvas.height !== Math.round(h*dpr)) {
                        canvas.width = Math.round(w*dpr); canvas.height = Math.round(h*dpr);
                    }
                    const scale = Math.min(w,h) / (2 * span);
                    const focus = points[anchor];
                    ctx.setTransform(dpr,0,0,dpr,0,0);
                    ctx.clearRect(0,0,w,h);
                    ctx.translate(w/2,h/2); ctx.rotate(angle-.72); ctx.scale(scale,scale);
                    ctx.translate(-focus[0],-focus[1]);
                    for (const t of tiles) ctx.drawImage(t.image,t.x,t.y,t.size,t.size);
                    ctx.lineJoin='round';
                    const radius=Math.hypot(w,h)/(2*scale);
                    for (const {outline,x,y} of outlines) {
                        if (x>focus[0]+radius || y>focus[1]+radius ||
                            x+side<focus[0]-radius || y+side<focus[1]-radius) continue;
                        ctx.lineWidth=3/scale;ctx.strokeStyle='white';ctx.stroke(outline);
                        ctx.lineWidth=1.3/scale;ctx.strokeStyle='#252b32';ctx.stroke(outline);
                    }
                    const style = getComputedStyle(surface);
                    const ink = style.getPropertyValue('--gs-accent').trim() || style.color;
                    ctx.beginPath();
                    for (let i=0;i<=index;i++) {
                        if (rows[i].start) ctx.moveTo(...points[i]);
                        else ctx.lineTo(...points[i]);
                    }
                    ctx.lineWidth=4/scale;ctx.strokeStyle='#17202b';ctx.stroke();
                    ctx.lineWidth=2/scale;ctx.strokeStyle=ink;ctx.stroke();
                    if (marker>=0) {
                        ctx.beginPath();ctx.arc(...points[marker],4/scale,0,2*Math.PI);
                        ctx.fillStyle=ink;ctx.fill();ctx.lineWidth=1.5/scale;ctx.strokeStyle='#17202b';ctx.stroke();
                    }
                }
            };
        } catch { dispose(); return null; }
    }

    window.GS26RecordedRaster = {create};
})();
