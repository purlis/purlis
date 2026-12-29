// PROTOTYPE (#10905), throwaway: never merged. Presses through A, B and C and says what answered.
//   node prototype/whole/press.mjs [a|b|c …]
import { launch, openWindow, show } from "../shoot.mjs";

const versions = process.argv.slice(2).length ? process.argv.slice(2) : ["a", "b", "c"];
const browser = await launch("chromium");
let page;
let wrong = 0;
const check = (says, ok, more = "") => { if (!ok) wrong += 1; console.log(`${ok ? "  ok  " : "  NO  "} ${says}${ok ? "" : ` ${more}`}`); };
const count = (css) => page.locator(css).count();
const focus = () => page.evaluate(() => { const on = document.activeElement; return `${on?.getAttribute("role") ?? on?.tagName} ${on?.getAttribute("aria-label") ?? on?.textContent?.slice(0, 40)}`; });
// In D a pane with no room for its columns is an icon: it is still there, and a handle stops at that least.
const PANES = ".w-pane, .w-fold-one";
const leastWidth = () => page.evaluate(() => Math.min(...[...document.querySelectorAll(".w-pane")].map((one) => one.getBoundingClientRect().width)));
const settle = (ms = 120) => page.waitForTimeout(ms);
const press = async (css) => { await page.locator(css).first().click({ timeout: 4000 }); await settle(); };
const steps = {
  async "a chat opens from the tree"() {
    const tabs = await count('.w-tab');
    await page.locator('[aria-label="Navigation"] [role="row"]').filter({ hasText: "Fix the rounding" }).first().click(); await settle();
    check("Fix the rounding is in front", (await page.locator(".w-tab[data-on]").innerText()).includes("Fix the rounding"), String(tabs));
  },
  async "arrows, folding and Enter in the tree"() {
    await page.locator('[aria-label="Navigation"] [role="row"]').first().click(); await settle();
    const rows = await count('[aria-label="Navigation"] [role="row"]');
    await page.keyboard.press("ArrowLeft"); await settle();
    check("ArrowLeft folds", (await count('[aria-label="Navigation"] [role="row"]')) < rows);
    await page.keyboard.press("ArrowRight"); await settle();
    check("ArrowRight unfolds", (await count('[aria-label="Navigation"] [role="row"]')) === rows);
    await page.keyboard.press("ArrowDown"); await page.keyboard.press("Enter"); await settle();
    check("Enter opens the next", (await page.locator(".w-pane[data-front] .w-pane-name, .w-tab[data-on]").first().innerText()).includes("Write the failing"));
    await page.keyboard.press("Shift+F10"); await settle(250);
    check("Shift F10 opens a menu", (await count('[role="menu"]')) > 0);
    await page.keyboard.press("Escape"); await settle(250);
    check("focus is back on the row", (await focus()).startsWith("row"), await focus());
  },
  async "splitting and typing"() {
    const panes = await count(PANES);
    await press('[aria-label="Split to the right"]');
    // In D a split that would hide a pane is refused, and the other way offered.
    if (await count(".w-refused")) { check("no room: it offers the other way", (await focus()).includes("Split below"), await focus()); await page.keyboard.press("Enter"); await settle(400); }
    check("one pane more", (await count(PANES)) === panes + 1);
    await settle(300); check("its terminal has the keyboard", (await focus()).includes("Terminal of New chat"), await focus());
    await page.keyboard.type("Tidy the basket"); await page.keyboard.press("Enter"); await settle();
    check("the chat takes its name", (await page.locator(".w-pane[data-front]").getAttribute("aria-label")).includes("Tidy the basket"));
    const handle = page.locator('.w-handle[data-at="panes"][data-dir="row"]').first();
    await handle.focus();
    let before = await handle.getAttribute("aria-valuenow");
    await page.keyboard.press("ArrowLeft"); await settle();
    check("a handle moves with the arrows", (await handle.getAttribute("aria-valuenow")) !== before);
    before = Number(await handle.getAttribute("aria-valuenow"));
    const at = await handle.boundingBox();
    await page.mouse.move(at.x + 3, at.y + 300); await page.mouse.down();
    for (let by = 1; by <= 6; by += 1) await page.mouse.move(at.x + 3 + by * 15, at.y + 300);
    await page.mouse.up(); await settle();
    const moved = (await handle.boundingBox()).x - at.x;
    check("a drag follows the pointer, to the least a pane may have", Math.abs(moved - 90) < 12 || (moved > 10 && (await leastWidth()) < 348), `90 asked, ${moved} got`);
    await page.locator(".w-pane[data-front]").hover();
    await press('.w-pane[data-front] [aria-label="Close the pane"], .w-tabs [aria-label="Close the pane"]');
    check("closing says so", (await page.locator(".w-result").innerText()).includes("closed"));
    await press(".w-result button");
    check("Undo brings it back", (await count(PANES)) === panes + 1);
  },
  async "views, lower third, F6"() {
    await press('button[aria-label="Search"]');
    check("Search opens in its column", (await count('[aria-label="Navigation"] .w-view')) >= 1);
    await press('button[aria-label="Search"]');
    await press('button[aria-label="Chats"]');
    const low = await count('[aria-label="Navigation"] :is(.w-lower, .w-shelf[data-open])');
    await page.locator('[aria-label="Navigation"] input, [aria-label="Navigation"] button').first().focus();
    await page.keyboard.press("Meta+j"); await settle();
    check("Command J changes the lower third", (await count('[aria-label="Navigation"] :is(.w-lower, .w-shelf[data-open])')) !== low);
    await page.keyboard.press("Meta+j"); await settle();
    check("and changes it back", (await count('[aria-label="Navigation"] :is(.w-lower, .w-shelf[data-open])')) === low);
    const been = new Set();
    for (let at = 0; at < 5; at += 1) { await page.keyboard.press("F6"); await settle(60); been.add(await focus()); }
    check("F6 goes round", been.size >= 3, [...been].join(" | "));
  },
  async "asks"() {
    await page.keyboard.press("Meta+Shift+i"); await settle(400);
    check("the keyboard is in the ask", (await page.evaluate(() => !!document.activeElement?.closest(".w-ask"))), await focus());
    const n = await page.locator(".w-hand").getAttribute("aria-label");
    await press(".w-ask >> text=Deny");
    check("answering takes one away", (await page.locator(".w-hand").getAttribute("aria-label")) !== n);
  },
  async "an ask arrives, and the peek"(v) {
    await show(page, { scene: "busy", theme: "dark", v, bar: "on" });
    await page.evaluate(() => [...document.querySelectorAll(".proto-bar button")].find((one) => one.textContent === "An ask arrives")?.click()); await settle(250);
    const has = await count(".w-peek");
    check("a floating line in the pane", has === 1);
    await press(".w-peek >> text=Answer");
    check("it opens into the answer", (await count(".w-peek .w-ask")) === 1);
    await page.keyboard.press("Escape"); await settle();
    check("Escape folds it away", (await count(".w-peek")) === 0);
  },
  async "command K"() {
    await page.keyboard.press("Meta+k"); await settle();
    await page.keyboard.type("nightly"); await settle(); await page.keyboard.press("Enter"); await settle();
    check("opens a chat by name", (await page.locator(".w-tab[data-on]").innerText()).includes("Nightly"));
  },
  async "projects and workspaces"() {
    await press(".w-project-tile .w-tile >> nth=1");
    check("another project comes to the front", (await page.locator(".w-project").innerText()) === "tidepool");
    await press(".w-project-tile .w-tile >> nth=0");
    await press(".w-ws >> nth=1");
    check("another workspace", (await page.locator(".w-ws[aria-current]").innerText()).includes("search-rewrite"));
  },
  async "nothing spills"() {
    const spilled = await page.evaluate(() => [...document.querySelectorAll(".w-window button, .w-window [data-scope=button]")].filter((one) => { const box = one.getBoundingClientRect(); return box.width > 0 && (box.right > innerWidth + 1 || box.left < -1); }).length);
    check("no control outside the window", spilled === 0, String(spilled));
  },
};
try {
  for (const v of versions) {
    console.log(`\n${v}`);
    for (const [name, step] of Object.entries(steps)) {
      if (page === undefined) page = await openWindow(browser, { scene: "busy", theme: "dark", v }); else await show(page, { scene: "busy", theme: "dark", v });
      console.log(` ${name}`);
      try { await step(v); } catch (error) { check(name, false, String(error).split("\n")[0]); }
      if (page.troubles.length) check("no error in the console", false, page.troubles[0]);
    }
  }
} finally { await browser.close().catch(() => undefined); }
console.log(wrong ? `${wrong} did not answer` : "all answered");
