// One controller per mounted chart. Data stays in the existing SVG or canvas renderer.
// The zoomed part of the window belongs to the graph's zoom (graph_zoom.js, shared by every
// graph and linked across charts): this axis forwards its gestures there and draws the view it
// is given, in network time when the chart says where its window ends (--gs26-time-end in its style).
(() => {
    if (window.gs26MountTimeAxis) return;
    const {ticks, zoom, selection, visibleEvents, label, units, clamp} = window.gs26TimeAxis;
    const mounts = new Map();
    window.gs26DisposeTimeAxis = id => { mounts.get(id)?.(); mounts.delete(id); };
    window.gs26MountTimeAxis = function (id) {
        const root = document.getElementById(id);
        if (!root || mounts.has(id)) return;
        const chart = root.closest('[data-time-plot]');
        const track = root.querySelector('[role=slider]');
        const labels = root.querySelector('[data-time-ticks]');
        const cursor = chart.querySelector('[data-time-cursor]');
        const output = root.querySelector('output');
        const full = root.querySelector('[data-time-fullscreen]');
        const eventList = root.querySelector('[data-time-events]');
        const eventSummary = root.querySelector('[data-time-event-count]');
        const eventDetails = root.querySelector('[data-time-event-group]');
        let windowRange = [0, 1], cursorAt = null, duration = 0, points = [], eventKey = '', zoomView = null;
        let tickKey = '', rangeKey = '', dragOrigin = null, pinch = null, dragged = false;
        // Track width and label font, measured when they change (ResizeObserver), never per frame.
        let width = 0, font = 14, ariaTimer = 0;
        const pointers = new Map();
        const listeners = new AbortController();
        const on = (target, type, fn, opts = {}) => target.addEventListener(type, fn, {...opts, signal:listeners.signal});
        const fraction = x => clamp((x-track.getBoundingClientRect().left)/Math.max(1,track.getBoundingClientRect().width),0,1);
        const position = f => windowRange[0] + f * (windowRange[1] - windowRange[0]);
        const stamp = f => Math.round((f-1) * duration);
        // The graph's zoom controls, once its zoom layer is mounted (graph_zoom.js).
        const zoomer = () => chart.gs26Zoom;
        const windowEnd = () => {const raw = root.style.getPropertyValue('--gs26-time-end').trim(), end = Number(raw); return raw && Number.isFinite(end) ? end : 0;};
        root.gs26TimeDomain = () => duration > 0 ? [windowEnd()-duration, windowEnd()] : null;
        function syncWindow() {
            const math = window.gs26GraphZoomMath;
            const next = zoomView && math ? math.fractions(zoomView, root.gs26TimeDomain()) : [0, 1];
            if (next[0]!==windowRange[0] || next[1]!==windowRange[1]) {
                windowRange = next;
                if (cursorAt!==null) cursorAt = clamp(cursorAt, ...next);
            }
        }
        root.gs26SetZoom = view => {zoomView = view; syncWindow(); redraw();};
        // A live chart changes its window length with every sample. Each write below happens only
        // when its value changed, so a frame where nothing visible moved writes no DOM.
        const put = (el, name, value) => {if (el.getAttribute(name) !== value) el.setAttribute(name, value);};
        function writeAria() {
            clearTimeout(ariaTimer); ariaTimer = 0;
            const [low, high] = windowRange;
            const end = stamp(high), displayAt = cursorAt===null ? null : stamp(cursorAt);
            const unit = units(duration);
            put(track,'aria-valuemin',String(stamp(low))); put(track,'aria-valuemax',String(end));
            put(track,'aria-valuenow',String(displayAt??end));
            put(track,'aria-valuetext',displayAt===null ? label(end,unit,3) : label(displayAt,unit,unit[0]===1 ? 0 : 3));
        }
        // fromData: only the window length changed. The slider values then follow within a second
        // (at once while the slider has focus), not on every chart frame.
        function redraw(fromData = false) {
            const [low, high] = windowRange;
            const start = stamp(low), end = stamp(high);
            const model = ticks(start, end, width, font);
            const nextTicks = JSON.stringify(model.map(tick => [tick.ms, tick.label]));
            if (nextTicks !== tickKey) {
                tickKey = nextTicks;
                // Each label holds its time; CSS places it from the window (--gs26-time-duration
                // on the axis, --gs26-time-low/high below), so a longer window moves no label here.
                labels.replaceChildren(...model.map(tick => {
                    const el = document.createElement('span');
                    el.textContent = tick.label;
                    el.style.setProperty('--gs26-time-ms', String(tick.ms));
                    return el;
                }));
            }
            const nextRange = low+' '+high;
            if (nextRange !== rangeKey) {
                rangeKey = nextRange;
                labels.style.setProperty('--gs26-time-low', String(low));
                labels.style.setProperty('--gs26-time-high', String(high));
                const trace = chart.querySelector('[data-time-trace]');
                const left = Number(root.dataset.plotLeft), right = Number(root.dataset.plotRight);
                const scale = 1/(high-low), shift = left-scale*(left+low*(right-left));
                if (trace) put(trace,'transform','matrix('+scale+' 0 0 1 '+shift+' 0)');
                const canvas = chart.querySelector('canvas');
                if (canvas && (canvas.gsTimeLow!==low || canvas.gsTimeHigh!==high)) {
                    canvas.gsTimeLow=low; canvas.gsTimeHigh=high;
                    const payload = window.__gs26ChartCanvasCache?.get(canvas.id)?.latestData;
                    if (payload) window.__gs26DrawChartCanvas(canvas.id,payload);
                }
            }
            const displayAt = cursorAt===null ? null : stamp(cursorAt);
            const unit = units(duration);
            const clock = displayAt===null ? '' : label(displayAt,unit,unit[0]===1 ? 0 : 3);
            if (!fromData || document.activeElement===track) writeAria();
            else if (!ariaTimer) ariaTimer = setTimeout(writeAria, 1000);
            const text = clock ? 'Cursor '+clock : 'Time from window end';
            if (output.textContent!==text) output.textContent=text;
            if (cursor) {
                if (cursor.hidden!==(cursorAt===null)) cursor.hidden=cursorAt===null;
                const left = cursorAt===null ? '' : 100*(cursorAt-low)/(high-low)+'%';
                if (cursorAt!==null && cursor.style.left!==left) cursor.style.left=left;
            }
            const shown = visibleEvents(points,start,end);
            const key=JSON.stringify(shown);
            if (key!==eventKey) {
                eventKey=key;
                if (eventDetails.hidden!==(shown.length===0)) eventDetails.hidden=shown.length===0;
                eventSummary.textContent='Events ('+shown.length+')';
                eventList.replaceChildren(...shown.map(event=>{
                    const li=document.createElement('li'), btn=document.createElement('button');
                    btn.type='button'; btn.className='gs-btn gs-btn--ghost';
                    btn.textContent=label(event.ms,unit,3)+' · '+event.label;
                    btn.dataset.offsetMs=String(event.ms);
                    li.append(btn); return li;
                }));
            }
        }
        // A chart without a zoom layer keeps its own window.
        function range(next) {
            windowRange=next;
            if(cursorAt!==null) cursorAt=clamp(cursorAt,...next);
            redraw();
        }
        function zoomAround(anchor, factor) {
            const z=zoomer(); if(z) z.zoomAt(anchor,factor); else range(zoom(windowRange,anchor,factor,duration));
        }
        function zoomTo(from, to) {
            const z=zoomer(); if(z) z.select(from,to); else range(selection(windowRange,from,to));
        }
        let eventsText = null;
        function update(fromData = false) {
            duration=Number(root.style.getPropertyValue('--gs26-time-duration')) || 0;
            const text = root.dataset.events || '[]';
            if (text !== eventsText) {
                eventsText = text;
                try {points=JSON.parse(text);} catch {points=[];}
            }
            syncWindow();
            redraw(fromData);
        }
        function resetView() {cursorAt=null; const z=zoomer(); if(z) {z.reset(); redraw();} else range([0,1]);}
        on(eventList,'click',e=>{
            const button=e.target.closest('button[data-offset-ms]');
            if(button && duration>0) {cursorAt=clamp(1+Number(button.dataset.offsetMs)/duration,...windowRange);redraw();}
        });
        on(track,'focus',()=>writeAria());
        on(track,'keydown',e=>{
            const steps=ticks(stamp(windowRange[0]),stamp(windowRange[1]),track.clientWidth,parseFloat(getComputedStyle(labels).fontSize));
            const increment=steps.length>=2 ? (steps[1].ms-steps[0].ms)/duration : (windowRange[1]-windowRange[0])/10;
            const f=cursorAt===null ? .5 : (cursorAt-windowRange[0])/(windowRange[1]-windowRange[0]);
            if(e.shiftKey && (e.key==='ArrowLeft'||e.key==='ArrowRight')) {
                // Shift and an arrow pans a zoomed chart; the arrows alone move the cursor.
                const z=zoomer(); if(!z||!z.zoomed()) return;
                z.panBy(e.key==='ArrowLeft'?-.1:.1); e.preventDefault(); return;
            }
            switch(e.key) {
                case '+': case '=': zoomAround(f,.5);break;
                case '-': zoomAround(f,2);break;
                case '0': resetView();break;
                case 'Home': cursorAt=windowRange[0];redraw();break;
                case 'End': cursorAt=windowRange[1];redraw();break;
                case 'ArrowLeft': case 'ArrowRight':
                    cursorAt=clamp((cursorAt??windowRange[1])+(e.key==='ArrowLeft'?-increment:increment),...windowRange);
                    redraw();break;
                default:return;
            }
            e.preventDefault();
        });
        // Ctrl or cmd and the wheel (a trackpad pinch) zooms, as over the graph; a plain wheel
        // scrolls the page.
        on(track,'wheel',e=>{
            if(!(e.ctrlKey||e.metaKey)||!e.deltaY)return;
            e.preventDefault();
            const math=window.gs26GraphZoomMath;
            const factor=math?math.wheelFactor(e.deltaY,e.deltaMode,track.clientWidth):Math.exp(clamp(e.deltaY,-500,500)*.003);
            zoomAround(fraction(e.clientX),factor);
        },{passive:false});
        on(track,'pointerdown',e=>{
            if(e.button!==0)return;
            track.focus({preventScroll:true}); track.setPointerCapture(e.pointerId);
            pointers.set(e.pointerId,e.clientX);
            if(pointers.size===1) {dragOrigin=fraction(e.clientX);dragged=false;}
            if(pointers.size===2) {
                const [a,b]=pointers.values();
                pinch={anchor:fraction((a+b)/2),distance:Math.max(1,Math.abs(a-b))};dragged=true;
            }
        });
        on(track,'pointermove',e=>{
            if(!pointers.has(e.pointerId))return;
            pointers.set(e.pointerId,e.clientX);
            if(pinch && pointers.size===2) {
                const [a,b]=pointers.values();
                const distance=Math.max(1,Math.abs(a-b));
                zoomAround(pinch.anchor,pinch.distance/distance);pinch.distance=distance;
            }else if(!dragged && dragOrigin!==null) {cursorAt=position(fraction(e.clientX));redraw();}
        });
        on(track,'pointerup',e=>{
            if(!pointers.has(e.pointerId))return;
            if(!dragged && dragOrigin!==null){
                const f=fraction(e.clientX);
                if(Math.abs(f-dragOrigin)*track.clientWidth>=8 && Math.abs(f-dragOrigin)*(windowRange[1]-windowRange[0])*duration>=1)
                    zoomTo(dragOrigin,f);
                else {cursorAt=position(f);redraw();}
            }
            pointers.delete(e.pointerId);dragOrigin=null;pinch=null;
        });
        on(track,'lostpointercapture',e=>{pointers.delete(e.pointerId);dragOrigin=null;pinch=null;});
        on(full,'click',async()=>{
            try {
                if(document.fullscreenElement===chart) await document.exitFullscreen();
                else if(document.fullscreenEnabled && chart.requestFullscreen) await chart.requestFullscreen();
                else chart.classList.toggle('gs26-time-expanded');
            } catch {chart.classList.toggle('gs26-time-expanded');}
            full.textContent=document.fullscreenElement===chart||chart.classList.contains('gs26-time-expanded')?'Exit full screen':'Full screen';
        });
        on(document,'fullscreenchange',()=>{full.textContent=document.fullscreenElement===chart?'Exit full screen':'Full screen';});
        on(chart,'keydown',e=>{
            if(e.key==='Escape'&&chart.classList.contains('gs26-time-expanded')){
                chart.classList.remove('gs26-time-expanded');full.textContent='Full screen';full.focus();
            }
        });
        const measure=()=>{width=track.clientWidth; font=parseFloat(getComputedStyle(labels).fontSize) || 14;};
        // The label row is 1.6em tall, so a text size change resizes it even when the track keeps its width.
        const sizes=new ResizeObserver(()=>{measure();redraw();}); sizes.observe(track); sizes.observe(labels);
        const attrs=new MutationObserver(()=>{
            const plot=root.dataset.plotLeft+' '+root.dataset.plotRight;
            // A live window moves with every sample: a zoomed view keeps its network times.
            if(plot!==plotKey){plotKey=plot;rangeKey='';}
            update(true);
        });
        let plotKey=root.dataset.plotLeft+' '+root.dataset.plotRight;
        attrs.observe(root,{attributes:true,attributeFilter:['style','data-events','data-plot-left','data-plot-right']});
        mounts.set(id,()=>{listeners.abort();sizes.disconnect();attrs.disconnect();clearTimeout(ariaTimer);});
        measure();
        zoomView = zoomer()?.view?.() ?? null;
        update();
    };
})();
