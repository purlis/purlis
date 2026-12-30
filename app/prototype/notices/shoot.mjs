// PROTOTYPE (#10907), throwaway: never merged. Many pictures of the page in one browser, no server.
//   npm run notices:shoot -- <out folder> "<name>?stop=asks&card=ci2#<step>#<step>" …
// Steps: a selector is pressed; `hover:<css>`, `down:<css>` held, `key:<key>`, `type:<text>`,
// `wait:<ms>`, `js:<expression>` (printed). `size=1024x700` sets the window, `bar=off` hides the bar,
// `clip=<css>` cuts the picture to an element, `scale=2` doubles it.
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { launch, serve } from "../shoot.mjs";

const [out, ...shots] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const browser = await launch("chromium");
try {
  const page = await serve(browser);
  const cdp = await page.context().newCDPSession(page);
  for (const shot of shots) {
    const [head, ...steps] = shot.split("#");
    const at = head.indexOf("?");
    const name = at < 0 ? head : head.slice(0, at);
    const asked = Object.fromEntries(new URLSearchParams(at < 0 ? "" : head.slice(at + 1)));
    const [width, height] = (asked.size ?? "1440x900").split("x").map(Number);
    const { clip, scale = "1" } = asked;
    delete asked.size; delete asked.clip; delete asked.scale;
    page.troubles.length = 0;
    await page.setViewportSize({ width, height });
    await page.mouse.move(1, height - 1);
    await page.goto(`http://window.invalid/one.html?bar=off&${new URLSearchParams(asked)}`);
    await page.waitForFunction(() => document.querySelector(".w-window"), undefined, { timeout: 25_000 }).catch((error) => { console.log(page.troubles); throw error; });
    await page.waitForTimeout(500);
    try {
      for (const step of steps) {
        const [, kind, what] = step.match(/^(?:(hover|key|wait|type|js|down):)?([\s\S]*)$/);
        const on = () => page.locator(what).first();
        if (kind === "hover") await on().hover({ timeout: 3000 });
        else if (kind === "down") { await on().hover({ timeout: 3000 }); await page.mouse.down(); }
        else if (kind === "key") await page.keyboard.press(what);
        else if (kind === "type") await page.keyboard.type(what);
        else if (kind === "wait") await page.waitForTimeout(Number(what));
        else if (kind === "js") console.log(name, JSON.stringify(await page.evaluate(what)));
        else await on().click({ timeout: 3000 });
        if (kind !== "wait") await page.waitForTimeout(120);
      }
    } catch (error) {
      console.log("  ! step failed:", String(error).split("\n")[0]);
    }
    const box = clip ? await page.locator(clip).first().boundingBox() : { x: 0, y: 0, width, height };
    const { data } = await cdp.send("Page.captureScreenshot", { format: "png", clip: { ...box, scale: Number(scale) }, captureBeyondViewport: false });
    (await import("node:fs")).writeFileSync(join(out, `${name}.png`), Buffer.from(data, "base64"));
    await page.mouse.up();
    console.log(name, page.troubles.length ? page.troubles.map((one) => one.slice(0, 400)) : "ok");
  }
} finally {
  await browser.close().catch(() => undefined);
}
