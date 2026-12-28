// Ordinary shared display preferences through the actual Settings view, with local fixtures only.
import assert from 'node:assert/strict';
import {capture,deferred,launch,navigate,openStation,readJson,themes} from './lib/generic-settings-station.mjs';

const bench=await readJson('tests/fixtures/generic-preferences/bench.json');
const room=await readJson('tests/fixtures/generic-preferences/room.json');
const parameters='/api/station/parameters';
const access='/api/station/settings/access';
const selector='[data-site-preferences]';

async function enter(page){
    await navigate(page,'Settings');
    await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
    await page.getByRole('navigation',{name:'Ground Station settings sections'}).locator('[data-station-section="network"]').click();
}

function station(allowed) {
    let catalog=structuredClone(bench),listed=structuredClone(bench.parameters);
    let gate=deferred(),refusal,putGate;
    const events=[];
    async function reply(request,name){
        if(name===access)return {json:{version:1,settings:listed.map(p=>({id:'parameter:'+p.id,
            label:p.label,section:p.section,requires:[[p.edit_permission]],editable:allowed && p.editable}))}};
        if(name!==parameters)return null;
        const method=request.method();
        events.push(method);
        if(method==='GET'){
            if(gate)await gate.promise;
            return {json:{...catalog,parameters:(catalog.parameters||[]).map(p=>({...p,editable:allowed && p.editable}))}};
        }
        assert.equal(method,'PUT');
        const body=request.postDataJSON();
        assert.ok(Object.keys(body.values).every(key=>catalog.parameters.some(p=>p.id===key && key.startsWith('site.'))));
        if(putGate)await putGate.promise;
        if(refusal)return refusal;
        assert.ok(allowed,'read-only viewer cannot write');
        assert.equal(body.expected_revision,catalog.revision);
        assert.equal(body.expected_schema_revision,catalog.schema_revision);
        for(const [id,v] of Object.entries(body.values)){
            const p=catalog.parameters.find(p=>p.id===id);p.value=v??p.default;p.configured=v!==null;
        }
        catalog.revision++;
        return {json:catalog};
    }
    return {events,reply,allowGet(){gate?.resolve();gate=null;},setCatalog(c){catalog=structuredClone(c);if(c.parameters?.length)listed=structuredClone(c.parameters);},
        fail(status,message){refusal={status,json:{error:message,reason:message}};},recover(){refusal=null;},
        holdPut(){putGate=deferred();},allowPut(){putGate?.resolve();putGate=null;}};
}
const browser=await launch();
try{
    for(const theme of themes){
        for(const allowed of [true,false]){
            const fixture=station(allowed);
            const app=await openStation(browser,{theme,allowed,reply:fixture.reply});
            try{
                const {page}=app;
                const panel=page.locator(selector);
                const row=id=>panel.locator('[data-site-preference="'+id+'"]');
                const save=panel.locator('[data-site-preferences-save]');
                const result=panel.locator('[data-site-preferences-result]');
                const reload=()=>panel.getByRole('button',{name:'Reload',exact:true}).click();
                async function explanation(container,title,text,state) {
                    const about=container.getByRole('button',{name:'About '+title,exact:true});
                    await about.click();
                    const dialog=page.getByRole('dialog',{name:title,exact:true});
                    await dialog.getByText(text,{exact:true}).waitFor();
                    if(state)await capture(page,'[role=dialog][aria-label="'+title+'"]',state,theme);
                    await dialog.getByRole('button',{name:'Close',exact:true}).click();
                }
                await enter(page);
                await panel.getByText('Loading station preferences…',{exact:true}).waitFor();
                if(allowed)await capture(page,selector,'preferences-loading',theme);
                fixture.allowGet();
                await row('site.display_digits').waitFor();
                const digits=row('site.display_digits').getByRole('combobox');
                assert.equal(await digits.locator('option').count(),4);
                const labels=row('site.show_labels').getByRole('switch',{name:'Show labels',exact:true});
                assert.equal(await labels.count(),1,'a site boolean is the same switch as an ordinary row');
                assert.equal(await labels.isChecked(),true);
                assert.equal(await row('site.show_labels').locator('button[aria-pressed]').count(),0,'no Visible/Hidden button pair');
                assert.match(await row('site.show_labels').innerText(),/Visible/);
                assert.equal(await row('site.grid_spacing').getByRole('textbox').count(),1);
                if(!allowed){
                    assert.ok(await digits.isDisabled());
                    assert.ok(await labels.isDisabled());
                    assert.ok(await row('site.grid_spacing').getByRole('textbox').isDisabled());
                    await panel.getByText('View only.',{exact:true}).first().waitFor();
                    await capture(page,selector,'preferences-read-only',theme);
                    assert.deepEqual(app.puts,[]);app.assertIsolated();
                    console.log('PASS',theme,'read-only station rows and reasons; zero saves');continue;
                }
                assert.ok(await save.isDisabled(),'unchanged draft cannot save');
                await capture(page,selector,'preferences-bench',theme);
                await digits.selectOption('3');
                await labels.focus();await page.keyboard.press('Space');
                assert.equal(await labels.isChecked(),false);
                assert.match(await row('site.show_labels').innerText(),/Hidden/);
                await page.waitForTimeout(2500);
                assert.deepEqual(app.puts,[],'a switch press only stages the value');
                await row('site.grid_spacing').getByRole('textbox').fill('2.5');
                const put=page.waitForRequest(r=>new URL(r.url()).pathname===parameters && r.method()==='PUT');
                fixture.holdPut();
                await save.click();await put;
                assert.ok(await save.isDisabled());
                await capture(page,selector,'preferences-saving',theme,save);
                fixture.allowPut();
                await result.filter({hasText:/^Saved\.$/}).waitFor();
                assert.deepEqual(app.puts[0],{expected_revision:bench.revision,expected_schema_revision:bench.schema_revision,
                    values:{'site.display_digits':3,'site.show_labels':0,'site.grid_spacing':2.5}});
                assert.ok(fixture.events.lastIndexOf('GET')>fixture.events.lastIndexOf('PUT'),'successful PUT was reread');
                await capture(page,selector,'preferences-saved',theme,result);
                await row('site.grid_spacing').getByRole('button',{name:'Use default',exact:true}).click();
                await save.click();
                await result.filter({hasText:/^Saved\.$/}).waitFor();
                assert.deepEqual(app.puts[1].values,{'site.grid_spacing':null});
                console.log('PASS',theme,'ordinary number, Boolean, choice, both stamps, zero future updates, and explicit null reset');

                fixture.setCatalog(room);
                await reload();
                const view=row('site.room_view').getByRole('combobox');
                await view.waitFor();
                assert.deepEqual(await view.locator('option').evaluateAll(opts=>opts.map(o=>[o.value,o.label])),room.parameters[0].choices.map(c=>[String(c.value),c.label]));
                assert.equal(await view.inputValue(),'20');
                const literal=row('site.text_lines');
                const literalField=literal.getByRole('textbox',{name:'Maximum rows <example>',exact:true});
                await literalField.waitFor();
                assert.ok(await literalField.isDisabled(),'the literal station text belongs to a read-only preference');
                await literal.getByRole('button',{name:'About Maximum rows <example>',exact:true}).click();
                const info=page.getByRole('dialog',{name:'Maximum rows <example>',exact:true});
                await info.getByText('Show values < 2 & > 0',{exact:true}).waitFor();
                assert.equal(await page.locator('example').count(),0,'station labels render as ordinary text');
                await info.getByRole('button',{name:'Close',exact:true}).click();
                await capture(page,selector,'preferences-alternate',theme,view,view);
                await view.selectOption('40');
                const reason='The shared display definition changed. Reload before saving.';
                fixture.fail(409,reason);
                await save.click();
                await explanation(result,'Station response',reason,'preferences-conflict-reason');
                assert.deepEqual(app.puts.at(-1).values,{'site.room_view':40});
                assert.ok(await save.isDisabled());
                await capture(page,selector,'preferences-conflict',theme,result);
                const reordered=structuredClone(room);
                reordered.schema_revision='layout-room-v3';reordered.revision++;
                reordered.parameters[0].choices.reverse();
                fixture.recover();fixture.setCatalog(reordered);
                await reload();
                await page.waitForFunction(node=>node.options[0].value==='30',await view.elementHandle());
                assert.equal(await view.inputValue(),'20','the old duplicate-label draft does not rebind after reorder');
                await view.selectOption('40');
                const denied='This account can no longer change the room display.';
                fixture.fail(403,denied);
                await save.click();
                await explanation(result,'Station response',denied);
                assert.equal(app.puts.at(-1).expected_schema_revision,'layout-room-v3');
                await capture(page,selector,'preferences-refused',theme,result);
                console.log('PASS',theme,'duplicate labels, reordered values and definition stamp preserved; 409 and 403 shown');

                fixture.recover();
                const bad=structuredClone(room);
                delete bad.schema_revision;
                fixture.setCatalog(bad);await reload();
                await panel.getByText('Reload before editing.',{exact:true}).waitFor();
                assert.ok(await view.isDisabled());
                await capture(page,selector,'preferences-missing-revision',theme,panel.getByText('Reload before editing.',{exact:true}));
                const previous=structuredClone(room);
                previous.parameters[0].saved_value_error='A saved display detail no longer exists.';
                fixture.setCatalog(previous);await reload();
                const storedWarning=previous.parameters[0].saved_value_error;
                await explanation(panel,'Saved value',storedWarning);
                await capture(page,selector,'preferences-saved-value-warning',theme,row('site.room_view'));
                const problem='The display preference description could not be read.';
                fixture.setCatalog({version:1,revision:15,schema_error:{reason:problem},parameters:[]});await reload();
                await explanation(panel,'Preference details',problem);
                assert.equal(await panel.locator('[data-site-preference]').count(),0);
                await capture(page,selector,'preferences-description-error',theme);
                const empty={version:1,revision:16,schema_revision:'example-empty',parameters:[]};
                fixture.setCatalog(empty);await reload();
                await panel.getByText('No station preferences are listed.',{exact:true}).waitFor();
                await capture(page,selector,'preferences-empty',theme);
                fixture.setCatalog({version:1,revision:17,parameters:[]});await reload();
                await panel.waitFor({state:'detached'});
                assert.equal(app.puts.length,4,'navigation, reloads, warnings and rendering do not submit');
                app.assertIsolated();
                console.log('PASS',theme,'missing revision, invalid old value, empty and older station states');
            }finally{fixture.allowGet();fixture.allowPut();await app.close();}
        }
    }
}finally{await browser.close();}
