// PROTOTYPE (#10913), throwaway: never merged. Presses, keys, a drag and a scroll on the rows page,
// with a real pointer and keyboard. `node prototype/rows/try.mjs [--theme dark] [--out <folder>]`
import { mkdirSync, writeFileSync } from "node:fs";
import { build, launch, serve } from "../shoot.mjs";

const arg = (name, or) => (process.argv.includes(name) ? process.argv[process.argv.indexOf(name) + 1] : or);
const out = arg("--out", "prototype/shots");
const theme = arg("--theme", "dark");
mkdirSync(out, { recursive: true });
build(process.argv.includes("--rebuild"));
const browser = await launch();
const said = (what, good, more = "") => console.log(good ? "ok  " : "FAIL", what, more);
try {
  const page = await serve(browser);
  const cdp = await page.context().newCDPSession(page);
  const picture = async (name, clip = { x: 460, y: 0, width: 980, height: 420 }, scale = 2) => {
    await page.waitForTimeout(180);
    const { data } = await cdp.send("Page.captureScreenshot", { format: "png", clip: { ...clip, scale } });
    writeFileSync(`${out}/try-${name}-${theme}.png`, Buffer.from(data, "base64"));
  };
  const go = async (query) => {
    await page.goto(`http://window.invalid/rows.html?bar=off&today=off&theme=${theme}&${query}`);
    await page.waitForSelector("[data-row]");
    await page.waitForTimeout(500);
  };
  await go("view=chats");
  const tree = page.getByRole("treegrid", { name: "Chats", exact: true });
  const row = (name) => tree.getByRole("row", { name }).first();
  const opened = () => page.locator(".pane header b").allInnerTexts();
  const line = () => page.locator("[role=status]").innerText();
  const focused = () => page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "");
  const box = async (at) => at.boundingBox();

  const parent = row(/Review the storefront/);
  await parent.click({ position: { x: 90, y: 14 } });
  said("a press opens a parent", (await opened())[0].startsWith("Review the storefront"));
  said("and does not fold it", (await parent.getAttribute("aria-expanded")) === "true");
  await parent.hover({ position: { x: 90, y: 14 } });
  await picture("hover-open-parent", { x: 220, y: 30, width: 300, height: 330 }, 3);
  await parent.locator("[data-part=twist]").click();
  said("the chevron folds", (await parent.getAttribute("aria-expanded")) === "false", await line());
  said("and opens nothing", (await opened()).length === 1);
  await page.mouse.move(900, 700);
  await picture("folded", { x: 220, y: 30, width: 300, height: 330 }, 3);
  await parent.hover({ position: { x: 90, y: 14 } });
  await picture("hover-folded", { x: 220, y: 30, width: 300, height: 330 }, 3);

  await parent.focus();
  await page.keyboard.press("ArrowRight");
  said("→ unfolds", (await parent.getAttribute("aria-expanded")) === "true");
  await page.keyboard.press("ArrowDown");
  const child = await focused();
  said("↓ goes to its first child", /Read the vendor/.test(child), child.slice(0, 40));
  await picture("keyboard", { x: 220, y: 30, width: 300, height: 330 }, 3);
  await page.keyboard.press("Enter");
  said("Enter opens", (await opened())[0].startsWith("Read the vendor"));
  await page.keyboard.press("ArrowRight");
  said("→ goes into its ⋯", /^More for/.test(await focused()), await focused());
  await page.keyboard.press("Enter");
  await page.getByRole("menu").waitFor({ timeout: 3000 }).catch(() => undefined);
  said("Enter opens its menu", (await page.getByRole("menu").count()) === 1);
  await picture("menu", { x: 220, y: 100, width: 460, height: 330 }, 2);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(200);
  await parent.focus();
  await page.keyboard.press("ArrowLeft");
  said("← folds", (await parent.getAttribute("aria-expanded")) === "false");
  await page.keyboard.type("dra");
  said("typing finds", /Draft the migration/.test(await focused()), (await focused()).slice(0, 40));

  const drags = row(/Second reading of the ledger/);
  const at = await box(drags);
  const pane = await box(page.locator(".panes"));
  const lift = async () => {
    await page.mouse.move(at.x + 110, at.y + 14);
    await page.mouse.down();
    await page.mouse.move(at.x + 140, at.y + 30, { steps: 4 });
    await page.mouse.move(pane.x + pane.width * 0.75, pane.y + 160, { steps: 8 });
  };
  const before = await opened();
  await lift();
  await picture("carried", { x: 220, y: 0, width: 1220, height: 420 }, 1.5);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  said("Escape drops what is carried, and nothing opens", String(await opened()) === String(before));
  await lift();
  await page.mouse.up();
  said("a drop opens beside", (await opened()).length === 2, String(await opened()));
  await page.mouse.move(at.x + 110, at.y + 14);
  await page.mouse.down();
  await picture("pressed", { x: 220, y: 30, width: 300, height: 330 }, 3);
  await page.mouse.up();

  for (const drawn of ["sight", "all"]) {
    await go(`view=many&drawn=${drawn}`);
    const told = await page.evaluate(async () => {
      const scroller = [...document.querySelectorAll(".many-tree, .scroll")].find((one) => one.scrollHeight > one.clientHeight);
      const rows = [...document.querySelectorAll("[data-row]")];
      const tops = rows.map((one) => one.getBoundingClientRect().top);
      const pitches = [...new Set(tops.slice(1).map((one, at) => Math.round(one - tops[at])))];
      // How long this browser takes over a frame with nothing to do: read the rest against it.
      let still = performance.now();
      const start = still;
      for (let n = 0; n < 40; n++) await new Promise((next) => requestAnimationFrame(next));
      still = (performance.now() - start) / 40;
      const gaps = [];
      let was = performance.now();
      for (let n = 0; n < 150; n++) {
        scroller.scrollTop += 90;
        await new Promise((next) => requestAnimationFrame(next));
        const now = performance.now();
        gaps.push(now - was);
        was = now;
      }
      gaps.sort((a, b) => a - b);
      return { rows: document.querySelectorAll("[data-row]").length, height: rows[0].getBoundingClientRect().height, pitches, atRest: still.toFixed(1), middle: gaps[75].toFixed(1), slowest5: gaps[142].toFixed(1), worst: gaps[149].toFixed(1) };
    });
    console.log(`     520 chats, ${drawn}:`, JSON.stringify(told));
    if (drawn === "sight") await picture("many", { x: 0, y: 0, width: 300, height: 420 }, 2);
  }
  const troubles = page.troubles.filter((one) => !one.includes("<rect>"));
  said("no errors on the page", troubles.length === 0, troubles.slice(0, 3).join("\n"));
} finally {
  await browser.close().catch(() => undefined);
}
