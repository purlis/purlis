// PROTOTYPE (#10705). Pictures every variant from the built file, and checks each one as it goes.
//   cd app && node src/prototype-usage-data/capture.mjs [part of a picture's name]
// One browser, one page at a time. It fails on a request that leaves the page, a console error, a
// page that scrolls sideways, or anything chosen before the person chose.
import { chromium } from "playwright";
import { existsSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const PAGE = pathToFileURL(at("../UsageData.prototype.html")).href;
const only = process.argv[2] ?? "";

/** The newest headless shell this machine has, where Playwright's own is not installed. */
function browser() {
  const home = join(homedir(), "Library/Caches/ms-playwright");
  if (!existsSync(home)) return undefined;
  for (const folder of readdirSync(home)
    .filter((name) => name.startsWith("chromium_headless_shell-"))
    .sort()
    .reverse())
    for (const inside of ["chrome-headless-shell-mac-arm64", "chrome-mac"])
      for (const name of ["chrome-headless-shell", "headless_shell"]) {
        const path = join(home, folder, inside, name);
        if (existsSync(path)) return path;
      }
  return undefined;
}

const shots = [];
const add = (name, query, size, act) => shots.push({ name, query, size, act });
const press = (name) => (page) => page.getByRole("button", { name, exact: true }).first().click();
const WIDE = [1280, 860];
const NARROW = [480, 860];
const PHONE = [393, 852];

for (const v of ["today", "a", "b", "c"]) {
  add(`1-question-${v}`, { surface: "question", variant: v }, WIDE);
  if (v !== "today") add(`1-question-${v}-narrow`, { surface: "question", variant: v }, NARROW);
}
add("1-question-c-usage", { surface: "question", variant: "c" }, WIDE, async (page) => {
  await press("Don't send")(page);
  await press("Don't allow")(page);
});
// The notice opens over the question, and the answers given before it are there after it closes.
const twoAnswers = async (page) => {
  await page.getByText("Send", { exact: true }).first().click();
  await page.getByText("Don't allow", { exact: true }).click();
};
const chosen = (page) => page.locator('input[type="radio"]:checked').count();
add("1-question-a-privacy-open", { surface: "question", variant: "a" }, WIDE, async (page) => {
  await twoAnswers(page);
  await press("Privacy notice…")(page);
});
add("1-question-a-privacy-closed", { surface: "question", variant: "a" }, WIDE, async (page) => {
  await twoAnswers(page);
  const before = await chosen(page);
  await press("Privacy notice…")(page);
  await press("Back to your choices")(page);
  await page.waitForTimeout(400);
  const after = await chosen(page);
  if (before !== 2 || after !== 2) throw new Error(`answers lost: ${before} then ${after}`);
});
for (const v of ["a", "b", "c"]) {
  add(`2-notice-${v}`, { surface: "notice", variant: v }, WIDE);
  add(`2-notice-${v}-narrow`, { surface: "notice", variant: v }, NARROW);
}
add("2-notice-b-choosing", { surface: "notice", variant: "b" }, WIDE, press("Choose…"));
for (const v of ["a", "b", "c"]) {
  for (const state of ["unanswered", "on", "off", "dnt"])
    add(`3-settings-${v}-${state}`, { surface: "settings", variant: v, state }, WIDE);
  add(`3-settings-${v}-on-narrow`, { surface: "settings", variant: v, state: "on" }, NARROW);
}
add("3-settings-a-delete", { surface: "settings", variant: "a", state: "on" }, WIDE, (page) =>
  page.locator("main button", { hasText: "Delete my data…" }).click(),
);
for (const v of ["a", "b", "c"]) {
  add(`4-iphone-question-${v}`, { surface: "phone-question", variant: v }, PHONE);
  add(
    `4-iphone-question-${v}-privacy`,
    { surface: "phone-question", variant: v },
    PHONE,
    press("Privacy notice"),
  );
  for (const state of ["unanswered", "on", "off"])
    add(
      `4-iphone-settings-${v}-${state}`,
      { surface: "phone-settings", variant: v, state },
      PHONE,
      v === "b"
        ? (page) => page.getByText("Usage data", { exact: true }).first().click()
        : (page) =>
            page
              .getByText("What this iPhone sends")
              .evaluate((element) => element.scrollIntoView({ block: "start" })),
    );
}
add("4-iphone-settings-b-row", { surface: "phone-settings", variant: "b", state: "on" }, PHONE);

// The page itself, with its switches: at two widths, and after a press on each kind of switch.
const pick = (name) => (page) =>
  page.locator("header label").getByText(name, { exact: true }).click({ force: true });
add("0-page", { shell: "", surface: "question", variant: "a" }, WIDE);
add("0-page-narrow", { shell: "", surface: "settings", variant: "a", state: "on" }, NARROW);
add("0-page-switched", { shell: "", surface: "question", variant: "a" }, WIDE, async (page) => {
  await pick("3 Settings")(page);
  await pick("B Ledger")(page);
  await pick("On")(page);
  await page.frameLocator("iframe").getByText("Summary, 26 Dec", { exact: true }).waitFor();
});

const faults = [];
let count = 0;
for (const look of ["light", "dark"]) {
  if (only.startsWith("only-") && only !== `only-${look}`) continue;
  // One browser an appearance, in one process: a sandboxed chat's browser may not register the service its others would talk over.
  const running = await chromium.launch({
    executablePath: browser(),
    args: ["--single-process", "--no-zygote", "--disable-gpu", "--disable-software-rasterizer"],
  });
  const context = await running.newContext({ deviceScaleFactor: 1.5, reducedMotion: "reduce" });
  const page = await context.newPage();
  let name = "";
  page.on("console", (said) => said.type() === "error" && faults.push(`${name}: ${said.text()}`));
  page.on("pageerror", (error) => faults.push(`${name}: ${error.message}`));
  page.on("request", (asked) => {
    if (!/^(file|data|blob|about):/.test(asked.url()))
      faults.push(`${name}: asked for ${asked.url()}`);
  });
  for (const shot of shots) {
    name = `${shot.name}-${look}`;
    if (!only.startsWith("only-") && !name.includes(only)) continue;
    try {
      await page.setViewportSize({ width: shot.size[0], height: shot.size[1] });
      const query = new URLSearchParams({ ...shot.query, look }).toString();
      const shell = shot.query.shell !== undefined;
      // Only the part after # differs between two of these, which alone would not load it again.
      if (shell) await page.goto("about:blank");
      await page.goto(shell ? `${PAGE}#${query}` : `${PAGE}?frame&${query}`);
      const drawn = shell ? page.frameLocator("iframe") : page;
      await drawn.locator("main").first().waitFor({ timeout: 15_000 });
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(250);
      if (shot.act === undefined && !["on", "off", "dnt"].includes(shot.query.state)) {
        const early = await page
          .locator('input[type="radio"]:checked')
          .evaluateAll(
            (all) => all.filter((one) => ["send", "dont", "allow"].includes(one.value)).length,
          );
        // C's page holds the answers already given about reports: two.
        const known = shot.name.startsWith("3-settings-c") ? 2 : 0;
        if (early !== known) faults.push(`${name}: ${early} chosen before the person chose`);
      }
      await shot.act?.(page);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(150);
      const over = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      if (over > 0) faults.push(`${name}: scrolls sideways by ${over}px`);
      const words = await page.evaluate(() => document.body.innerText);
      if (/anonym/i.test(words)) faults.push(`${name}: says anonymous`);
      await page.screenshot({ path: at(`./screenshots/${name}.png`) });
      count += 1;
    } catch (error) {
      faults.push(`${name}: ${String(error).split("\n").slice(0, 12).join(" | ")}`);
    }
  }
  await running.close();
}
console.log(`${count} pictures`);
console.log(faults.length === 0 ? "no faults" : faults.join("\n"));
process.exitCode = faults.length === 0 ? 0 : 1;
