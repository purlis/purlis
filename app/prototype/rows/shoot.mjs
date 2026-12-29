// PROTOTYPE (#10913), throwaway: never merged. Pictures of the rows page, headless, no server.
//   npm run rows:shoot -- --view chats,choices --theme dark,light --scale 2 --out <folder> [--rebuild]
import { mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { build, launch, serve } from "../shoot.mjs";

const given = {};
const argv = process.argv.slice(2);
for (let at = 0; at < argv.length; at++) {
  const key = argv[at].replace(/^--/, "");
  given[key] = argv[at + 1] === undefined || argv[at + 1].startsWith("--") ? true : argv[++at];
}
build(given.rebuild === true);
const out = String(given.out ?? fileURLToPath(new URL("../shots", import.meta.url)));
mkdirSync(out, { recursive: true });
const browser = await launch();
try {
  const page = await serve(browser);
  for (const view of String(given.view ?? "chats").split(","))
    for (const theme of String(given.theme ?? "dark").split(",")) {
      await openRows(page, { view, theme, state: given.state, chevron: given.chevron });
      const file = `${out}/rows-${[view, given.state, given.chevron, theme].filter(Boolean).join("-")}.png`;
      await picture(page, file, Number(given.scale ?? 1));
      console.log(file, page.troubles.filter((one) => !one.includes("<rect>")).join("\n"));
    }
} finally {
  await browser.close().catch(() => undefined);
}

async function openRows(page, query) {
  page.troubles.length = 0;
  const asked = new URLSearchParams(Object.entries({ bar: "off", ...query }).filter(([, value]) => value));
  await page.goto(`http://window.invalid/rows.html?${asked}`);
  await page.waitForSelector("[data-scope][data-part=root]");
  // Today's window, where there is one, has its rows in.
  if (await page.locator("iframe").count())
    await page.frameLocator("iframe").locator("[data-part=root][role=row], .inbox-chain, article").first().waitFor({ timeout: 30_000 }).catch(() => undefined);
  await page.waitForTimeout(1200);
}

async function picture(page, file, scale) {
  const cdp = await page.context().newCDPSession(page);
  const { data } = await cdp.send("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: 1440, height: 900, scale } });
  writeFileSync(file, Buffer.from(data, "base64"));
}
