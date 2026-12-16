// Pass this function to locator.evaluate(). It reads geometry of the rendered controls in that region.
export function controlOverflow(root) {
    const selector = 'select,button,[role="button"],[class*="pill"],[class*="badge"],[class*="chip"],[class*="card"]';
    const controls = [], failures = [];
    const probe = document.createElement('span');
    probe.style.cssText = 'all:initial;position:fixed;visibility:hidden;pointer-events:none;white-space:pre;width:max-content';
    document.body.append(probe);
    const native = document.createElement('select');
    native.add(new Option('Example text'));
    native.style.cssText = 'all:revert;position:fixed;visibility:hidden;pointer-events:none;width:max-content;min-width:0;padding:0;border:0';
    document.body.append(native);
    const arrows = new Map();
    const text = value => (value || '').replace(/\s+/g,' ').trim();
    const visible = el => el.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}) && el.getClientRects().length &&
        !el.closest('template,[hidden],[inert]') && !el.closest('svg');
    const namedClass = (el, word) => [...el.classList].some(c =>
        c.split(/[-_]+/).at(-1) === word || c.split('--')[0].split(/[-_]+/).at(-1) === word);
    function kind(el) {
        if(el.matches('select')) return 'select';
        if(el.matches('button,[role="button"]')) return 'button';
        return ['pill','badge','chip','card'].find(word => namedClass(el,word));
    }
    function controlName(el) {
        if(el.getAttribute('aria-label')) return el.getAttribute('aria-label');
        const labelled = (el.getAttribute('aria-labelledby') || '').split(/\s+/).map(id => document.getElementById(id)?.textContent).filter(Boolean);
        if(labelled.length) return text(labelled.join(' '));
        if(el.labels?.length) {
            const label = el.labels[0].cloneNode(true);
            label.querySelectorAll('select,input,button,textarea,[aria-hidden=true]').forEach(child => child.remove());
            return text(label.textContent);
        }
        return text(el.querySelector('h1,h2,h3,h4,legend')?.textContent || el.getAttribute('title') || el.innerText || el.textContent).slice(0,120);
    }
    function pathFor(el) {
        const path=[];
        for(let n=el; n?.nodeType===1 && n!==root; n=n.parentElement) {
            if(n.id) { path.unshift('#'+CSS.escape(n.id)); break; }
            let part=n.localName;
            const data=[...n.attributes].find(a=>a.name.startsWith('data-') && !a.name.startsWith('data-dioxus') && a.value && a.value.length<50);
            if(data) part+='['+CSS.escape(data.name)+'='+CSS.escape(data.value)+']';
            else if(n.parentElement) part+=':nth-child('+([...n.parentElement.children].indexOf(n)+1)+')';
            path.unshift(part);
        }
        return path.join(' > ');
    }
    function arrowSize(style) {
        if(style.appearance==='none') return 0;
        if(!arrows.has(style.font)) {
            native.style.font = style.font;
            native.style.appearance='auto';
            const withArrow=native.getBoundingClientRect().width;
            native.style.appearance='none';
            arrows.set(style.font,Math.max(0,withArrow-native.getBoundingClientRect().width));
        }
        return arrows.get(style.font);
    }
    function selectFace(el) {
        const parent=el.parentElement;
        if(parent?.matches('.gs26-readout-field'))return parent.querySelector(':scope > .gs26-readout-caption');
        if(parent?.matches('.gs26-sim-select'))return parent.querySelector(':scope > .gs26-sim-caption');
        // A custom select may name its face differently. Accept a sibling only
        // when it really paints the selected text over the native hit area.
        const chosen=text(el.selectedOptions[0]?.label || '');
        const r=el.getBoundingClientRect();
        return [...(parent?.children || [])].find(n=>{
            if(n===el || !chosen || !visible(n) || text(n.innerText)!==chosen)return false;
            const b=n.getBoundingClientRect();
            return b.left<r.right && b.right>r.left && b.top<r.bottom && b.bottom>r.top;
        }) || null;
    }
    function transparent(color) { return color==='transparent' || /rgba\([^)]*,\s*0(?:\.0+)?\s*\)$/.test(color); }
    function usesFace(el, face, selected, control) {
        if(!face)return false;
        const s=getComputedStyle(el),r=el.getBoundingClientRect();
        const nativeTextHidden=parseFloat(s.opacity)===0 || transparent(s.webkitTextFillColor||s.color) ||
            parseFloat(s.textIndent)<-r.width;
        if(!nativeTextHidden)return false;
        const caption=text(face.innerText);
        if(!visible(face) || !face.getBoundingClientRect().width || transparent(getComputedStyle(face).color)) {
            failures.push({...control,reason:'selected caption hidden',selected});return true;
        }
        if(caption!==text(selected)) {
            failures.push({...control,reason:'selected caption mismatch',selected,caption});return true;
        }
        // A sibling below the control, a scrollable caption, or a clipped text
        // fragment cannot serve as the face of the native select.
        const f=face.getBoundingClientRect();
        if(!el.disabled && getComputedStyle(face).pointerEvents!=='none')
            failures.push({...control,reason:'selected caption covers the native hit area',selected});
        if(face.scrollWidth>face.clientWidth || face.scrollHeight>face.clientHeight)
            failures.push({...control,reason:'selected caption scrolls past its box',selected});
        const arrow=arrowSize(s);
        const right=Math.min(f.right,r.right-(s.direction==='rtl'?0:arrow));
        const left=Math.max(f.left,r.left+(s.direction==='rtl'?arrow:0));
        const top=Math.max(f.top,r.top),bottom=Math.min(f.bottom,r.bottom);
        const walker=document.createTreeWalker(face,NodeFilter.SHOW_TEXT);
        while(walker.nextNode()) {
            if(!text(walker.currentNode.textContent))continue;
            const range=document.createRange();range.selectNodeContents(walker.currentNode);
            for(const part of range.getClientRects()) {
                if(!part.width || !part.height)continue;
                if(part.left<left-1 || part.right>right+1 || part.top<top-1 || part.bottom>bottom+1) {
                    failures.push({...control,reason:'selected caption outside its face or native hit area',selected});return true;
                }
            }
        }
        return true;
    }
    function add(control, reason, needed, available, detail={}) {
        failures.push({index:control.index,kind:control.kind,label:control.label,path:control.path,reason,
            neededPx:+needed.toFixed(2),availablePx:+available.toFixed(2),...detail});
    }
    try {
        const nodes=[...(root.matches(selector)?[root]:[]),...root.querySelectorAll(selector)];
        for(const el of nodes) {
            const type=kind(el);
            if(!type || el===native || !el.getClientRects().length)continue;
            const style=getComputedStyle(el);
            if(el.closest('[inert],[hidden],details:not([open]) > :not(summary)') ||
                (el.offsetWidth<=2 && el.offsetHeight<=2 && /hidden|clip/.test(style.overflow)) ||
                /^inset\(50%/.test(style.clipPath))continue;
            const face=type==='select'?selectFace(el):null;
            const hiddenInk=transparent(style.webkitTextFillColor || style.color) || parseFloat(style.opacity)===0 ||
                parseFloat(style.textIndent)<-el.getBoundingClientRect().width;
            if(type==='select' && hiddenInk && !face &&
                (el.tabIndex<0 || el.getAttribute('aria-hidden')==='true'))continue;
            if(!visible(el) && !(face && visible(face) && el.checkVisibility({checkVisibilityCSS:true})))continue;
            const s=getComputedStyle(el), r=el.getBoundingClientRect();
            if(!r.width || !r.height) continue;
            const c={index:controls.length,kind:type,label:type==='button'?text(el.innerText):controlName(el),path:pathFor(el)};
            if(type==='button' && !c.label)c.accessibleName=controlName(el);
            controls.push(c);
            // Both DOM metrics are integers. Even one extra CSS pixel is a failure.
            if(!(type==='select' && hiddenInk) && el.scrollWidth>el.clientWidth) add(c,'horizontal overflow',el.scrollWidth,el.clientWidth);
            if(el.scrollHeight>el.clientHeight && (['button','pill','chip','badge'].includes(type) ||
                (type==='card' && ['hidden','clip'].includes(s.overflowY))))
                add(c,type==='button'?'caption taller than button':'caption taller than '+type,el.scrollHeight,el.clientHeight);
            if(type==='select' && !el.multiple && el.size<=1 && el.selectedOptions.length) {
                const option=el.selectedOptions[0];
                for(const property of ['font-family','font-style','font-weight','font-stretch','font-variant','font-size','letter-spacing','word-spacing','text-transform','direction']) {
                    probe.style.setProperty(property,s.getPropertyValue(property));
                }
                probe.textContent=option.label;
                const needed=probe.getBoundingClientRect().width, indicator=arrowSize(s);
                const available=el.clientWidth-parseFloat(s.paddingLeft)-parseFloat(s.paddingRight)-indicator;
                if(hiddenInk && !face)failures.push({...c,reason:'no painted selected caption',selected:option.label});
                else if(!usesFace(el,face,option.label,c) && !hiddenInk && needed>available+0.5) add(c,'selected label clipped',needed,available,{selected:option.label,indicatorPx:indicator});
            }
            // A clipped descendant can hide text without increasing its card's scrollWidth.
            const children=[el,...el.querySelectorAll('*')].filter(n=>!n.matches('option,select,svg,svg *') && visible(n));
            for(const n of children) {
                // Report nested controls against their own labels.
                if(n!==el && n.closest(selector)!==el && kind(n.closest(selector))) continue;
                const css=getComputedStyle(n);
                if(!n.clientWidth || !['clip','hidden'].includes(css.overflowX) || !text(n.textContent)) continue;
                if(n.scrollWidth>n.clientWidth && n!==el)
                    add(c,'clipped child text',n.scrollWidth,n.clientWidth,{child:pathFor(n),caption:text(n.innerText).slice(0,100)});
            }
        }
        return {controls,failures};
    } finally { probe.remove();native.remove(); }
}
