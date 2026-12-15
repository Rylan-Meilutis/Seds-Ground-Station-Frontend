// Exercise the app's visible recording picker with the original opaque station ID.
export async function chooseRecording(page, trigger, id) {
  await trigger.click();
  const dialog = page.getByRole("dialog", { name: "Choose a recording" });
  await dialog.getByRole("searchbox", { name: "Search recordings" }).fill(id);
  const rows = dialog.locator("[data-recording-id]");
  for (const row of await rows.all()) {
    if ((await row.getAttribute("data-recording-id")) === id) {
      await row.click();
      return;
    }
  }
  throw new Error("Listed recording unavailable: " + id);
}
