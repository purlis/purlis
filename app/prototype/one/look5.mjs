// PROTOTYPE (#10909), throwaway: never merged. The LOOK's pictures, and two presses: a push from Changes, and a chat from the list closed again.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
mkdirSync("shots/look5", { recursive: true }); let bad = 0; const check = (says, ok, more) => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more).slice(0, 500)); };
for (const [name, theme, width, height] of [["dark", "dark", 1440, 900], ["light", "light", 1440, 900], ["1024", "dark", 1024, 700]]) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width, height, scale: 2 }); page.setDefaultTimeout(8000); const wait = (ms) => page.waitForTimeout(ms), shot = (says) => page.screenshot({ path: `shots/look5/${name}-${says}.png` });
  await wait(900); await shot("window");
  if (name === "dark") {
    const pane = () => page.evaluate(() => document.querySelector(".w-pane[data-front]").dataset.pane), was = await pane();
    const close = async () => { const at = await page.locator("button[aria-label^=Close]:visible").evaluateAll((all) => all.map((one) => one.getBoundingClientRect()).filter((one) => one.top < 100).sort((a, b) => b.left - a.left)[0].toJSON()); await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2); await wait(800); };
    await page.locator('[data-view="chats"] [role="row"]').filter({ hasText: "First-run screens" }).first().click(); await wait(700); const other = await pane(); await close();
    check("a chat from the list, closed: back where one came from, with the keyboard", other !== was && await pane() === was && await page.evaluate(() => document.activeElement?.closest("[data-pane]")?.dataset.pane) === was, { was, other, now: await pane(), tabs: await page.evaluate(() => [...document.querySelectorAll(".w-tab [role=tab]")].map((one) => one.ariaLabel.slice(0, 40))) });
    if (await pane() !== was) await page.evaluate((id) => window.whole.open(id), was);
    await page.locator(".w-pane[data-front] button").filter({ hasText: /^3 files$/ }).first().click(); await wait(700); await page.getByRole("button", { name: "Push…" }).first().click(); await wait(700); await shot("push-dialog"); await page.getByRole("button", { name: /^Push \d+ commit/ }).click(); await wait(1500);
    const now = await page.evaluate(() => ({ list: document.querySelector('[data-view="asks"]').innerText, dialogs: document.querySelectorAll('[role="dialog"], [role="alertdialog"]').length })); check("a push from Changes: one dialog, then its receipt in the list", now.dialogs === 0 && /Pushed basket-survives-a-reload/.test(now.list), now); await shot("push-receipt");
  }
  check(`${name}: no error`, errors.length === 0, errors.slice(0, 3)); await browser.close();
}
console.log(bad ? `FAIL ${bad}` : "PASS");
