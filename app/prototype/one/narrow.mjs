// PROTOTYPE (#10909), throwaway: never merged. frame.md's five faults and 162's M3 and M4, in a narrow and in a low window.
import { open } from "./look.mjs";
let bad = 0; const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more)); };
const { browser, page, errors } = await open({ query: "?waiting=0", width: 720, height: 450 }); page.setDefaultTimeout(5000);
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what), key = async (one) => { await page.keyboard.press(one); await wait(500); };
const sides = () => run(() => ({ shut: window.whole.get().shut, on: document.activeElement?.closest("[data-view]")?.dataset.view ?? document.activeElement?.closest(".w-pane")?.className ?? document.activeElement?.tagName, what: document.activeElement?.ariaLabel ?? "", drawn: [...document.querySelectorAll(".w-side")].map((one) => one.dataset.side) }));
await key("Meta+Shift+c"); let now = await sides(); check("720: Chats lie over the work, keyboard inside", now.drawn.join() === "left" && now.on === "chats", now);
await key("Meta+Shift+i"); now = await sides(); check("720: Asks take their place in one press", now.drawn.join() === "right" && now.on === "asks", now);
await key("Meta+Shift+c"); now = await sides(); check("720: and Chats again", now.drawn.join() === "left" && now.on === "chats", now);
await page.locator('.w-bar[aria-label="Right views"] button').first().click(); await wait(500); now = await sides(); check("720: by a press on the icon too", now.drawn.join() === "right", now);
await key("Alt+Meta+b"); await key("Alt+Meta+b"); await key("Meta+b"); await key("Meta+b"); now = await sides(); check("720: the keyboard is never on nothing", now.on !== "BODY", now);
await page.setViewportSize({ width: 360, height: 300 }); await wait(500); await key("Meta+Shift+i"); await wait(500);
check("360 by 300: a side takes the work's whole width", await run(() => { const one = document.querySelector(".w-side")?.getBoundingClientRect(); return one !== undefined && one.width >= innerWidth - 100; }), await sides());
// Narrowing never brings a side back; growing does.
await page.setViewportSize({ width: 1440, height: 900 }); await wait(400); await run(() => window.whole.set({ shut: { left: false, right: false } })); await wait(400);
const seen = []; for (const width of [1440, 1200, 1100, 1024, 900, 850, 800, 760, 720]) { await page.setViewportSize({ width, height: 900 }); await wait(250); const { drawn } = await sides(); seen.push([width, drawn.length, await run(() => Math.round(document.querySelector(".w-work").getBoundingClientRect().width))]); }
console.log("    ", JSON.stringify(seen)); check("narrower: no side comes back", seen.every((one, at) => at === 0 || one[1] <= seen[at - 1][1]), seen); check("both stand at 1200, one at 1024, none at 800", seen[1][1] === 2 && seen[3][1] === 1 && seen[6][1] === 0, seen);
await page.setViewportSize({ width: 1440, height: 900 }); await wait(400); now = await sides(); check("wide again, both are back", now.drawn.length === 2, now);
await key("Control+Shift+g"); now = await sides(); check("the key of Repos lands on a row", now.on === "repos" && await run(() => document.activeElement.getAttribute("role") === "row"), now);
await key("Meta+b"); now = await sides(); check("cmd B from there: the keyboard is in the work", /w-pane/.test(now.on), now); await key("Meta+b");
await key("Meta+j"); await key("Meta+j"); now = await sides(); check("cmd J back: on a row, not on More", !/^More/.test(now.what) && now.on !== "BODY", now);
await run(() => window.one.openSettings("project.general")); await wait(500); const before = (await sides()).shut; await key("Meta+b"); await key("Alt+Meta+b"); await key("Meta+j"); check("behind Settings nothing folds", JSON.stringify((await sides()).shut) === JSON.stringify(before)); await key("Escape");
// Every view keeps its place.
await page.setViewportSize({ width: 1440, height: 700 }); await wait(400); const asks = () => run(() => document.querySelector('[data-view="asks"] .n-asks')?.scrollTop);
await run(() => { for (let n = 0; n < 8; n += 1) window.notices.add(window.notices.make("question", "0:1")); }); await wait(500); await run(() => { document.querySelector('[data-view="asks"] .n-asks').scrollTop = 150; }); check("the list is long enough to try it", (await asks()) === 150, await asks()); await wait(200); await page.locator('.w-window button[aria-label^="Log"]').first().click(); await wait(400); await page.locator('.w-window button[aria-label^="Asks"]').first().click(); await wait(400);
check("Asks keep their place", Math.abs((await asks()) - 150) < 3, await asks());
await key("Meta+2"); await key("Meta+1"); check("and over another workspace", Math.abs((await asks()) - 150) < 3, await asks());
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
