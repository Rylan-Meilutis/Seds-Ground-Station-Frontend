// Each host owns its drawing surfaces and its external cursor.
(() => {
    if (window.GS26RecordedTerrain) return;
    const GAP_MS = 5000;
    const wireNote = 'Map unavailable. Showing recorded track.';
    const within = (n,lo,hi) => Number.isFinite(n) && n>=lo && n<=hi;

    // Keep provider credits as plain text. Each source wraps independently.
    function showSources(target,text) {
        target.replaceChildren();
        for(const group of String(text || '').split(' · ')){
            if(!group.trim())continue;
            const source=document.createElement('span');
            const names=group.split(', ');
            for(const [index,name] of names.entries()){
                const part=document.createElement('span');
                part.textContent=index===names.length-1?name:name+', ';
                source.append(part);
            }
            target.append(source);
        }
    }

    function recordedRows(points) {
        const rows=[];
        let broken=true;
        if (!Array.isArray(points) || points.length>8192) return rows;
        for (const p of points) {
            const last=rows.at(-1);
            if (!p || !Number.isSafeInteger(p.timestamp_ms) || !within(p.latitude,-90,90)
                || !within(p.longitude,-180,180) || !within(p.altitude_m,-20000,10000000)
                || (Math.abs(p.latitude)<1e-6 && Math.abs(p.longitude)<1e-6)
                || (last && p.timestamp_ms<=last.t)) { broken=true; continue; }
            const velocity=p.velocity_ned;
            const speed=Array.isArray(velocity) && velocity.length===3 && velocity.every(Number.isFinite)
                ? Math.hypot(...velocity) : null;
            rows.push({t:p.timestamp_ms, gps:[p.latitude,p.longitude,p.altitude_m], speed,
                start:broken || p.break_before===true || (last && p.timestamp_ms-last.t>GAP_MS)});
            broken=false;
        }
        return rows;
    }

    function position(rows,t) {
        let lo=0,hi=rows.length;
        while (lo<hi) {
            const mid=Math.floor((lo+hi)/2);
            if (rows[mid].t<=t) lo=mid+1;
            else hi=mid;
        }
        const index=lo-1, fix=rows[index];
        const inGap=fix && t>fix.t && (t-fix.t>GAP_MS || rows[lo]?.start);
        return {index, marker:fix && !inGap ? index : -1};
    }

    function localPoint(gps,origin) {
        const [lat,lon,alt]=gps;
        return [((lon-origin[1]+540)%360-180)*111195*Math.cos(origin[0]*Math.PI/180),
            alt-origin[2],-(lat-origin[0])*111195];
    }

    function canvasFor(surface) {
        const c=document.createElement('canvas');
        c.style.cssText='width:100%;height:100%;display:block;position:absolute;inset:0';
        surface.append(c);
        return c;
    }

    function drawWire(canvas, path, index, marker, yaw, extent, anchor) {
        const ctx=canvas.getContext('2d');
        if (!ctx) return;
        const w=canvas.clientWidth||1,h=canvas.clientHeight||1,dpr=Math.min(devicePixelRatio||1,2);
        if (canvas.width!==Math.round(w*dpr) || canvas.height!==Math.round(h*dpr)) {
            canvas.width=Math.round(w*dpr);canvas.height=Math.round(h*dpr);
        }
        ctx.setTransform(dpr,0,0,dpr,0,0);ctx.clearRect(0,0,w,h);
        const style=getComputedStyle(canvas),ink=style.color || '#576778';
        const accent=style.getPropertyValue('--gs-accent').trim() || ink;
        const scale=Math.min(w*.38,h*.37)/extent, sn=Math.sin(yaw),cs=Math.cos(yaw);
        const [cx,cy,cz]=path[anchor]?.p || [0,0,0];
        const xy=([x,y,z])=>[w*.5+((x-cx)*cs-(z-cz)*sn)*scale,
            h*.63+(((x-cx)*sn+(z-cz)*cs)*.42-(y-cy)*.88)*scale];
        ctx.lineWidth=1;ctx.strokeStyle=ink;ctx.globalAlpha=.24;ctx.beginPath();
        for (let i=-4;i<=4;i++) {
            const q=extent*i/4;
            ctx.moveTo(...xy([q,0,-extent]));ctx.lineTo(...xy([q,0,extent]));
            ctx.moveTo(...xy([-extent,0,q]));ctx.lineTo(...xy([extent,0,q]));
        }
        ctx.stroke();ctx.globalAlpha=1;ctx.lineWidth=2;ctx.strokeStyle=accent;ctx.beginPath();
        for(let i=0;i<=index;i++){
            const [x,y]=xy(path[i].p);
            if(path[i].start)ctx.moveTo(x,y);else ctx.lineTo(x,y);
        }
        ctx.stroke();
        if(marker>=0){
            ctx.fillStyle=accent;ctx.beginPath();ctx.arc(...xy(path[marker].p),4,0,2*Math.PI);ctx.fill();
        }
    }

    function rasterBytes(value) {
        if(typeof value!=='string' || value.length>2*1024*1024*4/3+64)return null;
        const encoded=value.replace(/^data:image\/(?:jpeg|png|webp);base64,/,'');
        if(!/^[A-Za-z0-9+/]+={0,2}$/.test(encoded))return null;
        try {
            const raw=atob(encoded), a=Uint8Array.from(raw,c=>c.charCodeAt(0));
            const jpeg=a[0]===255&&a[1]===216;
            const png=a[0]===137&&a[1]===80&&a[2]===78&&a[3]===71;
            const webp=a[0]===82&&a[1]===73&&a[2]===70&&a[3]===70&&a[8]===87&&a[9]===69;
            return jpeg||png||webp?a:null;
        }catch{return null;}
    }

    async function localModules(folder) {
        const url=new URL(folder.replace(/\/?$/,'/'),document.baseURI);
        if(url.origin!==new URL(document.baseURI).origin)throw Error('Local modules unavailable');
        const modules=await Promise.all(['three.module.js','terrain.js','buildings.js','replay-scene.js']
            .map(name=>import(new URL(name,url).href)));
        return {T:modules[0],terrain:modules[1],buildings:modules[2],track:modules[3]};
    }

    function mount(root,source) {
        root.r1Terrain?.dispose();
        const surface=root.querySelector('[data-terrain-surface]'), note=root.querySelector('[data-terrain-note]');
        const credits=root.querySelector('[data-terrain-credits]');
        if(credits)credits.hidden=true;
        const rows=recordedRows(source.points), origin=rows[0]?.gps;
        const followButton=root.ownerDocument?.getElementById(root.id+'-follow');
        const altitude=root.querySelector('[data-terrain-chip="altitude"]');
        const speed=root.querySelector('[data-terrain-chip="speed"]');
        const north=root.querySelector('[data-terrain-chip="north"]');
        const bearing=root.querySelector('[data-terrain-bearing]');
        const unit=source.metric?'m':'ft', scale=source.metric?1:1/.3048;
        let following=false, anchor=0;
        if(followButton)followButton.hidden=!rows.length;
        if(north)north.hidden=!rows.length;
        function reading(element,label,metres,suffix){
            if(!element)return;
            const available=Number.isFinite(metres);
            element.hidden=!available;
            element.textContent=available?label+' '+Math.round(metres*scale).toLocaleString()+' '+unit+suffix:'';
        }
        const wire=canvasFor(surface), life=new AbortController();
        const path=rows.map(row=>({start:row.start,p:localPoint(row.gps,origin)}));
        const extent=Math.max(25,...path.map(v=>Math.hypot(...v.p)));
        let loading=source.mayHaveGround===true;
        let ground=null,prepared=null, t=Number(root.dataset.cursorMs), yaw=.72,drag=null;
        const active=()=>!life.signal.aborted && root.isConnected && root.r1Terrain===api;
        // Snapshot the local C13 coverage index once. There is no cache read on an ordinary
        // cursor tick. At most two jobs can be outstanding, and the latest cursor wins.
        let coverage=null, notify=null, endWatch=null, wanted=null, epoch=0, groundArea=null;
        const jobs=new Map(), failedAreas=new Set(), missedTiles=new Map();
        let groundZoom=0;
        function rasterCell(gps,zoom){
            const size=2**zoom, rad=gps[0]*Math.PI/180;
            const x=Math.floor((gps[1]+180)/360*size);
            const y=Math.floor((1-Math.asinh(Math.tan(rad))/Math.PI)/2*size);
            return x+'/'+y;
        }
        function chooseArea() {
            if(!coverage)return;
            const {marker}=position(rows,t);
            const gps=rows[marker]?.gps;
            let next=null, distance=Infinity;
            if(gps && ground && ground.covers(gps))next=groundArea;
            else if(gps){
                coverage.forEach((centre,i)=>{
                    if(failedAreas.has(i))return;
                    const [x,,z]=localPoint(gps,[centre[0],centre[1],gps[2]]);
                    if(Math.abs(x)>6000 || Math.abs(z)>6000)return;
                    // In overlapping DEMs, do not alternate two partial rasters endlessly.
                    // A tile boundary can change coverage; moving within one cannot.
                    if(i===groundArea){
                        missedTiles.set(i,{zoom:groundZoom,cell:rasterCell(gps,groundZoom)});
                        return;
                    }
                    const miss=missedTiles.get(i);
                    if(miss && miss.cell===rasterCell(gps,miss.zoom))return;
                    const d=x*x+z*z;
                    if(d<distance){next=i;distance=d;}
                });
            }
            if(next!==wanted){
                wanted=next;epoch++;
                for(const job of jobs.values())if(!job.installed)job.abort.abort();
            }
            loading=next!==null && next!==groundArea;
            if(!loading || jobs.has(epoch) || jobs.size>=2)return;
            jobs.set(epoch,{area:next,marker,gps,abort:new AbortController()});
            notify([epoch,next,gps[0],gps[1]]);
        }
        const valid = ticket => active() && (ticket==null || (ticket===epoch && jobs.has(ticket)));
        function render(){
            if(!active())return;
            const {index,marker}=position(rows,t);
            const shown=ground && ground.covers(rows[Math.max(index,0)].gps);
            if(following && marker>=0)anchor=marker;
            if(followButton){
                followButton.setAttribute('aria-pressed',String(following));
                followButton.disabled=marker<0;
            }
            reading(altitude,'Altitude',rows[marker]?.gps[2],'');
            reading(speed,'Speed',rows[marker]?.speed,'/s');
            if(bearing){
                const northAngle=shown && ground.kind==='flat'?yaw-.72:
                    Math.atan2(Math.sin(yaw),Math.cos(yaw)*(shown?2/Math.sqrt(13):.42));
                bearing.style.transform='rotate('+northAngle+'rad)';
            }
            root.dataset.mapRecording=source.recording;
            root.dataset.mapCursor=Number.isFinite(t)?String(t):'';
            root.dataset.recordedFix=marker<0?'':String(rows[marker].t);
            root.dataset.terrainMode=shown?(ground.kind==='flat'?'flat':'cached'):'wireframe';
            surface.setAttribute?.('aria-label',shown?(ground.kind==='flat'?'Recorded 2D map':'Recorded 3D track'):'Recorded track wireframe');
            root.dataset.sceneryState=shown?'ready':loading?'loading':'unavailable';
            const status=shown?(ground.kind==='flat'?'Showing the saved map in 2D.':''):loading?'Loading saved scenery.':wireNote;
            note.textContent=!rows.length?'No recorded track.':marker<0?'No recorded position at this time.':status;
            note.hidden=!note.textContent;
            wire.style.display=shown?'none':'block';
            if(ground)ground.canvas.style.display=shown?'block':'none';
            if(credits)credits.hidden=!shown || !ground.attribution;
            if(shown)ground.draw(index,marker,yaw,anchor);
            else drawWire(wire,path,index,marker,yaw,extent,anchor);
        }
        followButton?.addEventListener('click',()=>{
            if(position(rows,t).marker<0)return;
            following=!following;
            render();
        },{signal:life.signal});
        const listen=(ev,fn)=>surface.addEventListener(ev,fn,{signal:life.signal});
        surface.tabIndex=0;
        surface.style.touchAction='pan-y';
        listen('keydown',e=>{
            if(!['ArrowLeft','ArrowRight'].includes(e.key))return;
            e.preventDefault();yaw+=e.key==='ArrowLeft'?-.15:.15;render();
        });
        listen('pointerdown',e=>{drag={id:e.pointerId,x:e.clientX,y:e.clientY,angle:yaw};});
        listen('pointermove',e=>{
            if(!drag||drag.id!==e.pointerId)return;
            const dx=e.clientX-drag.x;
            if(Math.abs(dx)<=Math.abs(e.clientY-drag.y))return;
            surface.setPointerCapture?.(e.pointerId);yaw=drag.angle+dx*.012;render();
        });
        listen('pointerup',()=>{drag=null;});
        listen('pointercancel',()=>{drag=null;});
        const resize=new ResizeObserver(()=>root.isConnected ? render() : api.dispose());
        resize.observe(surface);

        async function prepare(folder,extras,ticket) {
            const focus=ticket==null?origin:jobs.get(ticket)?.gps;
            if(!focus || !valid(ticket) || !extras?.terrain || !extras.buildings)return [];
            try{
                const modules=await localModules(folder);
                if(!valid(ticket)) return [];
                const hm=modules.terrain.decodeHeightmap(extras.terrain);
                const buildings=modules.buildings.decodeBuildingsDoc(extras.buildings);
                if(!hm || !buildings?.count || !within(hm.extent_m,1,60000))return [];
                const [x,,z]=localPoint(focus,[hm.lat,hm.lon,focus[2]]);
                if(Math.abs(x)>hm.extent_m/2||Math.abs(z)>hm.extent_m/2)return [];
                const full=modules.terrain.imageryPlan(hm.lat,hm.lon,hm.extent_m,{maxTiles:36});
                const nearSide=hm.extent_m*Math.max(2,Math.round((hm.size-1)/4))/(hm.size-1);
                const near=modules.terrain.imageryPlan(hm.lat,hm.lon,nearSide,{maxTiles:36});
                const tiles=[];
                const keys=new Set();
                for(let i=0;i<Math.max(full.tiles.length,near.tiles.length)&&tiles.length<36;i++){
                    for(const tile of [near.tiles[i],full.tiles[i]]){
                        if(!tile || tile[2]<0 || tile[2]>=2**tile[0] || keys.has(tile.join('/')) || tiles.length>=36)continue;
                        keys.add(tile.join('/'));
                        tiles.push(tile);
                    }
                }
                const imageryAttribution=extras.imagery_attribution || modules.terrain.IMAGERY_ATTRIBUTION;
                // A station DEM may have raster coverage for just part of its footprint.
                // Keep the scene usable when the cursor later reaches one of those tiles.
                const fromCache=ticket!=null;
                const sceneOrigin=fromCache?[hm.lat,hm.lon,focus[2]]:focus;
                const data={modules,extras,hm,tiles,buildingData:buildings,imageryAttribution,origin:sceneOrigin,fromCache};
                if(ticket==null)prepared=data;
                else jobs.get(ticket).prepared=data;
                return tiles.map(([z,x,y])=>[z,((x%2**z)+2**z)%2**z,y]);
            }catch{return [];}
        }

        async function paintGround(base,nativeImages,ticket) {
            const job=jobs.get(ticket), data=ticket==null?prepared:job?.prepared;
            if(!valid(ticket)||!data)return;
            const {extras,tiles}=data;
            const signal=job?.abort.signal ?? life.signal;
            const imagery=new Map();
            let view=null;
            try{
                if(typeof base==='string'){
                    const owner=new URL(base||'/',document.baseURI);
                    if(!['https:','http:'].includes(owner.protocol)||owner.username||owner.password||owner.search||owner.hash)return;
                    const provider=owner.href.replace(/\/$/,'')+'/tiles/{z}/{x}/{y}.jpg';
                    let retained=0;
                    for(let offset=0;offset<tiles.length;offset+=6){
                        const batch=tiles.slice(offset,offset+6);
                        // A native station cache is also scoped to its HTTP source and may
                        // already contain all of this batch from the app's tile proxy.
                        let cached=[];
                        if(!batch.every((_,i)=>nativeImages?.[offset+i])){
                            cached=await window.GS26?.cachedTileDataUrls?.(batch,provider)||[];
                        }
                        if(!valid(ticket))return;
                        batch.forEach((tile,i)=>{
                            const bytes=rasterBytes(nativeImages?.[offset+i])||rasterBytes(cached[i]);
                            if(bytes && retained+bytes.byteLength<=8*1024*1024){
                                retained+=bytes.byteLength;
                                imagery.set(tile.join('/'),bytes);
                            }
                        });
                    }
                }else{
                    // Ask for the nearest useful file images first, within the pane's budget.
                    let bytes=0;
                    for(const tile of tiles){
                        const key=tile.join('/');
                        const data=rasterBytes(extras.terrain_tiles?.[key]);
                        if(!data || bytes+data.byteLength>8*1024*1024)continue;
                        bytes+=data.byteLength;
                        imagery.set(key,data);
                    }
                }
                if(!imagery.size || !valid(ticket))return;
                view=await scenery(surface,data,imagery,rows,extent,signal);
                if(valid(ticket) && !view)view=await window.GS26RecordedRaster.create(surface,data,imagery,rows,extent,signal);
                if(!valid(ticket)||!view){view?.dispose();return;}
                ground?.dispose();
                ground=view;
                if(job){
                    groundArea=job.area;
                    groundZoom=Math.max(...tiles.map(([z])=>z));
                    job.installed=true;
                    if(!view.covers(rows[anchor].gps))anchor=job.marker;
                }
                if(credits){
                    showSources(credits.querySelector('[data-terrain-sources]'),view.attribution);
                    credits.hidden=!view.attribution;
                }
                render();
            }catch{view?.dispose();}
        }
        const api={generation:source.generation,prepare,paintGround,
            watchCache(centres,send,stop){
                coverage=centres;notify=send;endWatch=stop;
                chooseArea();render();
            },
            complete(ticket){
                if(ticket!=null){
                    const job=jobs.get(ticket);
                    if(ticket===epoch && job && groundArea!==job.area)failedAreas.add(job.area);
                    jobs.delete(ticket);
                    if(active())chooseArea();
                }else loading=false;
                render();
            },
            seek(value){t=value;chooseArea();render();},
            dispose(){
                life.abort();
                for(const job of jobs.values())job.abort.abort();
                jobs.clear();coverage=null;endWatch?.();
                resize.disconnect();ground?.dispose();wire.remove();
                if(root.r1Terrain===api)delete root.r1Terrain;
            }};
        root.r1Terrain=api;render();return api;
    }

    async function scenery(surface,prepared,imagery,rows,extent,signal){
        const {modules,extras}=prepared,{T,terrain,buildings,track}=modules;
        const origin=prepared.origin;
        const canvas=canvasFor(surface);
        canvas.style.visibility='hidden';
        let renderer,ground,layer,line,dot;
        function dispose(){
            ground?.dispose();layer?.dispose();
            for(const item of [line,dot]){
                item?.geometry.dispose();item?.material.dispose();
            }
            renderer?.dispose();renderer?.forceContextLoss?.();canvas.remove();
        }
        try{
            renderer=new T.WebGLRenderer({canvas,antialias:true,alpha:true,powerPreference:'low-power'});
            renderer.setPixelRatio(Math.min(devicePixelRatio||1,2));
            const scene=new T.Scene();
            scene.add(new T.HemisphereLight(0xffffff,0x858983,2.2));
            const sun=new T.DirectionalLight(0xffffff,1.35);
            sun.position.set(1,3,-1);scene.add(sun);
            ground=await terrain.loadTerrain(T,origin,{extent_m:prepared.hm.extent_m,maxTiles:36,
                maxTriangles:24000,maxTextureSize:1024,cacheVersion:'saved',signal,
                imageryAttribution:prepared.imageryAttribution,
                bundle:{heightmap:extras.terrain,nearHeightmap:extras.terrain_near,tiles:imagery,offline:true}});
            await ground.ready;
            const covers=gps=>{
                const [x,,z]=localPoint(gps,[prepared.hm.lat,prepared.hm.lon,gps[2]]);
                return Math.abs(x)<=prepared.hm.extent_m/2 && Math.abs(z)<=prepared.hm.extent_m/2 &&
                    ground.imagery.some(slot=>slot.attached && ground.hasImageryAt(slot.plan.z,gps[0],gps[1]));
            };
            const hasCoverage=prepared.fromCache?ground.imagery.some(slot=>slot.attached):covers(origin);
            if(signal.aborted||ground.source!=='dem'||!hasCoverage){dispose();return null;}
            scene.add(ground.group);
            layer=new buildings.BuildingsLayer(T,{enabled:true,lowPower:true});
            layer.setData(extras.buildings,(lat,lon)=>track.gpsToLocal([lat,lon,origin[2]],origin),ground.heightAt);
            layer.setImagery(ground.imagery);scene.add(layer.group);
            const target=new T.Vector3(0,ground.heightAt(0,0),0);
            const span=Math.max(140,Math.min(prepared.hm.extent_m*.55,extent*1.5));
            // The shared layer budgets one group per update. Build the bounded visible set
            // once here, then use the existing meshes for subsequent cursor changes.
            let remaining=true;
            for(let i=0;i<12 && remaining;i++)remaining=layer.update(target,span);
            if(!layer.stats.shown || !layer.stats.buildings){dispose();return null;}
            const vertices=[],ends=[],points=rows.map(r=>track.gpsToLocal(r.gps,origin));
            for(let i=0;i<points.length;i++){
                if(i&&!rows[i].start)vertices.push(...points[i-1],...points[i]);
                ends.push(vertices.length/3);
            }
            const ink=getComputedStyle(surface).getPropertyValue('--gs-accent').trim()||getComputedStyle(surface).color;
            const geometry=new T.BufferGeometry();
            geometry.setAttribute('position',new T.Float32BufferAttribute(vertices,3));
            line=new T.LineSegments(geometry,new T.LineBasicMaterial({color:ink,depthTest:false,depthWrite:false}));
            dot=new T.Mesh(new T.SphereGeometry(Math.max(1,span*.013),10,6),new T.MeshBasicMaterial({color:ink,depthTest:false,depthWrite:false}));
            line.renderOrder=1;dot.renderOrder=2;scene.add(line,dot);
            const camera=new T.OrthographicCamera(-span,span,span,-span,1,span*16+120000);
            let lastWidth=0,lastHeight=0;
            const attribution=[ground.attribution,layer.data?.attribution].filter(Boolean).join(' · ');
            return {dispose,attribution,kind:'webgl',canvas,covers,draw(index,marker,yaw,anchor){
                if(signal.aborted)return;
                const width=Math.max(1,surface.clientWidth),height=Math.max(1,surface.clientHeight),aspect=width/height;
                if(width!==lastWidth||height!==lastHeight){
                    renderer.setSize(width,height,false);lastWidth=width;lastHeight=height;
                    camera.left=-span*Math.max(aspect,1);camera.right=-camera.left;
                    camera.top=span/Math.min(aspect,1);camera.bottom=-camera.top;camera.updateProjectionMatrix();
                }
                target.set(...points[anchor]);
                camera.position.set(target.x+Math.sin(yaw)*span*3,target.y+span*2,target.z+Math.cos(yaw)*span*3);
                camera.lookAt(target);
                geometry.setDrawRange(0,ends[index]||0);
                dot.visible=marker>=0;if(dot.visible)dot.position.set(...points[marker]);
                renderer.render(scene,camera);canvas.style.visibility='visible';
            }};
        }catch{dispose();return null;}
    }

    window.GS26RecordedTerrain={mount};
})();
