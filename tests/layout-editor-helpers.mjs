// Shared steps for browser tests that change the layout: Settings opens on a
// section list, and pages, dashboard cards and the watch are arranged in
// Settings → Layout (the layout editor). Tests that embed their fixture as a
// data: module inline this file's text (LAYOUT_EDITOR_HELPERS).
export async function openSettings(page){
 // The sidebar's Settings link, or the Settings button of the tab layout
 // (inside the Tools menu on narrow screens).
 const entry=page.getByRole('link',{name:'Settings',exact:true}).or(page.getByRole('button',{name:'Settings',exact:true}));
 const tools=page.getByRole('button',{name:'Tools',exact:true});
 await entry.or(tools).first().waitFor({state:'attached'});
 if(!await entry.count()||!await entry.first().isVisible()){await tools.click();}
 await entry.first().click();
 await page.locator('.gs26-settings').first().waitFor();
}
export async function openSettingsSection(page,key){
 const client=page.getByRole('button',{name:'Client',exact:true});
 if(await client.count())await client.click();
 const back=page.getByRole('button',{name:'Back to all settings',exact:true});
 if(await back.count())await back.click();
 await page.locator('[data-settings-scope=client],'+`[data-settings-tab="${key}"]`).first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator(`[data-settings-tab="${key}"]`).click();
}
export async function closeSettings(page){await page.getByRole('button',{name:'Close',exact:true}).first().click();}
const ARRANGE={pages:'Arrange pages',dashboard:'Arrange dashboard',data:'Arrange data',watch:'Arrange watch'};
export async function openLayoutEditor(page,target){
 if(!await page.locator('.gs26-settings').count())await openSettings(page);
 await openSettingsSection(page,'layout');
 await page.getByRole('button',{name:ARRANGE[target],exact:true}).click();
 await page.locator('#gs26-layout-editor').waitFor();
 const skip=page.locator('.gs26-le-guide').getByRole('button',{name:'Skip',exact:true});
 if(await skip.count())await skip.click();
}
export function layoutEditor(page){return page.locator('#gs26-layout-editor');}
export async function openCardDetails(page,label){
 await layoutEditor(page).getByRole('button',{name:`Details for ${label}`,exact:true}).click();
 const editor=page.locator('.gs26-le-modal .gs26-card-editor');await editor.waitFor();return editor;
}
export async function closeDetails(page){await page.locator('.gs26-le-modal').getByRole('button',{name:'Done',exact:true}).click();}
export async function addFromPicker(page,slotTitle,label){
 await layoutEditor(page).getByRole('button',{name:`Add to ${slotTitle}`,exact:true}).click();
 await page.locator('.gs26-le-picker button').filter({has:page.getByText(label,{exact:true})}).first().click();
}
export async function removeFromLayout(page,label){await layoutEditor(page).getByRole('button',{name:`Remove ${label}`,exact:true}).click();}
/// Save through the summary dialog and return to Settings.
export async function saveLayout(page){
 await layoutEditor(page).getByRole('button',{name:'Save…',exact:true}).click();
 await page.locator('.gs26-le-modal').getByRole('button',{name:'Save',exact:true}).click();
 await layoutEditor(page).locator('.gs26-le-saved').getByRole('button',{name:'Back to Settings',exact:true}).click();
 await layoutEditor(page).waitFor({state:'detached'});
}
/// Leave the editor without saving (discarding a draft if one is open).
export async function closeLayoutEditor(page){
 await layoutEditor(page).locator('header').getByRole('button',{name:'Back to Settings',exact:true}).click();
 const discard=page.getByRole('button',{name:'Discard',exact:true});
 if(await discard.count())await discard.click();
 await layoutEditor(page).waitFor({state:'detached'});
}
/// Pin telemetry cards to the top bar (Settings → Layout → Navigation).
export async function pinCards(page,labels){
 await openSettings(page);await openSettingsSection(page,'layout');
 for(const label of labels)await page.locator('.gs26-settings').getByRole('checkbox',{name:label,exact:true}).check();
 await closeSettings(page);
}
