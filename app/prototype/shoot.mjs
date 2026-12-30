// PROTOTYPE (#10888), throwaway: never merged. The built page handed to a browser with no server, for the older press
// scripts (settings/, notices/, whole/). `one/look.mjs` is the newer way. Taken back from build 35, cut to what they use.
import { existsSync, readFileSync } from "node:fs";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import * as playwright from "playwright";

const DIST = process.env.DIST ?? fileURLToPath(new URL("dist", import.meta.url));
const ORIGIN = "http://window.invalid";
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".svg": "image/svg+xml", ".png": "image/png", ".json": "application/json" };

/** Chromium in a macOS sandbox runs only as a single process. */
export async function launch(name = "chromium") {
  try { return await playwright[name].launch({ timeout: 25_000 }); } catch (error) {
    if (name !== "chromium") throw error;
    return playwright.chromium.launch({ args: ["--single-process", "--no-sandbox", "--disable-gpu"] });
  }
}
export async function serve(browser, { width = 1440, height = 900 } = {}) {
  const page = await browser.newPage({ viewport: { width, height } });
  page.troubles = [];
  page.on("pageerror", (error) => page.troubles.push(String(error.stack ?? error).slice(0, 600)));
  page.on("console", (said) => { if (said.type() === "error") page.troubles.push(said.text().slice(0, 600)); });
  await page.route(`${ORIGIN}/**`, (route) => {
    const file = join(DIST, normalize(decodeURIComponent(new URL(route.request().url()).pathname)));
    if (!file.startsWith(DIST) || !existsSync(file)) return route.fulfill({ status: 404, body: "" });
    return route.fulfill({ body: readFileSync(file), contentType: TYPES[extname(file)] ?? "application/octet-stream" });
  });
  return page;
}
/** Closing the last page ends a single-process Chromium: show the next scene in the same page with `show`. */
export async function openWindow(browser, query = {}, size = {}) {
  const page = await serve(browser, size);
  await show(page, query);
  return page;
}
export async function show(page, query = {}) {
  page.troubles.length = 0;
  await page.emulateMedia({ colorScheme: String(query.theme).startsWith("light") ? "light" : "dark" });
  await page.goto(`${ORIGIN}/one.html?${new URLSearchParams(Object.entries({ bar: "off", ...query }).filter(([, value]) => value))}`);
  await page.waitForSelector(".w-window");
  await page.waitForTimeout(700);
  await page.evaluate(() => document.activeElement?.blur());
}
