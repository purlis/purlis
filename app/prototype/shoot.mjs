// PROTOTYPE (#10888), throwaway: never merged. Pictures of the invented window, headless, with no
// server: Playwright hands the browser the built files itself, so it needs no port.
//
//   npm run window:shoot -- --look calm --scene busy,calm --theme dark,light --browser chromium,webkit
//
// Also: --settings you.theme (a Settings page), --size 1440x900, --out <folder>, --press "<css>"
// (clicks it, then takes the picture), --rebuild, --errors (prints the console's errors),
// --surface <name> (only that surface, by a name in SURFACES; a press is looked for in it),
// --squint (blurred, for the hierarchy check).
// `openWindow` is for a session's own script: it hands back a Playwright page.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import * as playwright from "playwright";

const APP = fileURLToPath(new URL("..", import.meta.url));
/** Another build, such as the round before kept aside: `DIST=<folder>`. */
const DIST = process.env.DIST ?? join(APP, "prototype/dist");
const ORIGIN = "http://window.invalid";
const TYPES = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".woff2": "font/woff2",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".json": "application/json",
};

/** Builds the window when it was never built, or when `again`. */
export function build(again = false) {
  if (!again && existsSync(join(DIST, "window.html"))) return;
  execFileSync("npx", ["vite", "build", "--config", "prototype/vite.config.ts"], {
    cwd: APP,
    stdio: ["ignore", "ignore", "inherit"],
  });
}

/** A browser by its name. Chromium in a macOS sandbox runs only as a single process. */
export async function launch(name = "chromium") {
  try {
    return await playwright[name].launch({ timeout: 25_000 });
  } catch (error) {
    if (name !== "chromium") throw error;
    return playwright.chromium.launch({
      args: ["--single-process", "--no-sandbox", "--disable-gpu"],
    });
  }
}

/** The surfaces by name, each the element that holds it. */
export const SURFACES = {
  window: "body",
  "title-bar": "header.title-bar",
  rail: 'nav[aria-label="Projects"]',
  left: '[role="region"][aria-label="Navigation"]',
  chats: '[role="region"][aria-label="Navigation"]',
  tabs: "header.bar",
  pane: '[role="region"][aria-label="Left pane"], [role="region"][aria-label="Editor"]',
  right: '[role="region"][aria-label="Attention"]',
  updates: '[role="region"][aria-label="Attention"]',
  asks: '[role="region"][aria-label="Attention"]',
  "panel-left": '[role="region"][aria-label="Panel, left half"]',
  "panel-right": '[role="region"][aria-label="Panel, right half"]',
  "status-bar": 'footer[aria-label="Status"]',
  settings: '.view-pane[aria-label="Settings"]',
};

/** An empty page that is served the built files. */
export async function serve(browser, { width = 1440, height = 900 } = {}) {
  const page = await browser.newPage({ viewport: { width, height } });
  page.troubles = [];
  page.on("pageerror", (error) => page.troubles.push(String(error.stack ?? error).slice(0, 600)));
  page.on("console", (said) => {
    if (said.type() === "error") page.troubles.push(said.text().slice(0, 600));
  });
  await page.route(`${ORIGIN}/**`, (route) => {
    const path = normalize(decodeURIComponent(new URL(route.request().url()).pathname));
    const file = join(DIST, path);
    if (!file.startsWith(DIST) || !existsSync(file)) return route.fulfill({ status: 404, body: "" });
    return route.fulfill({
      body: readFileSync(file),
      contentType: TYPES[extname(file)] ?? "application/octet-stream",
    });
  });
  return page;
}

/** A page showing the window: `query` is `{ scene, theme, settings }`. Its errors are kept in
 *  `page.troubles`. Show the next scene in the same page with `show`: closing the last page ends
 *  a single-process Chromium. */
export async function openWindow(browser, query = {}, size = {}) {
  const page = await serve(browser, size);
  await show(page, query);
  return page;
}

/** Shows another scene in `page`, once its reads are in. */
export async function show(page, query = {}) {
  page.troubles.length = 0;
  await page.emulateMedia({ colorScheme: String(query.theme).startsWith("light") ? "light" : "dark" });
  const asked = new URLSearchParams(Object.entries({ bar: "off", ...query }).filter(([, value]) => value));
  await page.goto(`${ORIGIN}/window.html?${asked}`);
  await page.waitForFunction(() => document.querySelector("#root")?.childElementCount > 0);
  // Its reads are in: nothing new asked of the core for a second.
  await page.waitForFunction(
    () => {
      const now = globalThis.purlisPrototype.asked.length;
      const was = globalThis.__was ?? { count: -1, at: 0 };
      if (was.count !== now) globalThis.__was = { count: now, at: performance.now() };
      // `live` never goes quiet: twenty seconds is enough of it.
      return performance.now() - globalThis.__was.at > 1000 || performance.now() > 20_000;
    },
    undefined,
    { timeout: 45_000, polling: 100 },
  );
  if (query.settings) await page.waitForTimeout(1500);
  // At rest: opening Settings leaves the keyboard on its heading, with a ring right across.
  await page.evaluate(() => document.activeElement?.blur());
}

async function main() {
  const given = {};
  const argv = process.argv.slice(2);
  for (let at = 0; at < argv.length; at++) {
    const key = argv[at].replace(/^--/, "");
    given[key] = argv[at + 1] === undefined || argv[at + 1].startsWith("--") ? true : argv[++at];
  }
  const list = (value, fallback) => String(value ?? fallback).split(",");
  build(given.rebuild === true);
  const out = String(given.out ?? join(APP, "prototype/shots"));
  mkdirSync(out, { recursive: true });
  const [width, height] = list(given.size, "1440x900")[0].split("x").map(Number);
  for (const name of list(given.browser, "chromium")) {
    const browser = await launch(name);
    let page;
    try {
      for (const scene of list(given.scene, "busy"))
        for (const theme of list(given.theme, "dark"))
          for (const settings of list(given.settings, "")) {
            const query = { scene, theme, settings, look: given.look, v: given.v, ...Object.fromEntries(new URLSearchParams(given.with ?? "")) };
            if (page === undefined) page = await openWindow(browser, query, { width, height });
            else await show(page, query);
            const surface = SURFACES[given.surface] ?? given.surface;
            const within = page.locator(typeof surface === "string" ? surface : "body").first();
            if (typeof given.press === "string") {
              await within.locator(given.press).first().click();
              await page.mouse.move(1, height - 1);
              await page.waitForTimeout(500);
            }
            const said = [scene, given.v && `v-${given.v}`, given.look, settings, given.surface, given.squint && "squint", given.press && "pressed", theme, name].filter(Boolean).join("-");
            const file = join(out, `${said}.png`);
            // --squint: only what stands out is left, for the hierarchy check.
            if (given.squint) await page.addStyleTag({ content: "#root { filter: blur(6px) }" });
            const clip = given.surface && !given.press ? await within.boundingBox() : null;
            await page.screenshot({ path: file, ...(clip ? { clip } : {}) });
            console.log(file);
            const unknown = await page.evaluate(() => [...globalThis.purlisPrototype.unknown]);
            if (unknown.length) console.log("  no answer for:", unknown.join(" "));
            if (given.errors) for (const one of page.troubles) console.log("  !", one);
          }
    } finally {
      await browser.close().catch(() => undefined);
    }
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main();
