// Local dialog only. The station header must remain accessible while reviewing.
(()=>{
    const root=document.getElementById('__IDENTIFIER__');
    if(!root || root.dataset.placed) return;
    const opener=document.querySelector('[data-delete-return]')||document.activeElement;
    opener?.removeAttribute('data-delete-return');
    const header=[...document.querySelectorAll('.gs26-header-row')];
    const pane=root.closest('[data-workspace-pane]');
    const collections=['.gs26-recording-store','[data-fire-archive]','[data-sim-runs]'];
    const collection=collections.find(selector=>opener?.closest(selector) || root.closest(selector)
        || root.nextElementSibling?.matches(selector));
    let closedResults=false;
    // The station header remains available. Limit the accessibility boundary
    // to saved-data collections, including a list that refreshes under review.
    const covered=new Map();
    const scopes=collections.join(',');
    const cover=element=>{
        if(element===root || element.inert || element.matches('style,script,template')) return;
        if(element.contains(root)){
            for(const child of element.children) cover(child);
        }else{
            // Keep both keyboard and screen-reader navigation in sync.
            // Preserve a collection's own accessibility state across Cancel.
            covered.set(element,element.getAttribute('aria-hidden'));
            element.inert=true;
            element.setAttribute('aria-hidden','true');
        }
    };
    const coverCollections=()=>{
        for(const element of document.querySelectorAll(scopes)) cover(element);
    };
    const place=()=>{
        let edge=0;
        for (const element of header) {
            const rect=element.getBoundingClientRect();
            if (rect.width && rect.height) edge=Math.max(edge,rect.bottom);
        }
        if(pane) edge=Math.max(edge,pane.getBoundingClientRect().top);
        root.style.setProperty('--gs-delete-top',Math.ceil(edge)+'px');
        root.dataset.placed='true';
    };
    place();
    const observer = new ResizeObserver(place);
    for (const element of header) observer.observe(element);
    if (pane) observer.observe(pane);
    window.addEventListener('resize',place);
    const disallowKeyCommit=event=>{
        if((event.key==='Enter'||event.key===' '||event.code==='Space')
                && event.target.closest('[data-delete-confirm],[data-delete-protected],[data-delete-continue]')){
            event.preventDefault();
            event.stopPropagation();
        }
    };
    // Treat a double-click as one action. A fresh pointer press is needed
    // after the protected review replaces Continue with the final button.
    root.addEventListener('click',event=>{
        if(event.target.closest('[data-delete-close]') && root.querySelector('[data-delete-plan]')){
            closedResults=true;
        }
        if(event.detail>1 && (event.target.closest('[data-delete-protected],[data-delete-confirm]') ||
            (event.target.closest('[data-delete-cancel]') && root.querySelector('[data-delete-protected]')))){
            event.preventDefault();
            event.stopImmediatePropagation();
        }
    },true);
    root.addEventListener('keydown',disallowKeyCommit,true);
    root.addEventListener('keyup',disallowKeyCommit,true);
    // Confirmation buttons disappear during the last read. Focus can land on
    // body before the platform delivers the Cancel button's focus event.
    const keys=event=>{
        if(!root.isConnected || event.defaultPrevented || event.isComposing ||
            event.altKey || event.ctrlKey || event.metaKey) return;
        const active=document.activeElement;
        const inHeader=header.some(element=>element.contains(active));
        const top=[...document.querySelectorAll('[data-delete-review]')].at(-1);
        if(root!==top) return;
        if(event.key==='Escape'){
            if(inHeader) return;
            const dismiss=root.querySelector('[data-delete-cancel],[data-delete-close]');
            if(!dismiss || dismiss.disabled) return;
            event.preventDefault();
            event.stopPropagation();
            dismiss.click();
        }else if(event.key==='Tab'){
            // Include the persistent station header in the tab order. Never
            // send keyboard focus to controls covered by the review.
            const targets=[...header,root].flatMap(element=>[
                ...element.querySelectorAll('a[href],button,input,select,textarea,summary,[tabindex]')
            ]).filter(element=>{
                if(element.tabIndex<0 || element.matches(':disabled') || element.closest('[inert],[hidden]'))
                    return false;
                // A closed disclosure can retain layout boxes for its hidden
                // buttons. Only its summary belongs in the keyboard order.
                for(let parent=element.parentElement;parent;parent=parent.parentElement){
                    if(parent.matches('details:not([open])') &&
                        !parent.querySelector(':scope > summary')?.contains(element)) return false;
                }
                return element.getClientRects().length && element.checkVisibility?.()!==false &&
                    getComputedStyle(element).visibility==='visible';
            });
            const order=[...new Set(targets)];
            if(!order.length) return;
            const index=order.indexOf(active);
            const next=index<0 ? (event.shiftKey?order.length-1:0) :
                (index+order.length+(event.shiftKey?-1:1))%order.length;
            event.preventDefault();
            event.stopPropagation();
            order[next].focus();
        }
    };
    window.addEventListener('keydown',keys,true);
    const mounted=new MutationObserver(changes=>{
        if(root.isConnected){
            if(changes.some(change=>change.addedNodes.length && !root.contains(change.target) &&
                (change.target.closest?.(scopes) || [...change.addedNodes].some(node=>
                    node.matches?.(scopes) || node.querySelector?.(scopes))))) coverCollections();
            return;
        }
        mounted.disconnect();
        for(const [element,previous] of covered){
            if(element.getAttribute('aria-hidden')==='true'){
                if(previous===null) element.removeAttribute('aria-hidden');
                else element.setAttribute('aria-hidden',previous);
            }
            element.inert=false;
        }
        covered.clear();
        observer.disconnect();
        window.removeEventListener('resize',place);
        window.removeEventListener('keydown',keys,true);
        requestAnimationFrame(()=>{
            if(document.activeElement!==document.body) return;
            // A successful refresh can remove the invoking row even after Close.
            if(!closedResults && opener?.isConnected && !opener.disabled && opener!==document.body){
                opener.focus({preventScroll:true});
                return;
            }
            const heading=collection && (pane || document).querySelector(collection)?.querySelector('h2,h3,h4');
            if(heading){
                if(!heading.hasAttribute('tabindex')) heading.tabIndex=-1;
                heading.focus();
            }
        });
    });
    mounted.observe(document.body,{subtree:true,childList:true});
    root.querySelector('[data-delete-cancel]')?.focus({preventScroll:true});
    coverCollections();
})();
