// PROTOTYPE (#10905), throwaway: never merged. Many pictures in one browser.
//   node prototype/whole/look.mjs <out folder> "<name>?v=a&theme=dark" "<name>?v=b&scene=calm#<css to press>" …
// `#` parts are done in order: a selector is pressed, `hover:<css>` pointed at, `key:<key>` typed,
// `wait:<ms>` waited for. `size=1280x800` in the query sets the window's size.
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { launch, openWindow, show } from "../shoot.mjs";

const [out, ...shots] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const browser = await launch("chromium");
let page;
try {
  for (const shot of shots) {
    const [head, ...steps] = shot.split("#");
    const [name, query = ""] = head.split("?");
    const asked = Object.fromEntries(new URLSearchParams(query));
    const [width, height] = (asked.size ?? "1440x900").split("x").map(Number);
    delete asked.size;
    if (page === undefined) page = await openWindow(browser, asked, { width, height });
    else {
      await page.setViewportSize({ width, height });
      await page.mouse.move(700, 1);
      await show(page, asked);
    }
    // The stylesheet as it is on disk now, so a change to it needs no new build.
    if (process.env.CSS) await page.addStyleTag({ content: readFileSync(new URL("./whole.css", import.meta.url), "utf8") });
    try {
      for (const step of steps) {
        const [, kind, what] = step.match(/^(?:(hover|key|wait|type|js|at|down):)?([\s\S]*)$/);
        if (kind === "hover") await page.locator(what).first().hover({ timeout: 4000 });
        else if (kind === "at") await page.mouse.move(...what.split(",").map(Number));
        else if (kind === "down") { await page.locator(what).first().hover({ timeout: 4000 }); await page.mouse.down(); }
        else if (kind === "key") await page.keyboard.press(what);
        else if (kind === "type") await page.keyboard.type(what);
        else if (kind === "wait") await page.waitForTimeout(Number(what));
        else if (kind === "js") console.log(name, JSON.stringify(await page.evaluate(what)));
        else await page.locator(what).first().click({ timeout: 4000 });
        await page.waitForTimeout(250);
      }
    } catch (error) {
      console.log("  ! step failed:", String(error).split("\n")[0]);
    }
    await page.screenshot({ path: join(out, `${name}.png`) });
    await page.mouse.up();
    console.log(name, page.troubles.length ? page.troubles.map((one) => one.slice(0, 300)) : "ok");
  }
} finally {
  await browser.close().catch(() => undefined);
}
