// PROTOTYPE (#10909), throwaway: never merged. Each dialog from its real place in the window, by pointer and by key: the menu, the
// row, the button of Settings or the notice (154). It opens the place, finds the words there, presses, and looks what came.
// `node one/places.mjs pointer|key [part]`; parts: menus, settings, events. Without one, all three.
import { open } from "./look.mjs";
const [how = "pointer", part = "all", only = ""] = process.argv.slice(2);
const { browser, page, errors } = await open({ query: "?theme=dark&waiting=0", width: 1440, height: 900, scale: 1 });
page.setDefaultTimeout(5000);
const run = (what, more) => page.evaluate(what, more), wait = (ms) => page.waitForTimeout(ms);
const tables = await run(() => { const { WAYS, IN_SETTINGS, EVENTS, NEXT } = window.ways; return { WAYS, IN_SETTINGS, EVENTS, NEXT }; });
const met = new Set(), missed = new Map();
/** What the window shows, as one line: a press that changes nothing did nothing. */
const now = () => run(() => { const s = window.whole.get(); return JSON.stringify([s.dialog, s.palette, s.among, s.front, s.tabs.length, s.result?.at, s.way, s.hidden.length, s.it, notices.q().asks.length, document.querySelectorAll('[role="dialog"], [role="alertdialog"], .hm-typed, .w-dialog').length, document.querySelector(".sf-page h1")?.textContent, document.querySelector(".sf-settings")?.innerText.length]); });
const dialogRow = () => run(() => { const d = window.whole.get().dialog; return d?.is === "modal" ? d.row : null; });
const clean = async () => {
  for (let n = 0; n < 4 && await run(() => window.whole.get().dialog !== null || window.whole.get().palette || document.querySelector('[role="menu"], .hm-typed') !== null); n += 1) { await page.keyboard.press("Escape"); await wait(200); }
  await run(() => window.whole.set({ dialog: null, palette: false, way: null, among: null, hidden: [], result: null })); await wait(120);
};
const press = async (what) => { if (how === "key") { await what.focus(); await page.keyboard.press("Enter"); } else await what.click(); await wait(250); };
const items = () => page.locator('[role="menu"] [role="menuitem"]');
const item = async (words) => { const all = items(), n = await all.count(); for (let at = n - 1; at >= 0; at -= 1) { const one = all.nth(at); if ((await one.innerText().catch(() => "")).split("\n")[0].trim() === words) return one; } return null; };
/** Chooses the words in the open menu, in a group's own menu too. */
async function choose(words, under) {
  if (how === "key") {
    const walk = async (is) => { for (let n = 0; n < 40; n += 1) { const at = await run(() => document.activeElement?.innerText?.split("\n")[0].trim() ?? ""); if (is(at)) return true; await page.keyboard.press("ArrowDown"); await wait(25); } return false; };
    if (under) { if (!(await walk((one) => one.startsWith(under)))) return false; await page.keyboard.press("ArrowRight"); await wait(250); }
    if (!(await walk((one) => one === words))) return false;
    await page.keyboard.press("Enter"); return true;
  }
  if (under) { const group = items().filter({ hasText: under }).first(); if ((await group.count()) === 0) return false; await group.click(); await wait(300); }
  const one = await item(words);
  if (!one) return false;
  await one.click(); return true;
}
async function came(row, before, says) {
  for (let n = 0; n < 14; n += 1) { await wait(150); const at = await dialogRow(); if (at !== null) { if (at === row) { met.add(row); return true; } missed.set(row, `${says}: ${at} came`); return false; } if ((await now()) !== before) { met.add(row); return true; } }
  missed.set(row, `${says}: nothing came`); return false;
}
const attempt = async (row, says, what) => { try { await what(); } catch (error) { missed.set(row, `${says}: ${String(error.message).split("\n")[0].slice(0, 120)}`); } if (met.has(row)) missed.delete(row); };

