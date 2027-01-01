// PROTOTYPE (#10909), throwaway: never merged. Every dialog by keys alone (attack 40), at 1024 by 700 and with text at 20: the keyboard is inside,
// Tab goes round, what scrolls is read to its end by keys, an early Return does nothing, Escape closes, a form's words are there again.
// node one/dialogs-keys.mjs [theme] [width]x[height]:[from]-[to] | menu
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", what = process.argv[3] ?? "1024x700:0-72", [, W, H, FROM, TO] = what.match(/(\d+)x(\d+):(\d+)-(\d+)/) ?? [];
let bad = 0;
const check = (says, ok, more) => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : (JSON.stringify(more) ?? "").slice(0, 400)); };
const D = '[role="dialog"],[role="alertdialog"]';
async function on(width, height, job) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width, height, scale: 1 }); page.setDefaultTimeout(5000);
  const wait = (ms) => page.waitForTimeout(ms); await wait(1000);
  try { await job(page, wait); } catch (error) { check(`runs at ${width}`, false, String(error).split("\n").slice(0, 2).join(" ")); }
  check(`no error at ${width}`, errors.length === 0, errors.slice(0, 2)); await browser.close();
}
const ends = (page) => page.evaluate((D) => { const d = [...document.querySelectorAll(D)].at(-1); return [...(d?.querySelectorAll("*") ?? [])].filter((e) => e.scrollHeight > e.clientHeight + 2 && !e.matches("textarea,input") && /auto|scroll/.test(getComputedStyle(e).overflowY)).map((e) => ({ end: e.scrollTop + e.clientHeight >= e.scrollHeight - 12, name: e.dataset.part ?? e.className })); }, D);
const all = async (page, wait) => {
  const fault = { outside: [], unread: [], escape: [], early: [], lost: [] }; let looked = 0, long = 0, forms = 0;
  for (let row = Number(FROM); row <= Number(TO); row += 1) {
    const up = async () => { await page.evaluate((row) => { try { window.whole.ask({ is: "modal", row }); } catch { /* none of that number */ } }, row); await wait(110); return page.evaluate((D) => { const d = [...document.querySelectorAll(D)].at(-1); if (!d) return null; const f = [...d.querySelectorAll('input:not([type=radio],[type=checkbox],[type=password]),textarea')].find((one) => !one.readOnly && !one.disabled); return { title: d.querySelector("h2")?.textContent ?? "", alert: d.getAttribute("role") === "alertdialog", field: Boolean(f), one: f?.tagName === "INPUT", inside: d.contains(document.activeElement) }; }, D); };
    const is = await up(); if (!is) continue; looked += 1;
    const name = `${row} ${is.title.slice(0, 32)}`, shut = async () => { for (let n = 0; n < 3 && await page.locator(D).count(); n += 1) { await page.keyboard.press("Escape"); await wait(90); } };
    if (!is.inside) fault.outside.push(name);
    if (is.field && !is.alert) {
      forms += 1;
      await page.evaluate((D) => { const d = [...document.querySelectorAll(D)].at(-1); const f = [...d.querySelectorAll('input:not([type=radio],[type=checkbox],[type=password]),textarea')].find((one) => !one.readOnly && !one.disabled); f.focus(); f.select(); }, D);
      await page.keyboard.type("words of mine"); if (is.one) { await page.keyboard.press("Enter"); await wait(60); if (!await page.locator(D).count()) fault.early.push(name); }
      await shut(); const again = await up(); if (!again) continue;
      if (again && !await page.evaluate((D) => [...[...document.querySelectorAll(D)].at(-1).querySelectorAll("input,textarea")].some((one) => one.value.includes("words of mine")), D)) fault.lost.push(name);
    }
    let boxes = await ends(page);
    if (boxes.length) { long += 1;
      await page.evaluate((D) => { const d = [...document.querySelectorAll(D)].at(-1); [...d.querySelectorAll("button:not([aria-haspopup])")].at(-1)?.focus(); }, D);
      for (let n = 0; n < 14 && !(boxes = await ends(page)).every((one) => one.end); n += 1) { await page.keyboard.press(n < 4 ? "PageDown" : "End"); await wait(70); }
      if (!boxes.every((one) => one.end)) fault.unread.push([name, boxes]);
    }
    for (let n = 0; n < 12; n += 1) await page.keyboard.press("Tab");
    if (await page.locator(D).count() && !await page.evaluate((D) => [...document.querySelectorAll(D)].at(-1).contains(document.activeElement), D)) fault.outside.push(name);
    await shut(); if (await page.locator(D).count()) { fault.escape.push(name); await page.evaluate(() => window.whole.set({ dialog: null })); await wait(80); }
  }
  check(`the list was walked: ${looked} dialogs, ${long} long, ${forms} forms`, looked > 20 && long > 0 && forms > 5, [looked, long, forms]);
  check("the keyboard is inside each and stays there", fault.outside.length === 0, fault.outside);
  check("each is read to its end by keys", fault.unread.length === 0, fault.unread);
  check("an early Return in a field does nothing", fault.early.length === 0, fault.early);
  check("Escape closes each", fault.escape.length === 0, fault.escape);
  check("a form's words are there again", fault.lost.length === 0, fault.lost);
};
if (W) await on(Number(W), Number(H), all);
else await on(1440, 900, async (page, wait) => {
  const at = () => page.evaluate((D) => ({ row: document.activeElement?.closest("[data-row]")?.dataset.row, item: document.activeElement?.getAttribute("role") === "menuitem", menus: document.querySelectorAll('[role="menu"]').length, dialogs: document.querySelectorAll(D).length }), D);
  await page.evaluate(() => document.querySelector('[data-view="chats"] [data-row="0:1"]').focus()); await wait(200);
  for (const act of ["Ask a persona…", "Hand to…", "Rename"]) {
    await page.keyboard.press("Shift+F10"); await wait(500); const first = await at(); check(`the menu has the keyboard before "${act}"`, first.item && first.menus === 1, first);
    for (let n = 0; n < 14 && await page.evaluate(() => document.activeElement?.textContent) !== act; n += 1) await page.keyboard.press("ArrowDown"); await page.keyboard.press("Enter"); await wait(700); await page.keyboard.press("Escape"); await wait(600);
    const back = await at(); check(`after "${act}" the keyboard is on the row`, back.row === "0:1" && !back.menus && !back.dialogs, back);
  }
  // A name typed by key gives the keyboard back to its row, never to a terminal.
  await page.keyboard.press("F2"); await wait(500); await page.keyboard.type("Another name"); await page.keyboard.press("Enter"); await wait(500); const named = await at(); check("after a rename the keyboard is on the row", named.row === "0:1", named);
  await page.evaluate(() => window.whole.ask({ is: "repo" })); await wait(700); const reached = []; for (let n = 0; n < 4; n += 1) { await page.keyboard.press("Tab"); reached.push(await page.evaluate(() => document.activeElement?.getAttribute("type") ?? document.activeElement?.getAttribute("role"))); }
  check("Tab reaches the repos", reached.includes("radio"), reached); await page.keyboard.press("Escape"); await wait(400);
  await page.evaluate(() => window.whole.set({ allWs: true })); await wait(500); for (let n = 0; n < 60 && await page.locator(".w-all-ws").count(); n += 1) await page.keyboard.press("Shift+Tab"); check("the list of workspaces goes when the keyboard leaves it", await page.locator(".w-all-ws").count() === 0);
  await page.evaluate(() => document.querySelector('[data-view="chats"] [data-row="0:1"]').focus()); await wait(200);
  await page.keyboard.press("Shift+F10"); await wait(500); await page.keyboard.press("Escape"); await wait(400); const end = await at(); check("Escape closes the menu, back on the row", end.menus === 0 && end.row === "0:1", end);
});
console.log(bad ? `FAIL ${bad}` : "PASS"); process.exit(bad ? 1 : 0);
