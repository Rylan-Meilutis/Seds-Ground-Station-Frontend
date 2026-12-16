// Serializable in Playwright. Name diagnostics by their painted text; labels used
// solely for accessibility and inactive native proxy widgets do not paint glyphs.
export function paintedText(root, options = {}) {
    const failures = [], samples = [], controls = [], fragments = [];
    const targetSelector = 'a[href],[role=link],button,[role="button"],[role="combobox"],input:not([type=hidden]),textarea,select';
    const owners = targetSelector + ',label,legend,summary,[class*="badge"],[class*="chip"],[class*="pill"],[class*="card"]';
    const nodes = [root,...root.querySelectorAll('*')];
    const doc = root.ownerDocument, previous = doc.activeElement;
    const compact = text => text.trim().replace(/\s+/g,' ').slice(0,140);
    const clear = color => color === 'transparent' || /rgba\([^)]*,\s*0(?:\.0+)?\)/.test(color);
    const inBox = (a,b,x,y) => (x && (a.left<b.left-1 || a.right>b.right+1)) ||
        (y && (a.top<b.top-1 || a.bottom>b.bottom+1));
    const intersection = (a,b) => Math.min(Math.min(a.right,b.right)-Math.max(a.left,b.left),
                                          Math.min(a.bottom,b.bottom)-Math.max(a.top,b.top));
    const details = (el,reason,extra={}) => ({kind:el.localName,label:compact(el.innerText || el.getAttribute('aria-label') || el.name || ''),
        reason,...extra});
    const styles=new WeakMap(), visibility=new WeakMap(), boxes=new WeakMap();
    const style=el=>{
        if(!styles.has(el))styles.set(el,getComputedStyle(el));
        return styles.get(el);
    };
    function visible(el) {
        if(!visibility.has(el))visibility.set(el,isVisible(el));
        return visibility.get(el);
    }
    function isVisible(el) {
        if(!el || el.closest('[data-safety-control],[data-abort-progress],input[type=password],input[type=file]') || !el.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}) ||
            el.closest('svg,template,[hidden],[inert],option,script,style,noscript')) return false;
        for(let p=el;p;p=p.parentElement) {
            const s=style(p), narrow=p.offsetWidth<=2 && p.offsetHeight<=2;
            if((narrow && /hidden|clip/.test(s.overflow) && (s.position==='absolute' || s.position==='fixed')) ||
                /^inset\(50%/.test(s.clipPath) || /^rect\(0px,? 0px,? 0px,? 0px\)/.test(s.clip))return false;
            if(p.tagName==='DETAILS' && !p.open && el!==p && !p.querySelector(':scope > summary')?.contains(el))return false;
        }
        return true;
    }
    function clipBox(el) {
        if(!boxes.has(el)) {
            const r=el.getBoundingClientRect(), left=r.left+el.clientLeft,top=r.top+el.clientTop;
            boxes.set(el,{left,top,right:left+el.clientWidth,bottom:top+el.clientHeight});
        }
        return boxes.get(el);
    }
    // Range rectangles include the font's empty ascent/descent. A focus
    // outline can enter this leading without crossing a glyph. Split at
    // whitespace to exclude spaces, then align Chromium's actual glyph ink
    // with its font baseline for each laid-out word.
    const ctx=doc.createElement('canvas').getContext('2d');
    const inkCache=new Map();
    function inkRects(node,el) {
        const s=style(el), font=s.font || [s.fontStyle,s.fontWeight,s.fontSize,s.fontFamily].join(' ');
        const range=doc.createRange(), out=[];
        for(const token of node.nodeValue.matchAll(/\S+/gu)) {
            range.setStart(node,token.index);range.setEnd(node,token.index+token[0].length);
            let word=token[0];
            if(s.textTransform==='uppercase')word=word.toUpperCase();
            if(s.textTransform==='lowercase')word=word.toLowerCase();
            const key=[font,s.letterSpacing,s.direction,word].join('\u0001');
            if(!inkCache.has(key)) {
                ctx.font=font;ctx.letterSpacing=s.letterSpacing==='normal'?'0px':s.letterSpacing;
                ctx.textAlign='left';ctx.direction=s.direction;
                inkCache.set(key,ctx.measureText(word));
            }
            const m=inkCache.get(key), ranges=[...range.getClientRects()];
            for(const raw of ranges) {
                if(raw.width<=0 || raw.height<=0)continue;
                const fontHeight=m.fontBoundingBoxAscent+m.fontBoundingBoxDescent;
                const base=raw.top+(raw.height-fontHeight)/2+m.fontBoundingBoxAscent;
                const single=ranges.length===1 && Math.abs(raw.width-m.width)<2;
                out.push({left:single?raw.left-m.actualBoundingBoxLeft:raw.left,
                    right:single?raw.left+m.actualBoundingBoxRight:raw.right,
                    top:base-m.actualBoundingBoxAscent,bottom:base+m.actualBoundingBoxDescent});
            }
        }
        return out;
    }
    function paintedPart(node) {
        const el=node.parentElement, caption=compact(node.nodeValue);
        if(!caption || !visible(el) || el.closest('select,textarea') || clear(style(el).webkitTextFillColor || style(el).color))return;
        const owner=el.closest(owners);
        for(const r of inkRects(node,el)) {
            if(r.right-r.left<0.5 || r.bottom-r.top<0.5)continue;
            let paint={left:r.left,right:r.right,top:r.top,bottom:r.bottom};
            const scrolls=[];
            let canScrollX=false,canScrollY=false;
            for(let p=el;p;p=p.parentElement) {
                const s=style(p);
                if(s.display==='inline' || s.display==='contents')continue;
                const b=clipBox(p);
                const scrollX=['scroll','auto'].includes(s.overflowX) && p.scrollWidth>p.clientWidth;
                const scrollY=['scroll','auto'].includes(s.overflowY) && p.scrollHeight>p.clientHeight;
                if(scrollX || scrollY)scrolls.push({el:p,b,x:scrollX,y:scrollY});
                const x=!canScrollX && ['hidden','clip'].includes(s.overflowX);
                const y=!canScrollY && ['hidden','clip'].includes(s.overflowY);
                canScrollX ||= scrollX;canScrollY ||= scrollY;
                if((owner || options.requireText) && inBox(paint,b,x,y))
                    failures.push(details(owner || el,'painted caption clipped',{caption,by:p.className || p.localName}));
                if(x){paint.left=Math.max(paint.left,b.left);paint.right=Math.min(paint.right,b.right);}
                if(y){paint.top=Math.max(paint.top,b.top);paint.bottom=Math.min(paint.bottom,b.bottom);}
            }
            if(owner?.matches('button,[role="button"],[class*="pill"],[class*="badge"],[class*="chip"]') &&
                inBox(r,owner.getBoundingClientRect(),true,true))
                failures.push(details(owner,'caption outside its own control',{caption}));
            if(paint.right>paint.left && paint.bottom>paint.top)fragments.push({el,owner,caption,r:paint,scrolls});
        }
    }
    const walker=doc.createTreeWalker(root,NodeFilter.SHOW_TEXT);
    while(walker.nextNode())paintedPart(walker.currentNode);
    // Compare only actual glyph fragments of different text nodes. A label that
    // wraps a select is a legitimate neighbour even though their boxes nest.
    // Siblings in one scrollport keep their mutual distance when scrolled.
    // In separate scrollports only the actually exposed parts can overlap.
    function exposed(rect,scrolls,other) {
        const r={left:rect.left,right:rect.right,top:rect.top,bottom:rect.bottom};
        for(const {el,b,x,y} of scrolls) {
            if(el.contains(other))continue;
            if(x){r.left=Math.max(r.left,b.left);r.right=Math.min(r.right,b.right);}
            if(y){r.top=Math.max(r.top,b.top);r.bottom=Math.min(r.bottom,b.bottom);}
        }
        return r;
    }
    const sorted=[...fragments].sort((a,b)=>a.r.top-b.r.top);
    for(let i=0;i<sorted.length;i++) {
        const a=sorted[i];
        for(let j=i+1;j<sorted.length && sorted[j].r.top<a.r.bottom-1;j++) {
            const b=sorted[j];if(!a.owner && !b.owner || a.el===b.el && a.caption===b.caption)continue;
            if(intersection(exposed(a.r,a.scrolls,b.el),exposed(b.r,b.scrolls,a.el))>1)failures.push(details(a.owner || b.owner,'adjacent captions overlap',{caption:a.caption,adjacent:b.caption}));
        }
    }
    function proxyFace(el) {
        const parent=el.parentElement, known=parent?.querySelector(':scope > .gs26-readout-caption,:scope > .gs26-sim-caption');
        if(known || !el.matches('select'))return known;
        const chosen=compact(el.selectedOptions[0]?.label || ''), box=el.getBoundingClientRect();
        return [...(parent?.children || [])].find(n=>n!==el && chosen && visible(n) &&
            compact(n.innerText || '')===chosen && intersection(box,n.getBoundingClientRect())>1);
    }
    function inactiveProxy(el) {
        const s=getComputedStyle(el);
        return el.matches('select') && (parseFloat(s.opacity)===0 || clear(s.webkitTextFillColor || s.color)) &&
            (!proxyFace(el) || !visible(proxyFace(el))) && (el.tabIndex<0 || el.getAttribute('aria-hidden')==='true');
    }
    const clipChains=new WeakMap();
    function controlClips(el) {
        if(clipChains.has(el))return clipChains.get(el);
        const bounds=[];
        for(let p=el.parentElement;p;p=p.parentElement) {
            const s=style(p);
            if(s.display==='inline' || s.display==='contents')continue;
            const x=['auto','scroll','hidden','clip'].includes(s.overflowX);
            const y=['auto','scroll','hidden','clip'].includes(s.overflowY);
            if(x || y)bounds.push({el:p,b:clipBox(p),x,y});
        }
        clipChains.set(el,bounds);return bounds;
    }
    function checkNeighbour(el,rect,reason) {
        for(const f of fragments) {
            if(el.contains(f.el) || (el.matches('select') && proxyFace(el)?.contains(f.el))) continue;
            const overlap=intersection(exposed(rect,controlClips(el),f.el),exposed(f.r,f.scrolls,el));
            if(overlap>1)failures.push(details(el,reason,{caption:f.caption,overlapPx:+overlap.toFixed(2)}));
        }
    }
    try {
        for(const el of nodes) {
            if(!el.matches(targetSelector) || !visible(el) || inactiveProxy(el))continue;
            const box=el.getBoundingClientRect();
            if(!box.width || !box.height)continue;
            controls.push(el);
            checkNeighbour(el,box,'control overlaps adjacent text');
            if(el.matches(':disabled,[aria-disabled=true]') || el.tabIndex<0 || options.focus===false)continue;
            // Actual focus in the app is limited to presentation/navigation or
            // local form choices. Ordinary action buttons are geometry-only.
            if(!el.closest('[data-qa-geometry-example]') && !el.matches('select,input:not([type=file]):not([type=password]),textarea,a[data-desktop-page],a[data-desktop-settings],button[aria-pressed],button[aria-expanded],button[aria-haspopup=dialog]'))continue;
            el.focus({preventScroll:true,focusVisible:true});
            if(doc.activeElement!==el) {failures.push(details(el,'visible control did not receive focus'));continue;}
            const s=getComputedStyle(el), r=el.getBoundingClientRect();
            const w=s.outlineStyle==='none'?0:parseFloat(s.outlineWidth)||0;
            const edge=w+parseFloat(s.outlineOffset || '0');
            samples.push({kind:el.localName,caption:compact(el.innerText || el.getAttribute('aria-label') || ''),outline:w,keyboard:el.matches(':focus-visible')});
            if(!w)continue; // Custom focus indicators can use box shadows or ancestor styles.
            const outer={left:r.left-edge,right:r.right+edge,top:r.top-edge,bottom:r.bottom+edge};
            for(const strip of [{...outer,bottom:outer.top+w},{...outer,top:outer.bottom-w},
                {...outer,right:outer.left+w},{...outer,left:outer.right-w}])checkNeighbour(el,strip,'focus outline overlaps adjacent text');
        }
    } finally {
        if(previous instanceof HTMLElement && previous!==doc.body && previous.isConnected)previous.focus({preventScroll:true});
        else if(doc.activeElement instanceof HTMLElement)doc.activeElement.blur();
    }
    return {failures:[...new Map(failures.map(item=>[JSON.stringify(item),item])).values()],samples,
        paintedFragments:fragments.length,controls:controls.length};
}

