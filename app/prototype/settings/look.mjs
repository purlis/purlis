// PROTOTYPE (#10906), throwaway: never merged. Pictures of Settings and its WCAG check, from the built
// file itself (`file://`), as a double-click opens it.
//   node prototype/settings/look.mjs <out folder> "<name>?v=a&page=project.general#<css to press>" …
// `#` parts are done in order: a selector is pressed; `hover:`, `key:`, `type:`, `wait:`, `js:` as in
// whole/look.mjs. `size=700x900` sets the window; `motion=reduce` asks for less motion.
// AXE=1 runs axe at WCAG 2.2 AA over what is on screen at the end. CSS=1 uses the styles on disk now.
import { mkdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { launch } from "../shoot.mjs";

const here = fileURLToPath(new URL(".", import.meta.url));
const page_ = pathToFileURL(process.env.DIST ? `${process.env.DIST}/one.html` : join(here, "../dist/one.html")).href;
const axe = createRequire(import.meta.url).resolve("axe-core/axe.min.js");
const [out, ...shots] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const browser = await launch(process.env.BROWSER ?? "chromium");
let bad = 0;
try {
  const page = await browser.newPage();
  let troubles = [];
  page.on("pageerror", (error) => troubles.push(String(error.stack ?? error).slice(0, 400)));
  page.on("console", (said) => said.type() === "error" && troubles.push(said.text().slice(0, 400)));
  for (const shot of shots) {
    const [head, ...steps] = shot.split("#");
    const [name, query = ""] = head.split("?");
    const asked = new URLSearchParams(query);
    const [width, height] = (asked.get("size") ?? "1440x900").split("x").map(Number);
    const reducedMotion = asked.get("motion") === "reduce" ? "reduce" : "no-preference";
    asked.delete("size");
    asked.delete("motion");
    if (!asked.has("bar")) asked.set("bar", "off");
    troubles = [];
    await page.setViewportSize({ width, height });
    await page.emulateMedia({ colorScheme: String(asked.get("theme")).startsWith("light") ? "light" : "dark", reducedMotion });
    await page.mouse.move(700, 1);
    await page.goto(`${page_}?${asked}`);
    await page.waitForFunction(() => document.querySelector("#root")?.childElementCount > 0, undefined, { timeout: 12_000 }).catch(() => { console.log(name, "never drew", troubles); process.exitCode = 1; throw new Error("nothing drawn"); });
    if (process.env.CSS) for (const one of ["settings.css", "places.css", "two/two.css"]) await page.addStyleTag({ content: readFileSync(join(here, one), "utf8") });
    await page.waitForTimeout(asked.get("v") === "today" ? 5000 : 350);
    try {
      for (const step of steps) {
        const [, kind, what] = step.match(/^(?:(hover|key|wait|type|js|down):)?([\s\S]*)$/);
        if (kind === "hover") await page.locator(what).first().hover({ timeout: 4000 });
        else if (kind === "down") { await page.locator(what).first().hover({ timeout: 4000 }); await page.mouse.down(); }
        else if (kind === "key") await page.keyboard.press(what);
        else if (kind === "type") await page.keyboard.type(what);
        else if (kind === "wait") await page.waitForTimeout(Number(what));
        else if (kind === "js") console.log(name, JSON.stringify(await page.evaluate(what)));
        else await page.locator(what).first().click({ timeout: 4000 });
        if (kind !== "wait") await page.waitForTimeout(200);
      }
    } catch (error) {
      bad++;
      console.log(`  ! ${name}: step failed:`, String(error).split("\n")[0]);
    }
    await page.screenshot({ path: join(out, `${name}.png`) });
    if (process.env.AXE) {
      await page.addScriptTag({ path: axe });
      const found = await page.evaluate(async () => {
        const { violations } = await globalThis.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] });
        return violations.map((one) => ({ id: one.id, n: one.nodes.length, at: one.nodes.slice(0, 4).map((node) => `${node.target.join(" ")} ${(node.any[0]?.message ?? node.failureSummary ?? "").slice(0, 150)}`) }));
      });
      bad += found.length;
      console.log(name, "axe:", found.length === 0 ? "none" : JSON.stringify(found, null, 1));
    }
    await page.mouse.up();
    if (troubles.length) bad++;
    console.log(name, troubles.length ? troubles : "ok");
  }
} finally {
  await browser.close().catch(() => undefined);
}
process.exit(bad ? 1 : 0);
