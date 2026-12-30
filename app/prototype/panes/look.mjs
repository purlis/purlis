// PROTOTYPE (#10909), throwaway. Pictures of panes.html, one browser for all: `node look.mjs [--w 1440] [--h 900] [--theme dark] see see …`.
import { chromium } from "playwright";
import { mkdirSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
const cache = `${homedir()}/Library/Caches/ms-playwright`;
const shell = readdirSync(cache).filter((one) => one.startsWith("chromium_headless_shell-")).sort().at(-1);
export const start = () => chromium.launch({ executablePath: `${cache}/${shell}/chrome-headless-shell-mac-arm64/chrome-headless-shell`, args: ["--single-process", "--no-sandbox", "--disable-gpu", "--allow-file-access-from-files"] });
/** One page, taken from state to state: with one process a second context would end the browser. */
export const open = async (browser, { query = "", width = 1440, height = 900 } = {}) => {
  const page = await browser.newPage({ viewport: { width, height } });
  page.setDefaultTimeout(15_000);
  const errors = [];
  page.on("pageerror", (error) => errors.push(`${error.message}\n${(error.stack ?? "").slice(0, 400)}`));
  page.on("console", (one) => one.type() === "error" && errors.push(one.text().slice(0, 400)));
  await page.goto(new URL(`../dist/panes.html${query}`, import.meta.url).href);
  await page.waitForSelector(".w-window", { timeout: 20_000 }).catch(() => errors.push("no window"));
  await page.waitForTimeout(600);
  return { page, errors };
};
if (process.argv[1].endsWith("look.mjs")) {
  const args = process.argv.slice(2);
  const opt = (name, or) => { const at = args.indexOf(`--${name}`); return at < 0 ? or : args.splice(at, 2)[1]; };
  const theme = opt("theme", "dark"), width = Number(opt("w", 1440)), height = Number(opt("h", 900));
  const shots = new URL("../shots/", import.meta.url).pathname;
  mkdirSync(shots, { recursive: true });
  const browser = await start();
  const { page, errors } = await open(browser, { query: `?bar=off&theme=${theme}&see=${args[0]}`, width, height });
  // The styles as they are now, over the built ones: a colour or a distance needs no build.
  if (process.env.LIVE) await page.addStyleTag({ path: new URL("./panes.css", import.meta.url).pathname });
  for (const see of args) {
    await page.evaluate((to) => window.panes.see[to](), see);
    await page.waitForTimeout(700);
    await page.screenshot({ path: `${shots}panes-${see}-${theme}${width === 1440 ? "" : `-${width}`}.png` });
  }
  console.log(errors.length ? [...new Set(errors)].join("\n---\n") : "no errors");
  await browser.close();
}