// Chromium does not expose the native date/time segments as page text nodes.
// Measure a native input of the same type and value, locale, step, computed typography and
// box styling at intrinsic width, including the native calendar affordance.
export function nativeDateSize(input, keepReference = false) {
    if(!['datetime-local','date','time'].includes(input.type) || !input.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}))
        throw new Error('Expected a visible native date or time field');
    const clone=input.cloneNode(false), css=getComputedStyle(input);
    clone.removeAttribute('id');clone.removeAttribute('name');clone.removeAttribute('value');
    clone.value=input.value;
    clone.tabIndex=-1;clone.setAttribute('aria-hidden','true');
    for(const name of ['position','visibility','width','min-width','max-width','inline-size','min-inline-size','max-inline-size','flex']) {
        const value={position:'absolute',visibility:'hidden',width:'max-content','inline-size':'max-content','min-width':'0',
            'min-inline-size':'0','max-width':'none','max-inline-size':'none',flex:'none'}[name];
        clone.style.setProperty(name,value,'important');
    }
    for(const name of ['font-family','font-style','font-weight','font-size','font-stretch','letter-spacing','word-spacing','font-variant-numeric'])
        clone.style.setProperty(name,css.getPropertyValue(name),'important');
    if (keepReference) clone.dataset.nativeDateReference = '';
    input.after(clone);
    try {
        const required=clone.getBoundingClientRect().width, width=input.getBoundingClientRect().width;
        if(!required || !width)throw new Error('Missing native date/time box');
        const inputBox=input.getBoundingClientRect();
        let left=Math.max(0,inputBox.left),right=Math.min(input.ownerDocument.documentElement.clientWidth,inputBox.right);
        const clips=[];
        for(let el=input.parentElement;el;el=el.parentElement) {
            const s=getComputedStyle(el);
            if(s.display==='inline' || !['clip','hidden','auto','scroll'].includes(s.overflowX))continue;
            const box=el.getBoundingClientRect(),start=box.left+el.clientLeft,end=start+el.clientWidth;
            if(start>left+1 || end<right-1)clips.push(el.className || el.localName);
            left=Math.max(left,start);right=Math.min(right,end);
        }
        const available=Math.max(0,right-left);
        return {label:input.labels?.[0]?.innerText?.trim(),width,required,available,visibleBounds:{left,right},clips,
            inputClipped:required>width+1,viewportClipped:width>available+1,clipped:required>available+1};
    } finally {if (!keepReference) clone.remove();}
}

