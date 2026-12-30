// PROTOTYPE (#10909), throwaway. Presses through the joints of the one page: what no script of the three covers.
import { open } from "./look.mjs";
let wrong = 0;
const check = (says, ok, more = "") => { if (!ok) wrong += 1; console.log(`${ok ? "  ok  " : "  NO  "} ${says}${ok ? "" : ` (${more})`}`); };
const { browser, page, errors } = await open();
const wait = (ms) => page.waitForTimeout(ms);
const run = (f, arg) => page.evaluate(f, arg);
const box = (css) => page.locator(css).first().boundingBox();
const button = (name, exact = true) => page.getByRole("button", { name, exact });
const settings = () => page.locator(".sf-settings").count();
const steps = {
  async "one line through the rail and the lower part"() {
    for (const side of ["left", "right"]) {
      const tops = () => run((side) => {
        const rail = document.querySelector(side === "left" ? ".w-joined:not([aria-label='Right views'])" : "[aria-label='Right views']");
        const column = document.querySelector(side === "left" ? '[aria-label="Navigation"]' : '[aria-label="Attention"]');
        const y = (el) => Math.round(el?.getBoundingClientRect().top * 10) / 10;
        return [y(rail.querySelector('.w-low-edge')), y(column.querySelector(".w-shelf")), y(rail.querySelector('.w-end[data-part="low"] button'))];
      }, side);
      const [rail, shelf, icon] = await tops();
      check(`${side}: the line is at one height`, Math.abs(rail - shelf) < 1.1, `${rail} and ${shelf}`);
      const ends = await run((side) => { const rail = document.querySelector(side === "left" ? ".w-joined" : "[aria-label='Right views']"), at = rail.getBoundingClientRect(), all = [...rail.querySelectorAll(".w-project-icon, .w-view-icon")].map((one) => one.getBoundingClientRect()); return [all[0].top - at.top, at.bottom - all.at(-1).bottom]; }, side);
      check(`${side}: the last icon is as far from the foot as the first from the start`, Math.abs(ends[0] - ends[1]) < 1.1, ends.join(" and "));
      const at = await box(`[aria-label="${side === "left" ? "Navigation" : "Attention"}"] .w-handle[data-at="low"]`);
      await page.mouse.move(at.x + 60, at.y + at.height / 2); await page.mouse.down();
      await page.mouse.move(at.x + 60, at.y - 60, { steps: 5 }); await page.mouse.up(); await wait(150);
      const [r2, s2, i2] = await tops();
      check(`${side}: dragged, the line goes along and no icon moves`, Math.abs(r2 - s2) < 1.1 && s2 < shelf - 20 && Math.abs(i2 - icon) < 0.2, `${shelf} to ${s2}, the rail ${r2}, icon ${icon} to ${i2}`);
      await run((side) => window.whole.set((s) => ({ byHand: { ...s.byHand, [side]: false } })), side); await wait(150);
      const [r3, s3, i3] = await tops();
      check(`${side}: folded, no icon moves and the line is at one height`, Math.abs(i3 - icon) < 0.2 && Math.abs(r3 - s3) < 1.1, `${r3}, ${s3}, icon ${i3}`);
      await run((side) => window.whole.set((s) => ({ byHand: { ...s.byHand, [side]: null } })), side); await wait(150);
    }
  },
  async "Settings: the gear, the key, the hand"() {
    await button("Settings").first().click(); await wait(250);
    check("the gear opens it", (await settings()) === 1);
    check("the work under it takes no key", await run(() => document.querySelector(".w-body > :not(.w-joined)").inert));
    await button("Settings").first().click(); await wait(250);
    check("the gear closes it", (await settings()) === 0);
    await page.locator('[data-pane="0:1"] .xterm-helper-textarea').focus();
    await page.keyboard.press("Meta+,"); await wait(250);
    check("the key opens it", (await settings()) === 1);
    await page.keyboard.press("Meta+,"); await wait(300);
    check("the key closes it, and the keyboard is back in the terminal", (await settings()) === 0 && await run(() => !!document.activeElement.closest(".n-term")));
    await page.keyboard.press("Meta+,"); await wait(200);
    await page.keyboard.press("Meta+Shift+i"); await wait(400);
    check("the hand's key leaves it, and the keyboard is on an ask", (await settings()) === 0 && await run(() => !!document.activeElement.closest('[data-view="asks"]')));
    await page.keyboard.press("Meta+,"); await wait(200);
    await page.locator('[data-view-icon="search"] button').first().click(); await wait(250);
    check("a view of the rail leaves it and opens", (await settings()) === 0 && (await page.locator('[data-view="search"]').count()) === 1);
    await page.locator('[data-view-icon="chats"] button').first().click(); await wait(150);
  },
  async "one warning in two places"() {
    const n = () => run(() => window.notices.q().asks.length);
    const was = await n();
    await run(() => window.one.openSettings("project.sandbox")); await wait(300);
    await page.locator('[data-setting="expects"]').getByRole("button", { name: /^Allow/ }).first().click(); await wait(1500);
    check("allowed in Settings, its ask is gone", (await n()) === was - 1, `${was} to ${await n()}`);
    await page.keyboard.press("Meta+Shift+i"); await wait(300);
    const id = await run(() => window.notices.q().asks.find((one) => one.id.startsWith("hosts"))?.id ?? window.notices.q().asks.find((one) => one.kind === "settings")?.id);
    await run((id) => window.notices.put({ scope: "project", turned: { [id]: true } }), id); await wait(300);
    await page.locator(`[data-ask="${id}"]`).first().scrollIntoViewIfNeeded();
    await page.locator(`[data-ask="${id}"]`).first().getByRole("button", { name: "Allow again" }).click(); await wait(1400);
    check("allowed in Asks, its row in Settings says so", (await run(() => window.settings.now().devops)) === "allowed");
  },
  async "the bar"() {
    await button("What is decided").click(); await wait(150);
    const lines = await page.locator(".one-decided li button").count();
    let shown = 0;
    const lost = [];
    for (let at = 0; at < lines; at += 1) {
      if (!(await page.locator(".one-decided").count())) await button("What is decided").click();
      const one = page.locator(".one-decided li button").nth(at);
      const says = await one.getAttribute("aria-label");
      await one.click();
      if (await page.waitForSelector(".one-point", { timeout: 2600 }).catch(() => null)) shown += 1; else lost.push(says);
      await run(() => document.querySelectorAll(".one-point").forEach((el) => el.remove()));
    }
    check(`each Show me brings a person to the thing`, shown === lines, lost.join("; "));
    await page.keyboard.press("Escape");
    if (await settings()) await page.keyboard.press("Meta+,");
    const had = await run(() => window.notices.q().asks.length);
    await button("Try").click(); await button("Ten asks at once").click(); await wait(800);
    check("ten asks at once", (await run(() => window.notices.q().asks.length)) === had + 10);
    check("the hand says 9+", (await page.locator(".w-hand").innerText()).trim() === "9+", await page.locator(".w-hand").innerText());
    for (const [name, n] of [["None", 0], ["Many chats", 200], ["As at first", 100]]) {
      await button("Try").click(); await button(name).click(); await wait(1300);
      const chats = await run(() => Object.keys(window.whole.get().chats).length);
      check(`${name}: the window is there`, (await page.locator(".w-window").count()) === 1 && chats >= n, `${chats} chats`);
    }
  },
};
try {
  for (const [name, step] of Object.entries(steps)) {
    if (process.argv[2] && !name.includes(process.argv[2])) continue;
    console.log(name);
    try { await step(); } catch (error) { check(name, false, String(error).split("\n").slice(0, 3).join(" ")); }
  }
  check("no error in the console", errors.length === 0, errors[0]);
} finally { await browser.close().catch(() => undefined); }
console.log(wrong ? `${wrong} did not answer` : "all answered");
