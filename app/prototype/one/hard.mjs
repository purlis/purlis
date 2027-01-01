// PROTOTYPE (#10909), throwaway. "Hard to read": each kind has its one line, counts as not read until seen or said to be fine, the secret
// is first, its value nowhere, and Merge names it. Run: node one/hard.mjs [dark|light]
import { mkdirSync } from "node:fs";
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", bad = [], ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: `?theme=${theme}`, width: 1440, height: 900, scale: 2 });
page.setDefaultTimeout(6000);
const ID = "0:9106", dir = process.env.PICS, shot = async (name) => { if (dir) { mkdirSync(dir, { recursive: true }); await page.screenshot({ path: `${dir}/${name}-${theme}.png` }); } };
try {
  await page.waitForTimeout(900);
  await page.getByRole("button", { name: "Try", exact: true }).click();
  await page.getByRole("button", { name: /^Hard to read/ }).click();
  await page.locator(".fw .fw-hard").first().waitFor();
  const truth = () => page.evaluate((id) => { const t = window.whole.truth(id); return { unseen: t.unseen, doubt: t.doubt, secret: t.secret }; }, ID);
  const first = await truth();
  ok(first.unseen.length >= 6, `at first ${first.unseen.length} of 8 are not read`);
  ok(await page.locator(".fw .fw-hard").count() === 8, "each of the eight has its one line");
  ok((await page.locator(".fw .pg-file").first().getAttribute("data-of")) === "src/pay/settings.ts", "the secret stands first");
  ok(/••••/.test(await page.locator(".fw .pg-file").first().innerText()), "its value is hidden");
  ok(/looks like a secret key/.test(await page.locator(".fw-now").innerText()), "the head names it");
  ok(first.doubt, "its row has the triangle");
  await page.waitForTimeout(500); await shot("hard-top");
  // Read to the end: what was in sight is read, what is closed or can't be shown is not.
  const box = page.locator(".fw-body");
  for (let n = 0; n < 14; n += 1) { await box.evaluate((el) => { el.scrollTop += 130; }); await page.waitForTimeout(1250); if (n === 3) await shot("hard-middle"); }
  const read = await truth();
  ok(JSON.stringify(read.unseen) === JSON.stringify(["data/rates.json", "src/pay/lines.ts", "assets/plex.woff2"]), `read to the end, not read: ${read.unseen.join(", ")}`);
  await shot("hard-end");
  await page.getByRole("button", { name: "It is fine: src/pay/lines.ts" }).click();
  await page.getByRole("button", { name: "Open assets/plex.woff2 in its app" }).click();
  ok(JSON.stringify((await truth()).unseen) === JSON.stringify(["data/rates.json"]), "said to be fine, or opened: read");
  await page.getByRole("button", { name: "Take back that it is fine: src/pay/lines.ts" }).click();
  ok((await truth()).unseen.includes("src/pay/lines.ts"), "taken back: not read again");
  const ask = async () => { await page.getByRole("button", { name: "Merge…" }).click(); const box_ = page.getByRole("dialog").or(page.getByRole("alertdialog")).first(); await box_.waitFor(); const says = await box_.innerText(); return says; };
  const says = await ask();
  ok(/looks like a secret key: settings\.ts/.test(says) && /secret key/.test(says.split("\n").at(-1) + says), "Merge names the secret");
  ok(/A secret\s+A line looks/.test(says) && /with 7 changed files/.test(says), "on a line of its own, and the file outside the folder is not counted");
  await shot("hard-merge"); await page.keyboard.press("Escape"); await page.waitForTimeout(400);
  await page.getByRole("button", { name: "It is fine: src/pay/settings.ts" }).click();
  const after = await truth();
  ok(after.secret.length === 0 && !after.doubt, "said to be fine: no triangle for it");
  const calm = await ask(); ok(/A secret\s+You said the line in settings\.ts is fine/.test(calm) && !/Merge[^\n]*secret/.test(calm.split("\n").at(-1)), "Merge keeps one quiet line of it, and its button has none", calm);
} catch (error) { ok(false, `broke off: ${String(error).slice(0, 300)}`); }
ok(errors.length === 0, `errors on the page: ${errors.length} ${errors.slice(0, 2).join(" | ").slice(0, 300)}`);
await browser.close();
console.log(bad.length ? `FAIL hard ${theme}: ${bad.length}` : `PASS hard ${theme}`);