export {nativeDateSize as emptyDatetime};

export async function dateSegments(session,selector,type='datetime-local') {
    const {root}=await session.send('DOM.getDocument');
    const {nodeId}=await session.send('DOM.querySelector',{nodeId:root.nodeId,selector});
    if(!nodeId)throw new Error('Missing native input '+selector);
    const {node}=await session.send('DOM.describeNode',{nodeId,depth:-1,pierce:true});
    const descendants=[];
    function visit(n) {
        const attr=Object.fromEntries(Array.from({length:(n.attributes||[]).length/2},(_,i)=>n.attributes.slice(2*i,2*i+2)));
        if(attr.pseudo || n.pseudoIdentifier)descendants.push({id:n.backendNodeId,pseudo:attr.pseudo || n.pseudoIdentifier,
            text:(n.children || []).filter(child=>child.nodeType===3).map(child=>child.nodeValue).join('')});
        for(const child of [...(n.children||[]),...(n.shadowRoots||[]),...(n.pseudoElements||[])])visit(child);
    }
    visit(node);
    async function bounds(id) {
        const {model}=await session.send('DOM.getBoxModel',{backendNodeId:id});
        const p=model.content;
        return {left:Math.min(p[0],p[2],p[4],p[6]),right:Math.max(p[0],p[2],p[4],p[6]),
            top:Math.min(p[1],p[3],p[5],p[7]),bottom:Math.max(p[1],p[3],p[5],p[7])};
    }
    const host=await bounds(node.backendNodeId);
    const editor=descendants.find(n=>n.pseudo==='-webkit-datetime-edit');
    const indicator=descendants.find(n=>n.pseudo.includes('calendar-picker-indicator'));
    const box=editor?await bounds(editor.id):host;
    const limit={left:Math.max(box.left,host.left),right:Math.min(box.right,host.right)};
    const arrow=indicator?await bounds(indicator.id):null;
    if(arrow && arrow.right>arrow.left) {
        if(arrow.left>=host.left+(host.right-host.left)/2)limit.right=Math.min(limit.right,arrow.left);
        else limit.left=Math.max(limit.left,arrow.right);
    }
    const fields=[];
    for(const n of descendants.filter(n=>/datetime-edit-(?:year|month|day|hour|minute|second|ampm)-field$/.test(n.pseudo))) {
        const r=await bounds(n.id).catch(()=>null);
        if(!r || r.right<=r.left)continue;
        fields.push({field:n.pseudo,text:n.text,...r,clipped:r.right>limit.right+1 || r.left<limit.left-1});
    }
    const expected={date:['year','month','day'],time:['hour','minute'],
        'datetime-local':['year','month','day','hour','minute']}[type];
    if(expected.some(name=>!fields.some(f=>f.field.endsWith('-'+name+'-field'))))
        throw new Error('Native placeholder fields unavailable for '+selector+': '+fields.map(f=>f.field).join(', '));
    return {host,limit,fields,indicator:arrow && arrow.right>arrow.left?arrow:null};
}
