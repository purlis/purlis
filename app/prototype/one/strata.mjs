// PROTOTYPE (#10909), throwaway. Attack 57: one order of layers. 57.1 Settings gets the keyboard back and Escape closes it; 57.2 each quick key with each
// layer open opens nothing under or over it, and a typed letter goes to no hidden field; 57.3 what has the keyboard is in sight at the largest text.
// Run: node one/strata.mjs [theme]; ONLY=1|2|3 runs one part.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", only = process.env.ONLY, bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 420)); if (!is) bad.push(says); };
async function part(n, size, run) {
  if (only && only !== n) return;
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${size.query ?? ""}`, width: size.width ?? 1440, height: size.height ?? 900, scale: 1 }); page.setDefaultTimeout(8000); await page.waitForTimeout(1000);
  try { await run(page, (ms) => page.waitForTimeout(ms)); } catch (error) { ok(false, `${n} runs`, String(error).slice(0, 260)); }
  const wrong = errors.filter((one) => one !== "no window"); ok(wrong.length === 0, `57.${n} no error`, wrong[0]); await browser.close();
}
/** Which layers are drawn, and where the keyboard is. */
const now = (page) => page.evaluate(() => {
  const drawn = (css) => [...document.querySelectorAll(css)].some((one) => one.getClientRects().length > 0), on = document.activeElement;
  const layers = [["settings", ".sf-settings"], ["way", ".wi"], ["dialog", '[role="dialog"]:not(.w-palette, .n-over, .w-palette *), [role="alertdialog"]'], ["palette", ".w-palette"], ["menu", '[role="menu"]']].filter(([, css]) => drawn(css)).map(([name]) => name);
  const at = on === document.body ? "nowhere" : on.closest('[role="menu"]') ? "menu" : on.closest(".w-palette") ? "palette" : on.closest('[role="dialog"], [role="alertdialog"]') ? "dialog" : on.closest(".wi") ? "way" : on.closest(".sf-settings") ? "settings" : "window";
  return { layers, at, says: `${on.tagName} ${(on.getAttribute("aria-label") ?? on.textContent ?? "").slice(0, 40)}` };
});
/** Every field that the open layer does not hold, and the prompt in front: a letter that lands there went to a hidden field. */
const beneath = (page) => page.evaluate(() => { const top = '[role="dialog"], [role="alertdialog"], .wi, [role="menu"]'; return JSON.stringify([[...document.querySelectorAll("input, textarea")].filter((one) => !one.closest(top)).map((one) => one.value), document.querySelector(".w-pane[data-front] .n-term")?.textContent.length]); });
const settings = async (page, wait) => { await page.keyboard.press("Meta+Comma"); await wait(700); };
await part("1", {}, async (page, wait) => {
  for (const [says, keys] of [["Command K, Escape", ["Meta+k", "Escape"]], ["Command P, Escape", ["Meta+p", "Escape"]], ["Command N, Escape", ["Meta+n", "Escape"]]]) {
    await page.locator(".w-pane[data-front] textarea").first().focus(); await settings(page, wait); await page.keyboard.press("Tab"); const was = await now(page);
    for (const key of keys) { await page.keyboard.press(key); await wait(900); } const then = await now(page);
    ok(then.layers.join() === "settings" && then.at === "settings" && then.says === was.says, `57.1 ${says} over Settings: back on the place it had`, [was, then]);
    await page.keyboard.press("Escape"); await wait(700); const shut = await now(page); ok(!shut.layers.includes("settings") && shut.at === "window", `57.1 ${says}, then Escape closes Settings`, shut); if (shut.layers.includes("settings")) { await page.evaluate(() => window.settings.put({ open: false })); await wait(400); }
  }
  await settings(page, wait); await page.keyboard.press("Meta+k"); await wait(500); await page.keyboard.type("Settings: Accounts"); await wait(400); await page.keyboard.press("Enter"); await wait(1100); const then = await now(page);
  ok(then.at === "settings" && /^H1/.test(then.says), "57.1 another page by Command K: the keyboard is on its title", then); await page.keyboard.press("Escape"); await wait(700); ok(!(await now(page)).layers.includes("settings"), "57.1 and Escape closes it", await now(page));
});
const LAYERS = {
  "Start a chat": async (page) => { await page.keyboard.press("Meta+n"); },
  "a question": async (page) => { await page.evaluate(() => { const branch = window.whole.truth("0:9101").branch; window.whole.ask({ is: "modal", row: 71, name: branch, chat: "0:9101" }); }); },
  "New project": async (page, wait) => { await page.keyboard.press("Meta+k"); await wait(400); await page.keyboard.type("New project"); await wait(400); await page.keyboard.press("Enter"); },
  "a menu": async (page) => { await page.locator('[data-view="chats"] [data-row="0:1"]').first().focus(); await page.keyboard.press("Shift+F10"); },
};
await part("2", {}, async (page, wait) => {
  for (const [name, show] of Object.entries(LAYERS)) {
    await page.locator(".w-pane[data-front] textarea").first().focus(); await show(page, wait); await wait(1000); const was = await now(page), faults = []; if (was.layers.length !== 1 || was.at === "nowhere") faults.push(["the layer itself", was]);
    for (const key of ["Comma", "k", "p", "n", "t", "j", "b", "s", "1", "Shift+i", "Shift+f", "Shift+e"]) {
      const told = await page.evaluate(() => [document.title, JSON.stringify(window.whole.get().typed ?? {}), window.whole.get().tabs.length].join()), under = await beneath(page); await page.keyboard.press(`Meta+${key}`); await wait(260); await page.keyboard.type("q"); await wait(60); if (await beneath(page) !== under) faults.push([key, "a letter went to a field under it"]); const then = await now(page);
      if (then.layers.join() !== was.layers.join() || then.at !== was.at) { faults.push([key, then.layers, then.at]); await page.evaluate(() => window.settings.put({ open: false })); await wait(250); if ((await now(page)).layers.join() !== was.layers.join()) break; }
      if (await page.evaluate(() => [document.title, JSON.stringify(window.whole.get().typed ?? {}), window.whole.get().tabs.length].join()) !== told) faults.push([key, "changed the window under it"]);
    }
    ok(faults.length === 0, `57.2 with ${name} open no quick key opens or changes anything`, faults);
    for (let n = 0; n < 4 && (await now(page)).layers.length; n += 1) { await page.keyboard.press("Escape"); await wait(500); } await page.evaluate(() => window.whole.set({ dialog: null, way: null, palette: false })); await wait(300);
  }
});
await part("3", { width: 1024, height: 700, query: "&frame=on&text=24" }, async (top, wait) => {
  // The size of the text is the size of a frame: the window is in it.
  let page; for (let n = 0; n < 40 && !page; n += 1) { for (const one of top.frames()) if (await one.evaluate(() => window.whole !== undefined && window.innerWidth > 0).catch(() => false)) page = one; await wait(200); }
  await wait(800); await page.evaluate(() => window.focus()); page.keyboard = top.keyboard; console.log("   the window is", await page.evaluate(() => `${innerWidth} by ${innerHeight}`));
  const rows = await page.evaluate(() => Array.from({ length: 146 }, (_, n) => n)), faults = []; let dialogs = 0, stops = 0; const until = Date.now() + 150000;
  const dialog = '[role="dialog"], [role="alertdialog"]', name = await page.evaluate(() => window.whole.truth("0:9101").branch);
  for (const is of [{ is: "start" }, { is: "workspace" }, { is: "repo" }, { is: "hand", id: "0:1" }, { is: "modal", row: 25, chat: "0:1" }, ...rows.filter((row) => row !== 25).map((row) => ({ is: "modal", row, name, chat: "0:1" }))]) {
    if (Date.now() > until) { ok(false, "57.3 every dialog was walked", `stopped at ${JSON.stringify(is)}`); break; }
    await page.evaluate((is) => { window.whole.set({ dialog: null, result: null }); window.whole.ask(is); }, is); try { await page.locator(dialog).last().waitFor({ timeout: 500 }); } catch { continue; }
    await wait(120); dialogs += 1; const seen = new Set();
    for (let n = 0; n < 24; n += 1) {
      await page.keyboard.press("Tab"); await wait(25);
      const at = await page.evaluate(() => { const on = document.activeElement, root = on.closest('[role="dialog"], [role="alertdialog"]'); if (!root) return null; const look = on.matches("input[type=radio], input[type=checkbox]") ? on.closest("label") ?? on : on; const box = look.getBoundingClientRect(), y = box.top + Math.min(box.height, 24) / 2, x = box.left + Math.min(box.width, 40) / 2, hit = document.elementFromPoint(x, y); const all = [...root.querySelectorAll("*")]; return { id: all.indexOf(on), seen: Boolean(hit && (look.contains(hit) || hit.contains(look) && hit !== root && !hit.matches("footer, header"))), says: `${on.tagName} ${(on.getAttribute("aria-label") ?? look.textContent ?? "").trim().slice(0, 40)}`, y: Math.round(box.top) }; });
      if (!at || seen.has(at.id)) break; seen.add(at.id); stops += 1; if (!at.seen) faults.push(`${is.row ?? is.is}: ${at.says} at ${at.y}`);
    }
  }
  ok(faults.length === 0, `57.3 what has the keyboard is in sight: ${stops} stops of ${dialogs} dialogs at 1024 with text 24`, [faults.length, ...faults.slice(0, 8)]);
});
console.log(bad.length ? `FAIL strata ${bad.length}` : "PASS strata");
