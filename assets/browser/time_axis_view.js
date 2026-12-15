// One controller per mounted chart. Data stays in the existing SVG or canvas renderer.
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
        const reset = root.querySelector('[data-time-reset]');
        const full = root.querySelector('[data-time-fullscreen]');
        const eventList = root.querySelector('[data-time-events]');
        const eventSummary = root.querySelector('[data-time-event-count]');
        const eventDetails = root.querySelector('[data-time-event-group]');
        let windowRange = [0, 1], cursorAt = null, duration = 0, points = [], eventKey = '';
        let previousGeometry = '', dragOrigin = null, pinch = null, dragged = false;
        const pointers = new Map();
        const listeners = new AbortController();
        const on = (target, type, fn, opts = {}) => target.addEventListener(type, fn, {...opts, signal:listeners.signal});
        const fraction = x => clamp((x-track.getBoundingClientRect().left)/Math.max(1,track.getBoundingClientRect().width),0,1);
        const position = f => windowRange[0] + f * (windowRange[1] - windowRange[0]);
        const stamp = f => Math.round((f-1) * duration);
        function redraw() {
            const width = track.clientWidth;
            const [low, high] = windowRange;
            const start = stamp(low), end = stamp(high);
            const font = parseFloat(getComputedStyle(labels).fontSize) || 14;
            const model = ticks(start, end, width, font);
            const geometry = JSON.stringify([start,end,width,font]);
            if (geometry !== previousGeometry) {
                previousGeometry = geometry;
                labels.replaceChildren(...model.map(tick => {
                    const el = document.createElement('span');
                    el.textContent = tick.label;
                    el.style.left = 100*tick.fraction+'%';
                    // End labels stay inside the plot on narrow screens.
                    el.style.setProperty('--gs26-time-anchor',100*tick.fraction+'%');
                    return el;
                }));
            }
            const trace = chart.querySelector('[data-time-trace]');
            const left = Number(root.dataset.plotLeft), right = Number(root.dataset.plotRight);
            const scale = 1/(high-low), shift = left-scale*(left+low*(right-left));
            if (trace) trace.setAttribute('transform','matrix('+scale+' 0 0 1 '+shift+' 0)');
            const canvas = chart.querySelector('canvas');
            if (canvas && (canvas.gsTimeLow!==low || canvas.gsTimeHigh!==high)) {
                canvas.gsTimeLow=low; canvas.gsTimeHigh=high;
                const payload = window.__gs26ChartCanvasCache?.get(canvas.id)?.latestData;
                if (payload) window.__gs26DrawChartCanvas(canvas.id,payload);
            }
            const displayAt = cursorAt===null ? null : stamp(cursorAt);
            const unit = units(duration);
            const clock = displayAt===null ? '' : label(displayAt,unit,unit[0]===1 ? 0 : 3);
            track.setAttribute('aria-valuemin',String(start)); track.setAttribute('aria-valuemax',String(end));
            track.setAttribute('aria-valuenow',String(displayAt??end));
            track.setAttribute('aria-valuetext',clock || label(end,unit,3));
            const text = clock ? 'Cursor '+clock : 'Time from window end';
            if (output.textContent!==text) output.textContent=text;
            if (cursor) {
                cursor.hidden=cursorAt===null;
                if (cursorAt!==null) cursor.style.left=100*(cursorAt-low)/(high-low)+'%';
            }
            reset.disabled=low===0 && high===1 && cursorAt===null;
            const shown = visibleEvents(points,start,end);
            const key=JSON.stringify(shown);
            if (key!==eventKey) {
                eventKey=key; eventDetails.hidden=shown.length===0;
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
        function range(next) {
            windowRange=next;
            if(cursorAt!==null) cursorAt=clamp(cursorAt,...next);
            redraw();
        }
        function update() {
            duration=Number(root.dataset.durationMs);
            try {points=JSON.parse(root.dataset.events || '[]');} catch {points=[];}
            redraw();
        }
        function resetView() {cursorAt=null; range([0,1]);}
        on(reset,'click',resetView);
        on(eventList,'click',e=>{
            const button=e.target.closest('button[data-offset-ms]');
            if(button && duration>0) {cursorAt=clamp(1+Number(button.dataset.offsetMs)/duration,...windowRange);redraw();}
        });
        on(track,'keydown',e=>{
            const steps=ticks(stamp(windowRange[0]),stamp(windowRange[1]),track.clientWidth,parseFloat(getComputedStyle(labels).fontSize));
            const increment=steps.length>=2 ? (steps[1].ms-steps[0].ms)/duration : (windowRange[1]-windowRange[0])/10;
            const f=cursorAt===null ? .5 : (cursorAt-windowRange[0])/(windowRange[1]-windowRange[0]);
            switch(e.key) {
                case '+': case '=': range(zoom(windowRange,f,.5,duration));break;
                case '-': range(zoom(windowRange,f,2,duration));break;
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
        on(track,'wheel',e=>{
            if(!e.deltaY)return;
            e.preventDefault();
            const delta=e.deltaY*(e.deltaMode===1?16:e.deltaMode===2?track.clientWidth:1);
            range(zoom(windowRange,fraction(e.clientX),Math.exp(clamp(delta,-500,500)*.003),duration));
        },{passive:false});
        on(track,'pointerdown',e=>{
            if(e.button!==0)return;
            track.focus({preventScroll:true}); track.setPointerCapture(e.pointerId);
            pointers.set(e.pointerId,e.clientX);
            if(pointers.size===1) {dragOrigin=fraction(e.clientX);dragged=false;}
            if(pointers.size===2) {
                const [a,b]=pointers.values();
                pinch={start:windowRange.slice(),anchor:fraction((a+b)/2),distance:Math.max(1,Math.abs(a-b))};dragged=true;
            }
        });
        on(track,'pointermove',e=>{
            if(!pointers.has(e.pointerId))return;
            pointers.set(e.pointerId,e.clientX);
            if(pinch && pointers.size===2) {
                const [a,b]=pointers.values();
                range(zoom(pinch.start,pinch.anchor,pinch.distance/Math.max(1,Math.abs(a-b)),duration));
            }else if(!dragged && dragOrigin!==null) {cursorAt=position(fraction(e.clientX));redraw();}
        });
        on(track,'pointerup',e=>{
            if(!pointers.has(e.pointerId))return;
            if(!dragged && dragOrigin!==null){
                const f=fraction(e.clientX);
                if(Math.abs(f-dragOrigin)*track.clientWidth>=8 && Math.abs(f-dragOrigin)*(windowRange[1]-windowRange[0])*duration>=1)
                    range(selection(windowRange,dragOrigin,f));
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
        const sizes=new ResizeObserver(redraw); sizes.observe(track);
        const attrs=new MutationObserver(update);
        attrs.observe(root,{attributes:true,attributeFilter:['data-duration-ms','data-events','data-plot-left','data-plot-right']});
        mounts.set(id,()=>{listeners.abort();sizes.disconnect();attrs.disconnect();});
        update();
    };
})();
