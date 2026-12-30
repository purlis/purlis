// PROTOTYPE (#10909), throwaway. Pictures of the one page: `node prototype/one/look.mjs <name> [query] [steps as js]`.
import { chromium } from "playwright";
import { readdirSync } from "node:fs";
import { homedir } from "node:os";
const cache = `${homedir()}/Library/Caches/ms-playwright`;
const shell = readdirSync(cache).filter((one) => one.startsWith("chromium_headless_shell-")).sort().at(-1);
export const open = async ({ query = "", width = 1440, height = 900, scale = 1, forced = false } = {}) => {
  const browser = await chromium.launch({ executablePath: `${cache}/${shell}/chrome-headless-shell-mac-arm64/chrome-headless-shell`, args: ["--single-process", "--no-sandbox", "--disable-gpu", "--allow-file-access-from-files"] });
  const page = await (await browser.newContext({ viewport: { width, height }, deviceScaleFactor: scale, ...(forced ? { forcedColors: "active" } : {}) })).newPage();
  page.setDefaultTimeout(4000);
  const errors = [];
  page.on("pageerror", (error) => errors.push(`${error.message}\n${(error.stack ?? "").slice(0, 300)}`));
  page.on("console", (one) => one.type() === "error" && errors.push(one.text().slice(0, 400)));
  await page.goto(process.env.DIST ? `file://${process.env.DIST}/one.html${query}` : new URL(`../dist/one.html${query}`, import.meta.url).href, { timeout: 60_000 });
  await page.waitForSelector(".w-window", { timeout: 12_000 }).catch(() => errors.push("no window"));
  await page.waitForTimeout(700);
  return { browser, page, errors };
};
if (process.argv[1].endsWith("look.mjs")) {
  const { browser, page, errors } = await open({ query: process.argv[2] ?? "", scale: Number(process.argv[3] ?? 1) });
  const shots = new URL("../shots/", import.meta.url).pathname;
  if (errors.length) { console.log(errors.join("\n---\n")); await browser.close(); process.exit(1); }
  const take = (name) => page.screenshot({ path: `${shots}one-${name}.png` });
  await take("first");
  await page.keyboard.press("Meta+,"); await page.waitForTimeout(400); await take("settings");
  await page.keyboard.press("Meta+,"); await page.waitForTimeout(300);
  await page.getByRole("button", { name: "What is decided" }).click(); await page.waitForTimeout(200); await take("decided");
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Try", exact: true }).click(); await page.waitForTimeout(200); await take("try");
  await page.getByRole("button", { name: "A push of six CI files" }).click(); await page.waitForTimeout(1500); await take("ci6");
  console.log(errors.length ? errors.join("\n---\n") : "no errors");
  await browser.close();
}
