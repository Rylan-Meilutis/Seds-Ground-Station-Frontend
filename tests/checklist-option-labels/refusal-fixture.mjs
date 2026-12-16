// Synthetic station descriptors only. No file contents, provider calls or enabled writes.
import {openDesk} from './fixture.mjs';

const origin = 'http://127.0.0.1:43210';
const settingsPath = '/api/station/motor-prediction';
const simulatorPath = '/api/station/simulator';
const accessPath = '/api/station/settings/access';

export const fieldId = 'flightforge_motor';
export const refusal = 'Choose the FlightForge motor in Settings > Ground Station > Motor prediction.';
export const headline = 'FlightForge v1.4.0 (a1b2c3d4)';
export const fileLabel = 'Library catalogue.txt';
export const grainLabel = 'Dotted';
export const digest = '0123456789abcdef'.repeat(4);
export const decoys = ['/example/private/catalogue', 'Bearer synthetic-example-only'];
export const optionLabels = ['Desk catalogue', 'Shelf catalogue'];

function responses(kind) {
    const editable = kind === 'refused-editor';
    const configured = ['configured', 'configured-refused'].includes(kind);
    const options = optionLabels.map((label, i) => ({
        value:['example-desk','example-shelf'][i], label, disabled:false, reason:null
    }));
    // Published stations describe this row as mission. The app opens it under Motor.
    const choice = {id:fieldId, label:'FlightForge motor', section:'mission', group:'Motor prediction',
        type:'select', options, value:configured ? options[0].value : null, configured, default:null,
        editable, edit_permission:'edit_settings', disabled_reason:editable ? null : 'Read only.'};
    const provider = {id:'flightforge', label:'FlightForge', program_version:'1.4.0',
        api_version:1, inactive_reason:null, unavailable:null};
    const setup = {provider:'flightforge', provider_label:'FlightForge', grain:null, grain_source:null,
        motor:null, refusal:configured && kind !== 'configured-refused' ? null : refusal};
    if (configured) Object.assign(setup, {
        grain:'example-paper', grain_label:grainLabel, grain_source:'setting',
        motor:{name:fileLabel, sha256:digest}
    });
    // Unknown metadata is deliberately inert. It must never be dumped into the visible UI.
    if (kind === 'configured-refused') setup.diagnostic = {path:decoys[0], header:decoys[1]};
    const motorProvider = {provider:'flightforge', label:'FlightForge', program_version:'1.4.0',
        program_release:'v1.4.0', program_commit:'a1b2c3d4'};
    if (kind === 'provider-only') motorProvider.program_release = 'example-preview';
    if (kind === 'unsafe-build-labels') {
        Object.assign(provider,{program_version:decoys[1]});
        Object.assign(motorProvider,{program_version:decoys[1], program_release:decoys[0], program_commit:'?key=synthetic-example-only'});
    }
    if (kind === 'different-provider') motorProvider.provider = 'other';
    if (kind === 'different-version') motorProvider.program_version = '0.7.0';
    // The sidebar's identity and the nested model identity are independent.
    return {
        [settingsPath]:{version:1, revision:3, provider, settings:[choice],
            ...(kind === 'provider-only' ? {} : {setup})},
        [simulatorPath]:{provider:'station', label:'Simulator', capabilities:['predict_burn'],
            motor_provider:motorProvider},
        [accessPath]:{version:2, settings:[{id:fieldId, label:choice.label, section:choice.section,
            editable, reason:choice.disabled_reason, confirm:'none'}]}
    };
}

export async function openFileCase(browser, theme, kind) {
    const documents = responses(kind), reads = {catalogue:0, simulator:0, access:0};
    const counters = {[settingsPath]:'catalogue', [simulatorPath]:'simulator', [accessPath]:'access'};
    // Reuse the sealed local fixture's asset server, read-only role, socket and write guards.
    const adapter = {async newContext(options) {
        const context = await browser.newContext(options);
        return {
            addInitScript:context.addInitScript.bind(context), close:context.close.bind(context),
            route:context.route.bind(context), routeWebSocket:context.routeWebSocket.bind(context),
            async newPage() {
                for (const [endpoint, json] of Object.entries(documents)) {
                    await context.route(origin + endpoint, async route => {
                        if (route.request().method() !== 'GET') return route.fallback();
                        reads[counters[endpoint]]++;
                        return route.fulfill({json});
                    });
                }
                return context.newPage();
            }
        };
    }};
    return {desk:await openDesk(adapter,theme,'viewer'), reads};
}
