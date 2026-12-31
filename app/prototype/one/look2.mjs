// PROTOTYPE (#10909), throwaway: never merged. LOOK 2's pictures: `node one/look2.mjs`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
mkdirSync("shots/look2", { recursive: true }); let bad = 0;
for (const [theme, width, height] of [["dark", 1440, 900], ["light", 1440, 900], ["dark", 1024, 700], ["dark", 720, 450]]) {
  const { browser, page, errors } = await open({ query: `?theme=${theme}`, width, height, scale: 2 }); const wait = (ms) => page.waitForTimeout(ms);
  const shot = (name) => page.screenshot({ path: `shots/look2/${name}-${theme}-${width}.png` });
  await wait(1200); await shot("1-window");
  if (width > 720) {
    await page.locator(".w-tab:not([data-on]) [role=tab]").first().click(); await wait(500); await shot("2-another-tab");
    await page.getByRole("button", { name: /^Stop \d+ chats? in/ }).click(); await wait(500); await shot("3-stop-asks"); await page.keyboard.press("Escape"); await wait(300);
    await page.getByRole("button", { name: "Try", exact: true }).click(); await wait(300); await shot("4-try"); await page.getByRole("button", { name: "Try", exact: true }).click();
  } else { await page.keyboard.press("Meta+Shift+c"); await wait(400); await shot("2-chats"); await page.keyboard.press("Meta+Shift+i"); await wait(400); await shot("3-asks"); }
  if (errors.length) { bad += 1; console.log("BAD", theme, width, errors); }
  await browser.close();
}
console.log(bad ? `FAIL ${bad}` : "PASS");
