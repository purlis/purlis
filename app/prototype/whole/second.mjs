// PROTOTYPE (#10905), throwaway: never merged. Tries what only the second round (D) has, by
// pointer and by keyboard, and measures the panes at three widths.
//   node prototype/whole/second.mjs [part of a step's name …]
import { launch, openWindow, show } from "../shoot.mjs";

const wanted = process.argv.slice(2);
const browser = await launch("chromium");
let page;
let wrong = 0;
const check = (says, ok, more = "") => { if (!ok) wrong += 1; console.log(`${ok ? "  ok  " : "  NO  "} ${says}${ok && !more ? "" : ` (${more})`}`); };
const settle = (ms = 150) => page.waitForTimeout(ms);
const count = (css) => page.locator(css).count();
const boxOf = (css) => page.locator(css).first().boundingBox();
const at = async (css, by = [0.5, 0.5]) => { const r = await boxOf(css); return [r.x + r.width * by[0], r.y + r.height * by[1]]; };
const point = async (x, y) => { await page.mouse.move(x - 2, y - 1); await page.mouse.move(x, y); };
const tips = () => page.evaluate(() => [...document.querySelectorAll('[data-scope="tooltip"][data-part="root"]')].map((one) => one.innerText.split("\n")[0]));
const focus = () => page.evaluate(() => { const on = document.activeElement; return `${on?.getAttribute("role") ?? on?.tagName} ${on?.getAttribute("aria-label") ?? on?.textContent?.slice(0, 40)}`; });
const panes = () => page.evaluate(() => [...document.querySelectorAll(".w-pane")].map((one) => { const r = one.getBoundingClientRect(); const pre = one.querySelector("pre").getBoundingClientRect(); const probe = document.createElement("span"); probe.textContent = "0".repeat(100); probe.style.cssText = "font:13px var(--font-mono);position:absolute;visibility:hidden"; document.body.append(probe); const ch = probe.getBoundingClientRect().width / 100; probe.remove(); return { front: one.hasAttribute("data-front"), columns: Math.floor(pre.width / ch), rows: Math.round(one.querySelector(".w-term").clientHeight / 17), x: Math.round(r.x), width: Math.round(r.width) }; }));

