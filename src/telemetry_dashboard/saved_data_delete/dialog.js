// Local dialog only. The station header must remain accessible while reviewing.
(()=>{
    const root=document.getElementById('__IDENTIFIER__');
    if(!root || root.dataset.placed) return;
    const opener=document.querySelector('[data-delete-return]')||document.activeElement;
    opener?.removeAttribute('data-delete-return');
    const header=[...document.querySelectorAll('.gs26-header-row')];
    const pane=root.closest('[data-workspace-pane]');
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
        if(event.detail>1 && (event.target.closest('[data-delete-protected],[data-delete-confirm]') ||
            (event.target.closest('[data-delete-cancel]') && root.querySelector('[data-delete-protected]')))){
            event.preventDefault();
            event.stopImmediatePropagation();
        }
    },true);
    root.addEventListener('keydown',disallowKeyCommit,true);
    root.addEventListener('keyup',disallowKeyCommit,true);
    const mounted=new MutationObserver(()=>{
        if(root.isConnected) return;
        mounted.disconnect();
        observer.disconnect();
        window.removeEventListener('resize',place);
        requestAnimationFrame(()=>{
            if(opener?.isConnected && !opener.disabled && document.activeElement===document.body){
                opener.focus({preventScroll:true});
            }
        });
    });
    mounted.observe(document.body,{subtree:true,childList:true});
    root.querySelector('[data-delete-cancel]')?.focus({preventScroll:true});
})();
