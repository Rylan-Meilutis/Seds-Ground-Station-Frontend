// Check only the optional preview period, after the synthetic recording is selected.
import assert from 'node:assert/strict';
import {dateSegments,nativeDateSize} from './painted-control-text.mjs';

import {dateFitProof} from './recordings-control-fit.mjs';

const captions=['Optional from (UTC)','to (UTC, exclusive)'];
const values=['2024-02-29','00:00','2024-03-01','23:59'];

async function keyboardOrder(page,inputs,load) {
    const controls=[...inputs,load];
    for(const [start,key,order] of [[0,'Tab',[0,1,2,3,4]],[4,'Shift+Tab',[4,3,2,1,0]]]) {
        await controls[start].focus();
        const visited=[start];
        for(let count=0;count<32 && visited.length<order.length;count++) {
            await page.keyboard.press(key);
            const active=await Promise.all(controls.map(control=>control.evaluate(el=>el===document.activeElement)));
            const index=active.indexOf(true);
            assert.notEqual(index,-1,'Focus left the preview controls during '+key);
            if(visited.at(-1)!==index)visited.push(index);
        }
        assert.deepEqual(visited,order,'Native segment navigation with '+key);
    }
}

export async function inspectPreviewDates(page,region,session,scope,ordinaryFonts,width,scale) {
    const combined=region.locator('input[type="datetime-local"]');
    const legacy=await combined.count()>0;
    const layout=legacy?'combined':'split';
    const expected=process.env.GS_PREVIEW_DATE_LAYOUT ?? 'split';
    assert(['combined','split'].includes(expected),'Unknown preview date format');
    assert.equal(layout,expected,'Native preview date format');
    const controls=[],data=[],failures=[];
    for(const [i,caption] of captions.entries()) {
        if(legacy) {
            controls.push({input:combined.nth(i),caption,label:caption,type:'datetime-local'});
        } else {
            const group=region.getByRole('group',{name:caption,exact:true});
            assert.equal(await group.count(),1);
            for(const [label,type] of [['Date','date'],['Time','time']]) {
                controls.push({input:group.getByLabel(label,{exact:true}),caption,label,type});
            }
        }
    }
    assert.equal(await region.locator('input:is([type=datetime-local],[type=date],[type=time])').count(),controls.length);
    for(const [i,{input,type}] of controls.entries()) {
        const font=await input.evaluate((el,i)=>{
            el.dataset.qaDate=String(i);
            return {type:el.type,size:parseFloat(getComputedStyle(el).fontSize)};
        },i);
        assert.equal(font.type,type);
        const key=width+'/'+i;
        if(scale===1)ordinaryFonts.set(key,font.size);
        assert(Math.abs(font.size/ordinaryFonts.get(key)-scale)<0.005,'Native input text scale');
        assert.equal(await input.inputValue(),'');
    }
    async function measure(state) {
        for(const [i,{input,caption,label,type}] of controls.entries()) {
            const size=await input.evaluate(nativeDateSize);
            assert.equal(size.label,label);
            const selector=scope+' [data-qa-date="'+i+'"]';
            const native=await dateSegments(session,selector,type);
            for(const field of native.fields)field.outsideViewport=field.left<size.visibleBounds.left-1 || field.right>size.visibleBounds.right+1;
            const indicator=native.indicator;
            if(type==='date')assert(indicator,'Expected the native calendar picker');
            const pickerClipped=indicator && (indicator.left<size.visibleBounds.left-1 || indicator.right>size.visibleBounds.right+1);
            const proof=await dateFitProof(input,session,selector,type,size,native);
            data.push({state,caption,type,...size,native,proof});
            if((size.clipped && !proof?.fits) || size.viewportClipped || pickerClipped || native.fields.some(f=>f.clipped || f.outsideViewport))
                failures.push({kind:type,label:caption+' / '+label,state,reason:'Date or time control or a native segment is clipped'});
        }
    }
    await measure('empty');
    if(!legacy) {
        const inputs=controls.map(c=>c.input);
        const load=region.getByRole('button',{name:'Load / refresh graphs',exact:true});
        await keyboardOrder(page,inputs,load);
        // Enter the first time before its date and the second date before its time.
        for(const i of [1,0,2,3])await inputs[i].fill(values[i]);
        assert.deepEqual(await Promise.all(inputs.map(input=>input.inputValue())),values);
        await measure('filled');
        await inputs[0].fill('');
        assert.deepEqual(await Promise.all(inputs.map(input=>input.inputValue())),['',...values.slice(1)]);
        for(const input of inputs.slice(1))await input.fill('');
        assert.deepEqual(await Promise.all(inputs.map(input=>input.inputValue())),['','','','']);
        await inputs[3].blur();
    }
    return {layout,checked:controls.length,data,failures};
}
