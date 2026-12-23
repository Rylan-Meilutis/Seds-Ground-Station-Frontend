// Inspect an already rendered view. Off-screen content of the active scroll pane is included.
export function reportLayout(root) {
    const issues=[],seen=new Set();let rows=0,words=0,controlCount=0;
    const ctx=document.createElement('canvas').getContext('2d');
    const text=el=>(el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();
    const visible=el=>el.getClientRects().length && el.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}) &&
        !el.closest('template,[hidden],[inert]') && !el.closest('svg');
    const name=el=>el.getAttribute('aria-label')||el.labels?.[0]?.firstChild?.textContent.trim()||text(el).slice(0,90);
    const add=(kind,el,detail={})=>{
        const item={kind,tag:el.localName,label:name(el),...detail},key=JSON.stringify(item);
        if(!seen.has(key)){issues.push(item);seen.add(key);}
    };
    const number=n=>Math.round(n*100)/100;
    const room=(el,s=getComputedStyle(el))=>el.clientWidth-parseFloat(s.paddingLeft||0)-parseFloat(s.paddingRight||0);
    const width=(s,word)=>{ctx.font=s.font;ctx.letterSpacing=s.letterSpacing==='normal'?'0px':s.letterSpacing;return ctx.measureText(word).width;};
    const page=root.closest('[data-workspace-pane]')||root;
    const pageWidth=Math.min(document.documentElement.clientWidth,room(page));
    const details=root.querySelectorAll('dd,td,[data-review-value]');
    for(const el of details) {
        if(!visible(el) || el.closest('[data-review-metrics],.gs26-fire-figures'))continue;
        if(el.tagName==='TD' && el.closest('tr')?.children.length!==2)continue;
        rows++;
        const s=getComputedStyle(el),value=text(el),ch=width(s,'0'),box=el.getBoundingClientRect(), measure=room(el,s);
        const label=el.previousElementSibling;
        const pair=el.closest('dl,table,[data-review-details]');
        const isValue=el.matches('dd,[data-review-value]')||el.cellIndex===1;
        if(!isValue || !pair || !value || !ch)continue;
        const labelBox=label?.getBoundingClientRect();
        const stacked=labelBox && labelBox.bottom<=box.top+2;
        const wanted=Math.min(32*ch,Math.max(0,pageWidth-36));
        const ample=pageWidth>32*ch+36;
        // Allow the actual full-width stacked row to consume normal panel gutters.
        // A narrow card does not get to define the available width of a desktop pane.
        const stackedRoom=stacked && pair.getBoundingClientRect().width>pageWidth-110
            ?Math.min(wanted,room(pair)):wanted;
        const minimum=ample?32*ch:stackedRoom;
        const context={value:value.slice(0,80),label:text(label||el).slice(0,70),ch:number(ch),actualPx:number(measure),minPx:number(minimum),stacked:!!stacked};
        // A 1px rounding allowance covers fractional grid tracks.
        if(measure+1<minimum && (!stacked || width(s,value)>measure+1 || el.closest('[data-review-details]')))add('narrow-value-column',el,context);
        if(!ample && !stacked && width(s,value)>measure+1)add('unstacked-narrow-value',el,context);
        if(/^\s*—\s*$/.test(value)||/(?:^|\s)[—](?:\s*[/,±]|$)|[/,±]\s*—/.test(value))add('missing-value-placeholder',el,context);
        if(isValue && /[0-9]\s*[^ ]*\s*(?:, burn |, peak |±\s*—)/i.test(value))add('compound-value',el,context);
        if(value==='burn_report' || (text(label||el)==='Result' && value==='Launch clock reset'))add('internal-value',el,context);
        if(value.length>=90 && /[.!?]\s+[A-Z]/.test(value))add('prose-in-value',el,context);
    }
    const nodes=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);
    while(nodes.nextNode()) {
        const node=nodes.currentNode, el=node.parentElement;
        if(!el || !visible(el)||el.closest('script,style,option,textarea,svg'))continue;
        const style=getComputedStyle(el);if(style.fontSize==='0px')continue;
        for(const word of node.textContent.matchAll(/[\p{L}\p{M}]+/gu)){
            if(word[0].length<2)continue;
            const range=document.createRange();range.setStart(node,word.index);range.setEnd(node,word.index+word[0].length);
            const tops=[];
            for(const r of range.getClientRects())if(r.width&&r.height&&!tops.some(y=>Math.abs(y-r.top)<1))tops.push(r.top);
            if(!tops.length)continue;
            words++;if(tops.length>1)add('split-word',el,{word:word[0],lines:tops.length});
        }
        if(el.matches('p,dt,dd,td,th,li,h2,h3,h4') && el.clientWidth) {
            const raw=node.textContent.trim(),ch=width(style,'0'),w=room(el,style);
            if(ch && width(style,raw)>12*ch && w+1<Math.min(12*ch,pageWidth-36))add('text-below-12ch',el,{actualCh:number(w/ch)});
            if(el.matches('p') && raw.length>=100 && w/ch>81 && width(style,raw)>80*ch)add('prose-over-80ch',el,{actualCh:number(w/ch)});
        }
    }
    const controls=root.querySelectorAll('select,button,[role="button"],summary,.gs-badge,[data-review-state],.gs-card');
    for(const el of controls) {
        if(!visible(el))continue;controlCount++;
        if(el.clientWidth && el.scrollWidth>el.clientWidth)add('control-width',el,{scrollPx:el.scrollWidth,clientPx:el.clientWidth});
        if(el.matches('button,[role=button],.gs-badge,[data-review-state]')&&el.clientHeight&&el.scrollHeight>el.clientHeight+1)
            add('control-height',el,{scrollPx:el.scrollHeight,clientPx:el.clientHeight});
        if(el.matches('button') && (el.hasAttribute('data-burn-report-choice')||el.closest('[data-layout-probe="report-choices"]'))){
            const b=el.getBoundingClientRect(),cs=getComputedStyle(el),top=b.top+el.clientTop,left=b.left+el.clientLeft;
            const area={left:left+parseFloat(cs.paddingLeft),right:left+el.clientWidth-parseFloat(cs.paddingRight),top:top+parseFloat(cs.paddingTop),bottom:top+el.clientHeight-parseFloat(cs.paddingBottom)};
            const walk=document.createTreeWalker(el,NodeFilter.SHOW_TEXT);
            while(walk.nextNode()){
                const n=walk.currentNode;if(!n.textContent.trim()||!visible(n.parentElement))continue;
                const range=document.createRange();range.selectNodeContents(n);
                const boxes=[...range.getClientRects()].filter(r=>r.width&&r.height);
                if(boxes.some(r=>r.left<area.left-2||r.right>area.right+2||r.top<area.top-2||r.bottom>area.bottom+2))
                    add('report-choice-content-clipped',el,{text:n.textContent.trim().slice(0,75),lineHeight:cs.lineHeight,height:number(b.height)});
            }
        }
        if(el.matches('select') && !el.multiple && el.size<=1 && el.selectedOptions.length){
            const s=getComputedStyle(el),chosen=el.selectedOptions[0].label;
            const ruler=el.cloneNode(false);ruler.removeAttribute('id');ruler.add(new Option('Type sample'));
            ruler.style.cssText='position:fixed;visibility:hidden;pointer-events:none;inline-size:max-content;min-inline-size:0;max-inline-size:none;padding:0;border:0';
            ruler.style.font=s.font;document.body.append(ruler);
            ruler.style.appearance='auto';const standard=ruler.getBoundingClientRect().width;
            ruler.style.appearance='none';const arrow=s.appearance==='none'?0:standard-ruler.getBoundingClientRect().width;ruler.remove();
            if(width(s,chosen)>room(el,s)-arrow+0.5)add('selected-label-clipped',el,{selected:chosen,availablePx:number(room(el,s)-arrow),neededPx:number(width(s,chosen))});
        }
    }
    for(const graph of root.querySelectorAll('svg[data-thrust-plot],[data-review-chart] svg')){
        if(!graph.getClientRects().length)continue;
        const r=graph.getBoundingClientRect(),panel=graph.parentElement,min=room(panel)-3;
        if(r.width<min)add('plot-narrow',panel,{actualPx:number(r.width),availablePx:number(min)});
        const captions=graph.closest('figure')||graph;
        const axisNames=[...captions.querySelectorAll('text,div,span,p,figcaption')].filter(el=>{
            const value=(el.textContent||'').trim();
            return el.childElementCount===0 && /[a-z]{2,}\s*\([^()]+\)/i.test(value) && el.getClientRects().length;
        }).map(el=>(el.textContent||'').trim());
        if(new Set(axisNames).size<2 || !graph.getAttribute('aria-label'))add('plot-label-missing',panel,{axisNames});
        // Numbers on and around the plot stay readable: text drawn inside a scaled SVG
        // shrinks with it on a phone, so measure the size it is painted at.
        const base=parseFloat(getComputedStyle(captions).fontSize),scale=graph.getScreenCTM()?.a||1;
        for(const el of graph.matches('[data-thrust-plot]')?captions.querySelectorAll('text,span,div'):[]){
            if(el.childElementCount||!(el.textContent||'').trim()||!el.getClientRects().length)continue;
            const painted=parseFloat(getComputedStyle(el).fontSize)*(el.closest('svg')?scale:1);
            if(painted<base*0.75)add('plot-text-small',el,{text:el.textContent.trim().slice(0,40),paintedPx:number(painted),basePx:number(base)});
        }
    }
    for(const grid of root.querySelectorAll('.gs26-fire-grid')) {
        const rects=[...grid.querySelectorAll(':scope > [data-fire]')].filter(visible)
            .map(el=>({el,box:el.getBoundingClientRect()}));
        if(!rects.length||rects.some(({el})=>el.querySelector('details[open]')))continue;
        const bounds=grid.getBoundingClientRect(), lines=[];
        for(const row of rects){
            const {el,box}=row;
            if(box.left<Math.max(0,bounds.left)-1 || box.right>Math.min(document.documentElement.clientWidth,bounds.right)+1)add('archive-card-edge',el,{left:number(box.left),right:number(box.right)});
            let prior=lines.find(line=>Math.abs(line[0].box.top-box.top)<2);
            if(!prior){prior=[];lines.push(prior);}prior.push(row);
        }
        for(const line of lines)for(const {el,box} of line.slice(1)){
            if(Math.abs(box.height-line[0].box.height)>2)add('archive-card-height',el,{height:number(box.height),firstHeight:number(line[0].box.height)});
        }
        if(lines.length>1 && lines[0].length>1 && lines.at(-1).length===1){
            const tail=lines.at(-1)[0];
            if(tail.box.width>lines[0][0].box.width+2)add('archive-lone-card-width',tail.el,{width:number(tail.box.width),usual:number(lines[0][0].box.width)});
        }
    }
    const doc=document.documentElement;
    if(doc.scrollWidth>doc.clientWidth+1)add('page-overflow',root,{scrollPx:doc.scrollWidth,clientPx:doc.clientWidth});
    return {issues,rows,words,controlCount,detailGroups:root.querySelectorAll('[data-review-details]').length,metricGroups:root.querySelectorAll('[data-review-metrics]').length};
}
