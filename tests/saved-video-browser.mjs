// The #438 runner remains an entry point for saved-video checks in the Replay workspace.
// For the historical, pre-disclosure comparison, run its original revision.
if (process.env.GS_VIDEO_EXPECT_BEFORE === '1') {
    throw new Error('Run the historical before-controls comparison with the #438 driver from 9776ea03.');
}
await import('./r1-cameras-browser.mjs');
