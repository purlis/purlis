// PROTOTYPE (#10909), throwaway: never merged. The modals that are no dialog (137): each from the page "Every modal" to its place,
// and the typed ones by real keys. `node one/homes-try.mjs [theme]`
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark";
const { browser, page, errors } = await open({ query: `?theme=${theme}`, scale: 2 });
page.setDefaultTimeout(15000);
mkdirSync("shots/homes", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : more); };
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what);
const shot = (name) => page.screenshot({ path: `shots/homes/${name}-${theme}.png` });
const tried = async (says) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try").getByRole("button", { name: says, exact: true }).click(); await wait(450); };
await wait(1200);
const go = async (row) => {
  await tried("Every modal");
  await run((row) => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === String(row)).click(), row);
  await page.getByRole("button", { name: "Show it where it belongs" }).click();
  await wait(900);
};
check("no A or B on the bar", await run(() => !/takes you there|shows it here/.test(document.querySelector(".one-bar").textContent)));
await page.keyboard.press("Meta+k"); await wait(400); await page.keyboard.type("Rename this chat"); await wait(300); await page.keyboard.press("Enter"); await wait(500); await page.keyboard.type("Another name"); await page.keyboard.press("Enter"); await wait(400);
check("⌘K renames the chat in front, and its files and first words stay", await run(() => { const one = document.querySelector(".w-pane[data-front]"), id = window.whole.get().tabs.find((tab) => tab.tree && document.querySelector(".w-tab[data-on]")) && one; return /Another name/.test(id.textContent) && /3 files/.test(id.textContent); }), await run(() => document.querySelector(".w-pane[data-front] .w-pane-head")?.textContent));
const said = () => run(() => window.whole.get().result?.says ?? "");
const wrong = [];
for (const row of [5, 7, 8, 21, 27, 45, 77, 82, 98, 117, 119, 130, 134, 135, 142]) {
  await go(row);
  const fault = await run((row) => { const s = window.whole.get(), one = document.querySelector('.pg[data-kind="modal"] .sh-page'); if (!one) return "no page"; if (!s.chats[`page:modal:${row}`]) return "another page"; return one.scrollWidth > one.clientWidth + 1 ? "too wide" : ""; }, row);
  if (fault) wrong.push(`${row}: ${fault}`);
  if ([5, 8, 98].includes(row)) await shot(`page-${row}`);
  if (row === 8 && !(await run(() => /Blockers/.test(document.querySelector(".sh-page h3 ~ *, .sh-page")?.textContent ?? "")))) wrong.push("8: no names over its lists");
  await run((row) => { const one = window.whole.get(); window.whole.set({ tabs: one.tabs.filter((tab) => tab.id !== `tab-page:modal:${row}`) }); }, row);
}
check("fifteen are pages in a tab", wrong.length === 0, wrong.join("; "));
for (const row of [31, 32, 60, 90, 30]) {
  await go(row);
  const field = await run(() => { const one = document.activeElement; return one?.closest(".w-palette") ? one.placeholder : ""; });
  if (row === 31) await shot("second-step");
  if (row === 30) await page.keyboard.type("LAN-12");
  await wait(100); await page.keyboard.press("Enter"); await wait(300);
  check(`${row} is the palette's second step`, field !== "" && (row === 90 || (await said()) !== ""), `${field} / ${await said()}`);
}
for (const row of [68, 72, 128, 129, 139]) { await go(row); check(`${row} is done at once, with Undo`, await run(() => window.whole.get().result?.undo !== undefined && [...document.querySelectorAll("button")].some((one) => one.textContent.trim() === "Undo")), await said()); }
await shot("undo");
for (const row of [52, 57, 62, 138, 144, 10]) { await go(row); check(`${row} is one line`, (await said()) !== ""); }
const typing = () => run(() => document.activeElement?.closest(".hm-typed") !== null && document.activeElement?.closest(".hm-typed") !== undefined);
await go(28); check("28 is typed in its row", await typing()); await shot("typed-row");
await page.keyboard.type("Basket after a reload"); await page.keyboard.press("Enter"); await wait(400);
check("28 the new name is in the row", await run(() => [...document.querySelectorAll('[data-view="chats"] .calm-line-1')].some((one) => one.textContent === "Basket after a reload")));
await go(29); check("29 is typed in its tab", await typing()); await shot("typed-tab"); await page.keyboard.press("Escape"); await wait(200); check("29 Escape leaves it", !(await typing()));
await go(49); check("49 is typed in its row", await typing()); await page.keyboard.press("Meta+a"); await page.keyboard.type("keep.ts"); await page.keyboard.press("Enter"); await wait(200); await shot("typed-refused");
check("49 a taken name is refused under it", await run(() => /already taken/.test(document.querySelector(".hm-typed [role=alert]")?.textContent ?? "")));
await page.keyboard.press("Escape"); await wait(300);
await go(48); check("48 a new row, typed in", await typing()); await page.keyboard.type("total.ts"); await page.keyboard.press("Enter"); await wait(500);
check("48 the file is in the tree", await run(() => [...document.querySelectorAll('[data-view="explorer"] .calm-line-1')].some((one) => one.textContent === "total.ts")));
for (const row of [23, 26]) { const n = await run(() => window.whole.get().asks.length); await go(row); check(`${row} is an ask`, (await run(() => window.whole.get().asks.length)) === n + 1); }
await go(6); check("6 is a row in Notices", await run(() => /pins purlis 1.4.0/.test(document.querySelector('[data-view="notices"]')?.textContent ?? ""))); await shot("notices");
await go(15); check("15 is the way in", await run(() => document.querySelector(".wi") !== null));
check("no error", errors.length === 0, errors.slice(0, 3).join(" | "));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
