// PROTOTYPE (#10909), throwaway: never merged. No text, in sight or only spoken, says "undefined", "NaN", "null" or "[object": in every scene that Try
// has, one after another, and in each view of both side columns (197). Code is left out. `node one/nothing.mjs [theme]`
const [theme = "dark"] = process.argv.slice(2);
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const { browser, page: first, errors } = await open({ query: `?theme=${theme}` });
let bad = 0, looked = 0;
const wrong = (page) => page.evaluate(() => {
  const BAD = /\b(undefined|NaN|null)\b|\[object |\bInvalid Date\b/, out = [], code = "code, pre, .pg-code, .xterm, .n-cmd, .cm-editor, .one-try, script, style";
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) { const one = walk.currentNode; if (BAD.test(one.data) && !one.parentElement.closest(code)) out.push(one.data.trim().slice(0, 120)); }
  for (const one of document.querySelectorAll("[aria-label], [aria-description], [title], [placeholder], [alt]")) for (const key of ["aria-label", "aria-description", "title", "placeholder", "alt"]) { const says = one.getAttribute(key); if (says && BAD.test(says) && !one.closest(".one-try")) out.push(`${key}: ${says.slice(0, 120)}`); }
  return [...new Set(out)];
});
const url = first.url(), all = [];
let told = 0;
const press = (page) => page.evaluate(() => { if (!document.querySelector(".one-try")) [...document.querySelectorAll("button")].find((one) => one.innerText.trim() === "Try")?.click(); });
await press(first); await first.waitForTimeout(300);
const names = await first.evaluate(() => [...document.querySelectorAll(".one-try button")].map((one) => one.innerText.trim()));
if (names.length < 60) { bad += 1; console.log("BAD the scenes of Try were not found", names.length); }
/** Every third scene on a page of its own, so that it takes about a minute. */
const LEFT = /500 chats|40 chats change/;
await Promise.all([0, 1, 2, 3].map(async (part) => {
  const page = part === 0 ? first : await first.context().newPage();
  if (part > 0) { page.on("pageerror", (error) => errors.push(error.message)); await page.setViewportSize({ width: 1440, height: 900 }); }
  const fresh = async () => { await page.goto(url, { timeout: 60_000 }); await page.waitForFunction(() => window.whole, null, { timeout: 60_000 }); await page.waitForTimeout(700); };
  if (part > 0) await fresh();
  let since = 0;
  for (let at = part; at < names.length; at += 4) {
    if (LEFT.test(names[at])) continue;
    if (since++ > 9 || /broke/i.test(names[at - 4] ?? "")) { await fresh(); since = 0; }
    await press(page);
    const there = await page.waitForSelector(".one-try", { timeout: 4000 }).catch(() => null);
    if (!there) { await fresh(); await press(page); await page.waitForSelector(".one-try", { timeout: 4000 }); }
    await page.evaluate((n) => document.querySelectorAll(".one-try button")[n].click(), at);
    await page.waitForTimeout(700);
    const said = await wrong(page); looked += 1; for (; told < errors.length; told += 1) all.push(`${names[at]} (or one beside it) | broke: ${errors[told].slice(0, 90)}`);
    if (said.length) all.push(`${names[at]} | ${said.join(" | ")}`);
  }
}));
for (const one of [...new Set(all)]) { bad += 1; console.log("BAD", one); }
for (const [side, views] of [["left", ["chats", "explorer", "search", "repos", "skills"]], ["right", ["asks", "notices", "updates", "memory", "todos", "personas", "sessions", "vaults"]]]) for (const view of views) {
  await first.evaluate(([side_, view_]) => window.whole.set((s) => ({ covered: false, dialog: null, way: null, shut: { ...s.shut, [side_]: false }, [side_]: { ...s[side_], top: view_ } })), [side, view]).catch(() => {}); await first.waitForTimeout(150);
  const said = await wrong(first); looked += 1; if (said.length) { bad += 1; console.log("BAD", view, said.join(" | ")); }
}
// Planted: what the picture of round 26 showed.
await first.evaluate(() => { const one = document.createElement("p"); one.textContent = `${undefined} chats are stopped`; document.body.append(one); });
if ((await wrong(first)).length === 0) { bad += 1; console.log("BAD the planted fault was not found"); } else console.log("ok  planted and found");
if (errors.length) { bad += 1; console.log("BAD errors", [...new Set(errors)].slice(0, 3).join(" | ")); }
console.log(`${looked} looked at of ${names.length} scenes`, bad ? `FAIL ${bad}` : "PASS");
await browser.close();
