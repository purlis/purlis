// PROTOTYPE (#10909), throwaway. Pictures to look at: `node prototype/one/eyes.mjs <theme> <scale> <state …>`.
import { open } from "./look.mjs";
const [theme = "dark", scale = "1", ...states] = process.argv.slice(2);
const { browser, page, errors } = await open({ query: `?theme=${theme}`, scale: Number(scale), width: Number(process.env.W ?? 1440), height: Number(process.env.H ?? 900) });
const wait = (ms) => page.waitForTimeout(ms);
const STATES = {
  window: async () => {},
  ask: async () => { await page.evaluate(() => window.notices.add(window.notices.make("ci6", "0:1"))); await wait(1300); await page.locator('[data-pane="0:1"] :is(.n-line, .n-asked-head)').getByRole("button", { name: "Answer" }).click(); await wait(400); },
  settings: async () => { await page.evaluate((to) => window.one.openSettings(to), process.env.PAGE ?? "project.sandbox"); await wait(500); await page.evaluate(() => document.activeElement?.blur()); },
  log: async () => { await page.locator('[data-view-icon="updates"] button').first().click(); await wait(300); },
  try: async () => { await page.getByRole("button", { name: "Try", exact: true }).click(); await wait(200); },
};
for (const one of states.length ? states : ["window"]) {
  await STATES[one](); await page.mouse.move(700, 899); await wait(150);
  await page.screenshot({ path: new URL(`../shots/eye-${one}-${theme}-${scale}.png`, import.meta.url).pathname });
}
console.log(errors.join("\n") || "no errors");
await browser.close();
