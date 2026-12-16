// Two independent browser clients share only these ordinary station records and receipts.
import assert from 'node:assert/strict';

export const notePath = '/api/alerts/disconnections';
export const actor = 'Avery';
export const reader = 'Morgan';
const time = 1730000000000;
function occurrence(key, source, id, severity, message) {
    return {key,source,authority:'office',occurrence_id:'office:'+id,severity,message,state:'active',
        raised_at_ms:time,updated_at_ms:time,resolved_at_ms:null};
}
export function officeSnapshot() {
    const loss = occurrence('board_offline:Reader','Reader','reader','warning','Reader link unavailable.');
    const error = occurrence('archive_index_unavailable:Reader','Reader','index','error','Current index unavailable.');
    const link = {condition_authority:error.authority,condition_occurrence_id:error.occurrence_id,
        outage_authority:loss.authority,outage_occurrence_id:loss.occurrence_id,source:loss.source};
    return {authority:'office',version:1,revision:1,complete:true,evaluated:[loss,error].map(({key,source})=>({key,source})),
        records:[loss,error],awaiting_evidence:[],persistence_error:null,
        active_display_occurrence_ids:[error.occurrence_id],outage_ack_targets:[link]};
}
export function reviewFixture(input) {
    const snapshot=structuredClone(input.conditions || input);
    const notes=input.disconnections;
    const target=snapshot.outage_ack_targets.find(target=>target.condition_occurrence_id!==target.outage_occurrence_id);
    assert(target,'requires a distinct linked underlying occurrence');
    const condition=snapshot.records.find(row=>row.authority===target.condition_authority&&row.occurrence_id===target.condition_occurrence_id);
    const outage=snapshot.records.find(row=>row.authority===target.outage_authority&&row.occurrence_id===target.outage_occurrence_id);
    assert.equal(condition?.severity,'error');
    assert.equal(condition?.state,'active');
    assert.equal(outage?.severity,'warning');
    assert.equal(outage?.state,'active');
    assert.equal(outage.key,'board_offline:'+target.source);
    assert(snapshot.active_display_occurrence_ids.includes(condition.occurrence_id));
    assert(!snapshot.active_display_occurrence_ids.includes(outage.occurrence_id));
    const supplied=notes?.boards?.find(row=>row.authority===outage.authority && row.occurrence_id===outage.occurrence_id);
    if(notes){
        assert(supplied,'both projections must share the exact active occurrence');
        assert.equal(supplied.source,outage.source);
        assert.equal(supplied.connected,false);
    }
    const fixture={snapshot,condition,outage,target,subscriptions:[],reviewed:null,allow:true,status:200,refuse:0,
        clock:{timestamp_ms:time,utc_synced:true},
        conditions(){return snapshot;},
        notify(conditions=true){
            if (conditions) snapshot.revision++;
            for (const send of this.subscriptions) {
                if(conditions)send('AlertConditions',snapshot);
                send('DisconnectionNotesChanged');
            }
        },
        read(name,viewer){
            if(name!==notePath)return;
            if(this.status!==200)return {status:this.status,json:{reason:'Status unavailable.'}};
            return {json:{can_acknowledge:viewer===actor&&this.allow,boards:outage.state==='active'?[{
                authority:outage.authority,occurrence_id:outage.occurrence_id,source:outage.source,label:outage.source,
                raised_at_ms:outage.raised_at_ms,message:outage.message,connected:false,...supplied,acknowledgement:this.reviewed}]:[]}};
        },
        review({method,path,body},_broadcast,viewer){
            assert.equal(viewer,actor);
            assert.equal(method,'POST');
            assert.equal(path,notePath);
            assert.deepEqual(body,{authority:outage.authority,occurrence_id:outage.occurrence_id,confirm:true});
            if(this.refuse)return {status:this.refuse,json:{reason:'Review permission expired.'}};
            this.reviewed={acknowledged_by:viewer,acknowledged_at_ms:time+500};
            this.notify(false);
            return {json:{...body,connected:false,acknowledgement:this.reviewed}};
        }
    };
    return fixture;
}
