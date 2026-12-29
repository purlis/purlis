// PROTOTYPE (#10905), throwaway: never merged. Pictures of the lists, near, in one browser.
//   node prototype/whole/pictures.mjs <out folder> <1|2> "<name>?theme=dark&pick=c#explorer#hover:<css>" …
// `sheet=1` in the query takes the sheet of states whole. Else the left 330 px of the window, or
// `clip=x,y,w,h`. `#explorer` or another view's id opens it, `#hover:`, `#press:`, `#key:`, `#js:` do as
// they say. `CSS=1` lays `pick.css` as it is on disk over the built one, so a change needs no build.
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { launch, serve, show } from "../shoot.mjs";

const [out, scale, ...shots] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const browser = await launch("chromium");
const wide = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: Number(scale) });
const page = await serve({ newPage: () => wide.newPage() });
try {
  for (const shot of shots) {
    const [head, ...steps] = shot.split("#");
    const [name, query = ""] = head.split("?");
    const asked = Object.fromEntries(new URLSearchParams(query));
    const clip = (asked.clip ?? "0,40,330,560").split(",").map(Number);
    delete asked.clip;
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.mouse.move(700, 1);
    await show(page, { v: "m", ...asked });
    if (process.env.CSS) await page.addStyleTag({ content: ["./pick.css", "./tips.css", "./joints.css", "./tabs.css", "../calm/working.css", "../calm/letters.css"].map((one) => readFileSync(new URL(one, import.meta.url), "utf8")).join("\n") });
    for (const step of steps) {
      const [, kind, what] = step.match(/^(?:(hover|press|key|js):)?([\s\S]*)$/);
      if (kind === "hover") await page.locator(what).first().hover({ timeout: 4000 });
      else if (kind === "press") await page.locator(what).first().click({ timeout: 4000 });
      else if (kind === "key") await page.keyboard.press(what);
      else if (kind === "js") console.log(name, JSON.stringify(await page.evaluate(what)));
      else await page.evaluate((id) => globalThis.whole.set({ left: { top: id, low: null } }), what);
      await page.waitForTimeout(200);
    }
    if (asked.sheet === "1") {
      const size = await page.evaluate(() => { const box = document.querySelector(".w-sheet-in").getBoundingClientRect(); return [Math.ceil(box.width), Math.ceil(box.height)]; });
      await page.setViewportSize({ width: size[0], height: size[1] });
      await page.waitForTimeout(300);
      await page.screenshot({ path: join(out, `${name}.png`), ...(asked.part ? { clip: { x: 0, y: Number(asked.part) * 900, width: size[0], height: Math.min(900, size[1] - Number(asked.part) * 900) } } : {}) });
    } else await page.screenshot({ path: join(out, `${name}.png`), clip: { x: clip[0], y: clip[1], width: clip[2], height: clip[3] } });
    console.log(name, page.troubles.length ? page.troubles.map((one) => one.slice(0, 300)) : "ok");
  }
} finally {
  await browser.close().catch(() => undefined);
}
