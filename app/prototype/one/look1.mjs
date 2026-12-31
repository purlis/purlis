// PROTOTYPE (#10909), throwaway: never merged. The pictures and the colours of the first look after build 107: `node one/look1.mjs`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
mkdirSync("shots/look1", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : more); };
for (const [theme, width, height] of [["dark", 1440, 900], ["light", 1440, 900], ["dark", 1024, 700]]) {
  const { browser, page, errors } = await open({ query: `?theme=${theme}&waiting=0`, width, height, scale: 2 });
  page.setDefaultTimeout(8000);
  const wait = (ms) => page.waitForTimeout(ms), run = (what, more) => page.evaluate(what, more);
  const shot = (name) => page.screenshot({ path: `shots/look1/${name}-${theme}-${width}.png` });
  await wait(500); await shot("window");
  check(`${theme} ${width}: Try is in the page`, await page.getByRole("button", { name: "Try", exact: true }).isVisible());
  // A chat whose program is gone, with words typed on it.
  await run(() => { window.whole.open("0:29"); window.whole.set((s) => ({ rest: { ...s.rest, "0:29": "ended" }, chats: { ...s.chats, "0:29": { ...s.chats["0:29"], state: "ended", doing: "Ended 12 min ago" } } })); });
  await wait(600); await page.locator('[data-pane="0:29"] .xterm-helper-textarea').first().focus(); await page.keyboard.type("Shorten the title as well"); await wait(400); await shot("resume-and-send");
  // Notices: the second lines whole or with dots.
  await run(() => { const s = window.whole.get(); window.whole.set({ right: { ...s.right, top: "notices" }, shut: { ...s.shut, right: false } }); }); await wait(500);
  if (width > 1100) check(`${theme}: no second line in Notices is cut without dots`, await run(() => [...document.querySelectorAll('[data-view="notices"] .w-row .w-second')].every((one) => { const box = one.closest(".w-row").getBoundingClientRect(), it = one.getBoundingClientRect(); return it.right <= box.right + 1 && one.clientHeight >= Math.min(32, one.scrollHeight) && it.bottom <= box.bottom; })));
  await shot("notices");
  // A form: the main button under the pointer, its lines and edges.
  await page.keyboard.press("Meta+n"); await wait(700);
  await page.keyboard.type("Add a dark mode switch");
  const main = page.getByRole("dialog").getByRole("button", { name: /^Start chat/ }).first();
  await main.hover(); await wait(400);
  const colours = await run(() => { const d = document.querySelector('[role="dialog"]'), b = [...d.querySelectorAll("button")].find((one) => /^Start chat/.test(one.innerText)), f = d.querySelector("input, textarea"); const of = (el, key) => getComputedStyle(el)[key]; return { over: of(b, "backgroundColor"), edge: getComputedStyle(d).getPropertyValue("--border-input").trim(), line: getComputedStyle(d).getPropertyValue("--border-subtle").trim(), field: f && of(f, "borderTopColor"), parent: f && of(f.parentElement, "borderTopColor") }; });
  console.log("   ", theme, JSON.stringify(colours));
  await shot("form"); await page.keyboard.press("Escape"); await wait(300);
  // The trust page.
  await run(() => window.whole.set({ way: "pick" })); await wait(300); await page.locator(".wi").getByRole("button", { name: /^lantern/ }).click(); await wait(500);
  check(`${theme} ${width}: the trust page opens at its top`, await run(() => document.querySelector(".wi-main").scrollTop === 0));
  check(`${theme} ${width}: its answers are in sight`, await page.locator(".wi-step > footer").getByRole("button", { name: "Open project" }).evaluate((one) => one.getBoundingClientRect().bottom < innerHeight && one.getBoundingClientRect().top > 0));
  await shot("trust");
  check(`${theme} ${width}: no error`, errors.length === 0, errors.join(" | ").slice(0, 400));
  await browser.close();
}
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
