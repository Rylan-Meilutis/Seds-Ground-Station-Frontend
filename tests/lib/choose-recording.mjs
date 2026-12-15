import assert from "node:assert/strict";

// Run inside the browser after layout, including enlarged system text.
export function inspectPickerRows(dialog) {
  function luminance(color) {
    const [r, g, b] = color.match(/[\d.]+/g).slice(0, 3).map(channel => {
      const s = Number(channel) / 255;
      return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    });
    return r * 0.2126 + g * 0.7152 + b * 0.0722;
  }
  const findings = [];
  for (const row of dialog.querySelectorAll("[data-recording-id]")) {
    if (!row.checkVisibility()) continue;
    const bounds = row.getBoundingClientRect();
    const background = luminance(getComputedStyle(row).backgroundColor);
    const painted = [];
    for (const part of row.children) {
      const range = document.createRange();
      range.selectNodeContents(part);
      for (const rect of range.getClientRects()) {
        if (rect.width === 0 || rect.height === 0) continue;
        if (rect.top < bounds.top - 1 || rect.bottom > bounds.bottom + 1 ||
            rect.left < bounds.left - 1 || rect.right > bounds.right + 1) {
          findings.push("Text extends outside its row: " + row.dataset.recordingId);
        }
        // The time and size can be separate text nodes beside each other on a line.
        if (painted.some(prev =>
          Math.min(prev.right, rect.right) - Math.max(prev.left, rect.left) > 1 &&
          Math.min(prev.bottom, rect.bottom) - Math.max(prev.top, rect.top) > 1
        )) findings.push("Text fragments overlap inside the row: " + row.dataset.recordingId);
        painted.push(rect);
      }
      const color = luminance(getComputedStyle(part).color);
      const contrast = (Math.max(color, background) + 0.05) / (Math.min(color, background) + 0.05);
      if (contrast < 4.5) findings.push("Row text contrast below 4.5: " + row.dataset.recordingId);
    }
  }
  return findings;
}

// Exercise the app's visible recording picker with the original opaque station ID.
export async function chooseRecording(page, trigger, id) {
  await trigger.click();
  const dialog = page.getByRole("dialog", { name: "Choose a recording" });
  await dialog.getByRole("searchbox", { name: "Search recordings" }).fill(id);
  const rows = dialog.locator("[data-recording-id]");
  for (const row of await rows.all()) {
    if ((await row.getAttribute("data-recording-id")) === id) {
      assert.deepEqual(await dialog.evaluate(inspectPickerRows), []);
      await row.click();
      return;
    }
  }
  throw new Error("Listed recording unavailable: " + id);
}