if (part === "all" || part === "menus") {
  const ids = await run(() => { const s = window.whole.get(), mine = s.order.filter((id) => s.chats[id].project === s.project && s.chats[id].ws === s.ws[s.project]); return { top: mine.find((id) => s.chats[id].from === undefined), task: mine.find((id) => s.chats[id].from !== undefined) }; });
  const front = "front";
  const view = (top) => run((top) => { const s = window.whole.get(); window.whole.set({ left: { ...s.left, top }, shut: { ...s.shut, left: false } }); }, top);
  const more = (scope) => async () => page.locator(scope === front ? 'button[aria-label^="More for "]:not(.w-ws-menu *):not([aria-label="More for lantern"]):not([data-view] *)' : `${scope} button[aria-haspopup]`).filter({ visible: true });
  const rowOf = (view, id) => async () => page.locator(`[data-view="${view}"] [data-row="${id}"]`).first();
  /** Its place, how it is brought there, and what has the menu: a button, or a row that is pressed on the right. */
  const PLACES = {
    give: [() => run((id) => window.whole.open(id), ids.top), more(front), "Give it"], stop: [() => run((id) => window.whole.open(id), ids.top), more(front), "Stop"], task: [() => run((id) => window.whole.open(id), ids.task), more(front), "Its task"],
    tab: [() => run((id) => window.whole.open(id), ids.top), async () => page.locator(".w-tab[data-on]").first(), null, true],
    file: [() => view("explorer"), rowOf("explorer", "src/basket/price.ts"), null, true], busyFile: [() => view("explorer"), rowOf("explorer", "src/basket/keep.ts"), null, true],
    repo: [() => view("repos"), rowOf("repos", "design-kit"), null, true], branch: [() => view("repos"), rowOf("repos", "storefront/basket-survives-a-reload"), null, true],
    project: [async () => {}, async () => page.getByRole("button", { name: /^More for lantern/ }).first()], workspace: [async () => {}, async () => page.locator(".w-ws").filter({ hasText: "checkout-flow" }).first(), null, true],
    diff: [() => run(() => window.one.openPage("diff", "basket-survives-a-reload")), more(front)], saving: [() => run(() => window.one.openPage("saving", "all")), more(front)], report: [() => run(() => window.one.openPage("modal", "142")), more(front)],
    vault: [() => run(() => window.one.openPage("vault", "staging-databases")), more(front)], secret: [async () => { await run(() => { window.whole.set((s) => ({ it: { ...s.it, vault: "open" } })); window.one.openPage("vault", "staging-databases"); }); }, more(front)],
    persona: [() => run(() => window.one.openPage("persona", "reviewer")), more(front)], studio: [() => run(() => window.one.openPage("skills", "all")), more(front)], skill: [() => run(() => window.one.openPage("skills", "all")), more(front)],
    pool: [async () => { await run(() => window.one.openSettings("you.machine.pools")); await wait(500); await page.locator('.r2-pools [role="row"]').first().click(); await wait(300); }, async () => page.getByRole("button", { name: /^More for pool/ })],
  };
  for (const [place, [bring, at, under, right]] of Object.entries(PLACES)) {
    if (only && only !== place) continue;
    for (const [row, words] of tables.WAYS[place].flat()) await attempt(row, `${place}, ${words}`, async () => {
      await clean(); if (place !== "pool") await run(() => window.settings.put({ open: false })); await bring(); await wait(350);
      const all = await at(), n = right ? 1 : Math.min(8, await all.count());
      if (n === 0) { missed.set(row, `${place}, ${words}: its menu is not there`); return; }
      for (let k = 0; k < n; k += 1) {
        const it = right ? all : all.nth(k);
        if (right) { if (how === "key") { await it.evaluate((el) => (el.matches('button, [tabindex]') ? el : el.querySelector('button, [tabindex]')).focus()); await page.keyboard.press("Shift+F10"); } else await it.click({ button: "right" }); await page.locator('[role="menu"]').first().waitFor({ timeout: 2500 }).catch(() => {}); await wait(150); } else await press(it);
        const before = await now();
        if (await choose(words, under)) { await came(row, before, `${place}, ${words}`); return; }
        await page.keyboard.press("Escape"); await wait(120); await page.keyboard.press("Escape"); await wait(120);
      }
      missed.set(row, `${place}, ${words}: no menu there has these words`);
    });
  }
}
if (part === "all" || part === "settings") {
  for (const [id, rows] of Object.entries(tables.IN_SETTINGS)) for (const [row, name, says] of rows) await attempt(row, `${id}, ${says}`, async () => {
    await clean(); await run((id) => window.one.openSettings(id), id); await wait(450);
    // Of the buttons that say so, the one that stands nearest to that name.
    const it = page.locator(`[data-place="here"]`), before = await now();
    await run(([name, says]) => {
      document.querySelectorAll("[data-place]").forEach((one) => one.removeAttribute("data-place"));
      const all = [...document.querySelectorAll(".sf-settings button")].filter((one) => one.innerText.trim() === says || one.innerText.trim() === says.replace("…", ""));
      const near = all.map((one) => { let up = one, n = 0; while (up && !up.innerText.includes(name)) { up = up.parentElement; n += 1; } return [up ? n : 99, one]; }).sort((a, b) => a[0] - b[0])[0];
      if (near && near[0] < 99) near[1].dataset.place = "here";
    }, [name, says]);
    if ((await it.count()) === 0) { missed.set(row, `${id}, ${says}: no such button at ${name}`); return; }
    await press(it); await came(row, before, `${id}, ${says}`);
  });
}
if (part === "all" || part === "events") {
  await clean();
  await run(() => window.settings.put({ open: false }));
  for (const { row, says, act } of tables.EVENTS) await attempt(row, `event, ${says}`, async () => {
    await clean();
    await press(page.getByRole("button", { name: /^Try/ }).first()); await wait(300);
    let before = await now();
    const it = page.getByRole("button", { name: says, exact: true }).first();
    if ((await it.count()) === 0) { missed.set(row, `event, ${says}: not in Try`); return; }
    await press(it);
    await wait(400);
    if (act) { const button = page.locator(`[data-came="${row}"]`).getByRole("button", { name: act }).first(); if (act === "Fix") await wait(1800); before = await now(); await press(button); }
    await came(row, before, `event, ${says}`);
  });
}
console.log(`${how}, ${part}: ${met.size} came from their place: ${[...met].sort((a, b) => a - b).join(" ")}`);
for (const [row, why] of [...missed].sort((a, b) => a[0] - b[0])) console.log("BAD", row, why);
if (errors.length) console.log("BAD console", errors.join(" | ").slice(0, 600));
await browser.close();
