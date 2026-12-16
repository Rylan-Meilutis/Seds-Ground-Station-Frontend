// Synthetic responses only. The phone fixture has no commit handler.
export function savedRunDeletion(rows, commit, protectedId) {
    const fixture = {allowed:true, previews:[], commits:[]};
    fixture.handle = async (request, pathname, json, originalAccess) => {
        if (pathname === '/api/station/settings/access' && request.method === 'GET') {
            const access = originalAccess();
            const settings = access.settings.filter(field => field.id !== 'delete_saved_data');
            settings.push({id:'delete_saved_data',section:'flight',label:'Delete saved data',
                editable:fixture.allowed,requires:[['admin']]});
            json({...access,settings});
            return true;
        }
        const preview = pathname === '/api/data/delete/preview';
        if (!preview && pathname !== '/api/data/delete') return false;
        if (request.method !== 'POST' || (!preview && !commit)) {
            json({reason:'This fixture accepts only an explicit review.'},405);
            return true;
        }
        if (!fixture.allowed) {
            json({reason:'Deletion is unavailable to this reviewer.'},403);
            return true;
        }
        let body='';
        for await (const chunk of request) body+=chunk;
        const payload=JSON.parse(body);
        const selected=payload.items;
        if (!Array.isArray(selected) || !selected.length || selected.length>200 ||
            selected.some(item=>item.kind!=='sim_run' || !rows().some(row=>row.id===item.id)) ||
            typeof payload.protected!=='boolean' || payload.accepted_fire!==false) {
            json({reason:'Unexpected item or confirmation.'},400);
            return true;
        }
        const ids=[...new Set(selected.map(item=>item.id))];
        const plans=ids.map(id=>{
            const protectedRow=id===protectedId;
            const needs=protectedRow && !payload.protected ? ['protected'] : [];
            return {kind:'sim_run',id,label:rows().find(row=>row.id===id).name,
                status:needs.length?'needs_confirmation':preview?'would_delete':'deleted', found:true,
                protected:protectedRow,protected_reason:protectedRow?'Retained for archive review.':null,
                accepted_fire:false,consequence:null,needs,refusal:null,bytes:19,
                files:[{path:'notebooks/'+id+'.json',bytes:19,what:'sim_run'}],linked:[]};
        });
        if (preview) {
            fixture.previews.push({ids,protected:payload.protected});
            const ready=plans.filter(row=>row.status==='would_delete');
            json({items:plans,would_delete:ready.length,total_bytes:19*ready.length,needs:plans.some(row=>row.needs.length)?['protected']:[]});
        } else {
            const deleted=plans.filter(row=>row.status==='deleted').map(row=>row.id);
            fixture.commits.push({ids,protected:payload.protected});
            commit(deleted);
            json({results:plans,deleted:deleted.length,not_deleted:plans.length-deleted.length,bytes_freed:19*deleted.length});
        }
        return true;
    };
    return fixture;
}
