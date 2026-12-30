// PROTOTYPE (#10909), throwaway. Left out: a terminal's own text, which is its program's, and file names cut
// in the middle, whose accessible name is the whole one. axe at WCAG 2.2 AA on the one page: three looks, each in four states.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { open } from "./look.mjs";
const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
let bad = 0;
for (const theme of process.argv[2] ? [process.argv[2]] : ["dark", "light", "dark-high-contrast", "light-high-contrast"]) {
  const { browser, page, errors } = await open({ query: `?theme=${theme}` });
  await page.evaluate(axe);
  const look = async (state) => {
    const found = await page.evaluate(async () => (await window.axe.run({ include: [document], exclude: [".xterm"] }, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] })).violations.map((one) => ({ ...one, nodes: one.nodes.filter((node) => !(one.id === "label-content-name-mismatch" && /n-name/.test(node.html))) })).filter((one) => one.nodes.length > 0).map((one) => `${one.id} ×${one.nodes.length}: ${one.nodes.slice(0, 3).map((node) => `${node.target.join(" ")} ${(node.any[0]?.message ?? "").slice(0, 130)}`).join(" | ")}`));
    bad += found.length;
    console.log(`${theme}, ${state}: ${found.length === 0 ? "nothing" : `\n  ${found.join("\n  ")}`}`);
  };
  await look("the window");
  await page.evaluate(() => window.notices.add(window.notices.make("ci6", "0:1"))); await page.waitForTimeout(1300);
  await page.locator('[data-pane="0:1"] :is(.n-line, .n-asked-head)').getByRole("button", { name: "Answer" }).click(); await page.waitForTimeout(400);
  await look("an ask open in its pane");
  await page.keyboard.press("Escape"); await page.keyboard.press("Meta+,"); await page.waitForTimeout(400);
  await look("Settings");
  await page.keyboard.press("Meta+,"); await page.waitForTimeout(200);
  await page.getByRole("button", { name: "What is decided" }).click(); await page.waitForTimeout(200);
  await look("what is decided");
  if (errors.length) { bad += 1; console.log(errors.join("\n")); }
  await browser.close();
}
console.log(bad === 0 ? "PASS" : `FAIL ${bad}`);
