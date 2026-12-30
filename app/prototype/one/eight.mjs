// PROTOTYPE (#10909), throwaway: never merged. Points 8 and 9 of 126, and 131. `node one/eight.mjs [theme]`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const OUT = new URL("../shots/eight/", import.meta.url).pathname; mkdirSync(OUT, { recursive: true });
const theme = process.argv[2] ?? "dark"; let bad = 0;
const check = (says, ok, saw = "") => { if (!ok) bad++; console.log(`${ok ? "ok " : "BAD"} ${says}${saw === "" ? "" : ` (${String(saw).slice(0, 380)})`}`); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, scale: 2 }); page.setDefaultTimeout(12_000);
const run = (what, ...more) => page.evaluate(what, ...more), wait = (ms) => page.waitForTimeout(ms);
const near = (name, x, y, width, height) => page.screenshot({ path: `${OUT}${name}-${theme}.png`, clip: { x, y, width, height } });
const chips = () => run(() => [...document.querySelectorAll(".w-ws-slot .w-ws")].map((one) => one.children[1].textContent + (one.dataset.dashed ? "*" : ""))), front = () => run(() => document.querySelector(".w-ws[aria-current]")?.children[1].textContent);
await page.mouse.move(700, 520); await wait(300); await near("8-bar", 0, 0, 900, 110);
const first = await chips(); check("8: four pinned", first.length === 4, first.join());
await page.keyboard.press("Meta+2"); await wait(300); check("8: ⌘2 goes to the second pin", (await front()) === first[1]);
await page.keyboard.press("Meta+Alt+KeyP"); await wait(250); check("8: ⌥⌘P opens all, the field has the keyboard", await run(() => document.activeElement.placeholder === "Find a workspace")); await near("8-all", 300, 0, 900, 460);
const last = await run(() => [...document.querySelectorAll(".w-all-go > span")].at(-1).textContent);
await page.keyboard.type(last.slice(0, 6)); await page.keyboard.press("Enter"); await wait(300);
check("8: Enter goes there, dashed and not pinned", (await front()) === last && (await chips()).includes(`${last}*`), (await chips()).join()); await page.mouse.move(700, 520); await wait(300); await near("8-dashed", 0, 0, 900, 50);
await page.locator(".w-ws[data-dashed]").click(); await wait(250); check("8: a press pins it", (await chips()).at(-1) === last, (await chips()).join());
await page.locator(".w-ws[aria-current]").click({ button: "right" }); await wait(300); const menu = await run(() => [...document.querySelectorAll('[role="menuitem"]')].map((one) => one.textContent)); check("8: a chip's menu", menu.includes("Unpin") && menu.includes("Move left"), menu.join()); await near("8-menu", 80, 0, 900, 260);
await page.locator('[role="menuitem"]', { hasText: "Unpin" }).click(); await wait(300); check("8: unpinned, dashed again", (await chips()).includes(`${last}*`));
await page.keyboard.press("Meta+1"); await wait(300);
await page.locator(".w-ws-all").click(); await wait(200); await page.keyboard.press("Escape"); await wait(200); check("8: Escape closes it", (await page.locator(".w-all-ws").count()) === 0);
// 9
const pick = (what) => run((is) => { const all = Object.values(window.whole.get().chats).filter((one) => one.project === 0 && one.state === "working"); const n = (one) => Number(one.id.split(":")[1]); const one = all.find((one) => (is === "cold" ? n(one) % 13 === 9 && n(one) % 11 !== 7 : is === "none" ? n(one) % 11 === 7 : is === "bad" ? one.context >= 80 && n(one) % 13 !== 9 && n(one) % 11 !== 7 : one.context < 50 && n(one) % 13 !== 9 && n(one) % 11 !== 7)); if (one) window.whole.open(one.id); return one && { full: one.context, name: one.name }; }, what);
for (const what of ["calm", "bad", "cold", "none"]) {
  const one = await pick(what); await page.mouse.move(700, 520); await wait(450);
  const ring = await run(() => { const on = document.querySelector(".w-strip .w-ring, .w-pane[data-front] .w-ring"); if (!on) return null; const mid = (el) => { const b = el.getBoundingClientRect(); return b.top + b.height / 2; }; const acts = document.querySelector(".w-pane-buttons").getBoundingClientRect(), b = on.getBoundingClientRect(); return { says: on.innerText.replace(/\s+/g, " "), tone: on.dataset.tone, svg: on.querySelector(".w-level").getBoundingClientRect().width, off: mid(on) - mid(document.querySelector(".w-pane-buttons button")), gap: acts.left - b.right, under: (() => { const more = document.querySelector(".w-strip .w-rest-tabs"), tab = document.querySelector(".w-tab[data-on]"); return more ? Math.round(more.getBoundingClientRect().left - tab.getBoundingClientRect().right) : 8; })(), clip: b.left < document.querySelector(".w-tab-acts").getBoundingClientRect().left - 0.5 }; });
  check(`9: ${what}`, !one || (what === "none" ? ring === null : ring && ring.svg === 20 && Math.abs(ring.off) < 0.6 && !ring.clip && ring.under >= 7), JSON.stringify([one, ring])); if (one) await near(`9-${what}`, 290, 36, 830, 64);
  if (what === "cold" && one) {
    const at = await page.locator(".w-strip .w-ring").boundingBox(); await page.mouse.move(at.x + 12, at.y + 12); await wait(800); check("9: a rest opens the card", (await page.locator(".w-card").count()) === 1); await near("9-card", 620, 36, 540, 500);
    const over = await run(() => { const b = document.querySelector(".w-card").getBoundingClientRect(); return b.left < 0 || b.right > innerWidth || b.bottom > innerHeight; }); check("9: whole in the window", !over);
    await page.mouse.move(600, 600); await wait(500); check("9: gone with the pointer", (await page.locator(".w-card").count()) === 0);
    await page.mouse.move(at.x + 12, at.y + 12); await page.mouse.down(); await page.mouse.up(); await wait(100); await page.mouse.move(600, 600); await wait(500); check("9: a press keeps it", (await page.locator(".w-card").count()) === 1); await page.keyboard.press("Escape"); await wait(150); check("9: Escape closes it", (await page.locator(".w-card").count()) === 0);
  }
}
await pick("calm"); await wait(200); await page.getByRole("button", { name: "Split to the right" }).first().click(); await wait(700); await page.locator('[role="menuitem"]').first().click(); await wait(900);
check("9: in each pane's head", await run(() => document.querySelectorAll(".w-pane-head .w-ring").length > 0)); await near("9-split", 290, 36, 830, 120);
await page.locator(".w-project-now").click(); await wait(400); await page.mouse.move(700, 520); await wait(200); await near("a-hands", 0, 36, 160, 220); const mid = await run(() => [...document.querySelectorAll(".w-project-now:has(> b)")].map((one) => { const w = one.querySelector(".w-own").getBoundingClientRect(), h = one.querySelector("b").getBoundingClientRect(); const over = Math.max(0, w.right - h.left) * Math.max(0, w.bottom - h.top); return [getComputedStyle(one.querySelector(".w-own")).paddingBottom, Math.round(over / (w.width * w.height) * 100), h.right <= one.closest(".w-project-group").getBoundingClientRect().right]; })); check("131a: the letter in the middle, the hand on the corner", mid.every(([p, o, whole]) => p === "0px" && o < 20 && whole), JSON.stringify(mid)); await page.keyboard.press("Escape"); await page.mouse.click(700, 520); await wait(300);
await run(() => window.whole.set({ project: 0 })); await page.setViewportSize({ width: 1024, height: 700 }); await wait(600); await page.screenshot({ path: `${OUT}all-1024-${theme}.png` });
check("no error", errors.length === 0, errors.join());
await page.goto(page.url().replace(/\?.*/, `?bar=off&theme=${theme}&way=trust`)); await wait(900); await page.screenshot({ path: `${OUT}trust-${theme}.png` });
await browser.close(); console.log(bad ? `${bad} not as it should be` : "PASS");
