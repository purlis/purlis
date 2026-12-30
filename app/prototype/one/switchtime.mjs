// PROTOTYPE (#10909), throwaway. How far the hand goes to change the project, from the work's middle: DIST=... for an old build.
import { open } from "./look.mjs";
const { browser, page } = await open({ query: "?bar=off&theme=dark" });
const mid = (box) => [box.x + box.width / 2, box.y + box.height / 2, Math.min(box.width, box.height)];
// Fitts, with the usual numbers for a mouse: 100 ms and 150 ms a bit.
const takes = (a, b) => 100 + 150 * Math.log2(Math.hypot(a[0] - b[0], a[1] - b[1]) / b[2] + 1);
const from = [720, 450, 0];
const old = await page.locator(".w-project-tile").all();
const out = [];
if (old.length) for (const one of old) out.push(takes(from, mid(await one.boundingBox())));
else {
  const icon = mid(await page.locator(".w-project-now").boundingBox());
  await page.mouse.move(icon[0], icon[1]); await page.waitForTimeout(500);
  for (const one of await page.locator('.w-project-panel [role="option"]').all()) { const box = await one.boundingBox(); out.push(takes(from, icon) + Math.max(150, takes(icon, [Math.min(box.x + box.width - 10, Math.max(box.x + 10, icon[0])), box.y + 18, 36]))); }
}
console.log(old.length ? "tiles" : "one icon", out.map((one) => Math.round(one)).join(", "), "ms, middle", Math.round(out.reduce((a, b) => a + b) / out.length));
await browser.close();