const steps = {
  async "tooltips go at once, and the next comes at once"() {
    await point(700, 600);
    await point(...await at('button[aria-label="Explorer"]'));
    await settle(750);
    check("a tooltip after a rest", (await tips())[0] === "Explorer", String(await tips()));
    const [x, y] = await at('button[aria-label="Search"]');
    await page.mouse.move(x, y);
    await settle(40);
    check("the next in the row 40 ms later, alone", String(await tips()) === "Search", String(await tips()));
    await page.mouse.move(700, 600);
    await settle(40);
    check("gone 40 ms after the pointer left", (await tips()).length === 0, String(await tips()));
    for (const [css, says] of [['button[aria-label="Repos"]', "in a bar"], [".w-pane[data-front] [aria-label='Split below']", "under a pane's button"], [".w-hand", "under the hand"]]) {
      await page.mouse.move(700, 600);
      await settle(600);
      await point(...await at(css));
      await settle(800);
      const from = await boxOf(css);
      const to = await boxOf('[data-scope="tooltip"][data-part="root"]').catch(() => null);
      if (to === null) { check(`a tooltip ${says}`, false); continue; }
      const below = to.y >= from.y + from.height - 1;
      const [sx, sy] = [from.x + from.width / 2, from.y + from.height / 2];
      const [ex, ey] = below ? [sx, to.y + 6] : [to.x + 8, sy];
      for (let n = 1; n <= 30; n += 1) { await page.mouse.move(sx + ((ex - sx) * n) / 30, sy + ((ey - sy) * n) / 30); await page.waitForTimeout(12); }
      await settle(120);
      check(`the pointer can go onto it ${says}`, (await tips()).length === 1);
      check(`it stands across the row, not along it ${says}`, below || css.includes("Repos"));
    }
  },
  async "the card, by pointer and by keyboard"() {
    await point(...await at("[data-row] >> nth=3"));
    await settle(700);
    const words = async () => (await count(".w-card")) ? (await page.locator(".w-card").innerText()).replace(/\s+/g, " ") : "";
    check("a card with harness, context and where it came from", /Harness .+ Context \d+% left From List the call sites/.test(await words()), await words());
    const row = await boxOf("[data-row] >> nth=3");
    const card = await boxOf(".w-card");
    check("it covers no row", card.x >= row.x + row.width);
    for (let x = row.x + row.width / 2; x < card.x + 30; x += 6) await page.mouse.move(x, row.y + 14);
    await settle();
    check("the pointer can go onto it", (await count(".w-card")) === 1);
    await page.mouse.move(700, 700);
    await settle(40);
    check("and it goes at once", (await count(".w-card")) === 0);
    await page.locator("[data-row] >> nth=1").focus();
    await page.keyboard.press("ArrowDown");
    await settle(700);
    check("the keyboard brings it", (await words()).includes("List the call sites"), await words());
    check("a screen reader is told", (await page.evaluate(() => document.activeElement.getAttribute("aria-describedby") ?? "")).includes("w-card"));
    await page.keyboard.press("Escape");
    await settle(40);
    check("Escape takes it away, and the keyboard stays", (await count(".w-card")) === 0 && (await focus()).startsWith("row"), await focus());
    await page.locator('[role="tab"][aria-selected="true"]').focus();
    await page.keyboard.press("ArrowRight");
    await settle(750);
    check("on a tab too", (await count(".w-card")) === 1);
  },
  async "a pane's buttons, and nothing moves"() {
    const all = () => page.evaluate(() => [...document.querySelectorAll(".w-pane *, .w-tabs *, .w-side *")].filter((one) => !one.closest(".calm-more")).map((one) => { const r = one.getBoundingClientRect(); return `${r.x},${r.y},${r.width}`; }).join("|"));
    await page.mouse.move(700, 890);
    await settle(200);
    const before = await all();
    const other = ".w-pane:not([data-front])";
    const seen = () => page.locator(`${other} .w-pane-buttons`).first().evaluate((one) => getComputedStyle(one).opacity);
    check("the others' buttons are away at rest", (await seen()) === "0");
    await point(...await at(other));
    await settle(250);
    check("and there on hover", (await seen()) === "1");
    check("nothing has moved", (await all()) === before);
    const was = await count(".w-pane");
    await page.locator(`${other} [aria-label="Close the pane"]`).first().click();
    await settle();
    check("one press closes another pane", (await count(".w-pane")) === was - 1);
    await page.locator(".w-result button").click();
    await settle();
    check("Undo brings it back", (await count(".w-pane")) === was);
    check("the pane in front stayed", (await page.locator(".w-pane[data-front]").getAttribute("aria-label")).startsWith("Make the basket"));
    await page.locator('.w-pane[data-front] [aria-label="Stop"]').focus();
    check("Stop is reached by keyboard", (await focus()) === "BUTTON Stop", await focus());
    await page.keyboard.press("Enter");
    await settle();
    check("Stop stops", (await page.locator(".w-pane[data-front]").getAttribute("aria-label")).endsWith("idle"));
  },
  async "the bell"() {
    await page.locator('[aria-label$="to know"]').press("Enter");
    await settle(200);
    check("it opens, with the keyboard in it", (await focus()).includes("Got it"), await focus());
    await page.keyboard.press("Enter");
    await settle();
    check("Got it empties it, and it goes", (await count('[aria-label$="to know"]')) === 0);
  },
  async "the refused save"() {
    const says = await page.locator(".w-hand").getAttribute("aria-label");
    check("the hand says it, and names the workspaces", says.includes("could not be saved") && says.includes("search-rewrite"), says);
    await page.locator(".w-unsaved").click();
    await settle(250);
    check("its ask is open, with the keyboard on Save again", (await focus()).includes("Save again"), await focus());
    await page.keyboard.press("Enter");
    await settle(500);
    check("the button shows its work", (await count('.w-ask [data-pending], .w-ask [aria-disabled="true"]')) > 0);
    await settle(1500);
    check("then it is saved, and one less waits", (await page.locator(".w-saved").innerText()) === "Saved" && (await page.locator(".w-hand").innerText()).trim() === "30", await page.locator(".w-hand").innerText());
  },
  async "command K: tile, projects, pin, clear finished"() {
    const run = async (words) => { await page.keyboard.press("Meta+k"); await settle(); await page.keyboard.type(words); await settle(80); await page.keyboard.press("Enter"); await settle(250); };
    await run("clear finished");
    check("Finished is gone from Chats", (await count('[data-row="finished"]')) === 0);
    await page.locator(".w-result button").click();
    await settle();
    await page.locator('[data-row="finished"]').hover();
    await page.locator('[data-row="finished"] .calm-more button').click();
    await settle(200);
    check("Clear finished is in its own row's menu, alone", (await page.locator('[role="menuitem"]').allInnerTexts()).join() === "Clear finished", (await page.locator('[role="menuitem"]').allInnerTexts()).join());
    await page.keyboard.press("Escape");
    await settle(250);
    await run("hide the projects");
    check("the projects are away", (await count(".w-project-tile")) === 0 && (await count('button[aria-label="Explorer"]')) === 1);
    await run("show the projects");
    check("and back", (await count(".w-project-tile")) > 0);
    check("a pinned tab has its pin, and no close", (await count(".w-tab .w-pin")) === 1);
    await run("pin this tab");
    check("another is pinned", (await count(".w-tab .w-pin")) === 2);
    await run("tile all");
    const all = await panes();
    check("every open chat side by side", all.length + (await count(".w-fold-one")) === 7, `${all.length} panes, ${await count(".w-fold-one")} icons`);
    check("each has its 40 columns", all.every((one) => one.columns >= 40), all.map((one) => one.columns).join());
  },
  async "widths"() {
    for (const [width, height, least] of [[1440, 900, 40], [1280, 800, 40], [1024, 768, 60]]) {
      await page.setViewportSize({ width, height });
      await show(page, { v: "d" });
      const all = await panes();
      const spilled = await page.evaluate(() => [...document.querySelectorAll(".w-window button, .w-window [data-scope=button]")].filter((one) => { const r = one.getBoundingClientRect(); return r.width > 0 && (r.right > innerWidth + 1 || r.left < -1); }).length);
      check(`${width}: front has ${least} columns or more`, all.find((one) => one.front).columns >= least, all.map((one) => `${one.front ? "front " : ""}${one.columns} x ${one.rows}`).join(", "));
      check(`${width}: nothing spills`, spilled === 0);
    }
    check("1024: the others are icons", (await count(".w-fold-one")) === 2);
    await page.locator(".w-fold-one").first().press("Enter");
    await settle(200);
    check("an icon brings its pane to the front, with the keyboard", (await focus()).includes("Terminal of Write the failing"), await focus());
    check("and it too has 60 columns", (await panes()).find((one) => one.front).columns >= 60, (await panes()).map((one) => one.columns).join());
    await page.setViewportSize({ width: 1440, height: 900 });
    await settle(200);
    check("wide again, all three come back", (await count(".w-pane")) === 3);
  },
  async "reduced motion"() {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.evaluate(() => [...document.querySelectorAll(".proto-bar button")].find((one) => one.textContent === "An ask arrives")?.click());
    await settle(60);
    const moving = await page.evaluate(() => document.getAnimations().filter((one) => one.playState === "running" && (one.effect?.getComputedTiming().duration ?? 0) > 1).map((one) => one.animationName ?? one.transitionProperty ?? "script"));
    check("nothing moves when an ask arrives", moving.length === 0, moving.join());
    check("but it is there", (await count(".w-peek")) === 1);
    await page.emulateMedia({ reducedMotion: "no-preference" });
  },
};
try {
  for (const [name, step] of Object.entries(steps)) {
    if (wanted.length && !wanted.some((one) => name.includes(one))) continue;
    const query = { v: "d", bar: name === "reduced motion" ? "on" : "off" };
    if (page === undefined) page = await openWindow(browser, query);
    else await show(page, query);
    console.log(` ${name}`);
    try { await step(); } catch (error) { check(name, false, String(error).split("\n")[0]); }
    if (page.troubles.length) check("no error in the console", false, page.troubles[0]);
  }
} finally {
  await browser.close().catch(() => undefined);
}
console.log(wrong ? `${wrong} did not answer` : "all answered");
