// PROTOTYPE (#10909), throwaway. Every sign pressed once (attack 67): what opens is named as what was pressed, by the pointer's first button and
// by its second. A row that opens another thing, a dead press and a menu that says one thing twice all fail.
//   node one/signs.mjs [dark|light]      ONLY=files|lists|menus|title
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", only = process.env.ONLY, bad = [];
let pressed = 0;
const ok = (is, says, saw) => { pressed += 1; if (!is) { bad.push(says); console.log("BAD", says, JSON.stringify(saw)?.slice(0, 360)); } };
async function part(name, run, query = "") {
  if (only && only !== name) return;
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${query}`, width: 1440, height: 900, scale: 1 });
  page.setDefaultTimeout(5000);
  const wait = (ms) => page.waitForTimeout(ms);
  await wait(900);
  const front = () => page.evaluate(() => { const s = window.whole.get(), tab = document.querySelector('.w-tab[data-on] .w-tab-name')?.textContent ?? "", pane = document.querySelector(".w-pane[data-front] .pg, .w-pane .pg"); return { tab, text: pane?.innerText ?? "", page: pane?.getAttribute("aria-label") ?? "", n: Object.keys(s.chats).length }; });
  const show = async (side, id) => { await page.evaluate(([side, id]) => window.whole.showEnd(side, id), [side, id]); await wait(350); };
  // The words of a menu, each once.
  const menu = async (says, of) => {
    await wait(250);
    const rows = await page.getByRole("menuitem").evaluateAll((all) => all.map((one) => one.textContent.trim()));
    ok(rows.length > 0, `${says}: the second button opens its menu`, rows);
    ok(new Set(rows).size === rows.length, `${says}: each row once`, rows);
    if (of) { const label = await page.getByRole("menu").first().getAttribute("aria-label"); ok(label?.includes(of), `${says}: the menu is of what was pressed`, [label, of]); }
    await page.keyboard.press("Escape"); await wait(200);
    return rows;
  };
  try { await run({ page, wait, front, show, menu }); } catch (error) { ok(false, `${name} runs`, String(error).slice(0, 300)); }
  ok(errors.length === 0, `${name}: no error on the page`, errors[0]);
  await browser.close();
}
await part("files", async ({ page, wait, front, show }) => {
  await show("left", "explorer");
  const tree = page.locator('[data-view="explorer"] [role="row"]');
  for (let round = 0; round < 4; round += 1) for (const row of await tree.all()) if (await row.getAttribute("aria-expanded") === "false") { await row.click(); await wait(90); }
  const names = await tree.evaluateAll((all) => all.filter((one) => one.getAttribute("aria-expanded") === null).map((one) => one.dataset.row ?? one.getAttribute("data-key"))), texts = new Map();
  ok(names.length > 10, "the Explorer has its files", names);
  for (const id of names) {
    await page.locator(`[data-view="explorer"] [data-row="${id}"]`).click(); await wait(420);
    const is = await front(), file = id.split("/").at(-1);
    const own = await page.evaluate((id) => document.querySelector(`[data-pane="page:file:${id}"] .cm-content`)?.textContent, id);
    ok(is.tab.includes(file) && own, `${id} opens ${file}`, is);
    for (const [other, text] of texts) ok(text !== own, `${id} shows its own text, not that of ${other}`, own?.slice(0, 80));
    texts.set(id, own);
  }
});
await part("lists", async ({ page, wait, front, show, menu }) => {
  for (const [side, view] of [["right", "memory"], ["right", "personas"], ["right", "sessions"], ["right", "vaults"], ["left", "skills"]]) {
    await show(side, view);
    const rows = page.locator(`[data-view="${view}"] [role="row"]`), n = Math.min(await rows.count(), 6), seen = [];
    ok(n > 0, `${view} has rows`, n);
    for (let at = 0; at < n; at += 1) {
      const name = (await rows.nth(at).locator('[data-part="label"]').innerText()).trim();
      await rows.nth(at).click(); await wait(420);
      const is = await front();
      ok(is.tab.includes(name.slice(0, 14)) || is.text.includes(name), `${view}: “${name}” opens itself`, is);
      // A skill and a vault are named on the page, too, not only on the tab.
      if (view === "skills") ok(await page.locator(".lp-page h2").innerText() === name, `skills: the studio stands on “${name}”`, await page.locator(".lp-page h2").innerText());
      if (view === "vaults") ok(is.text.includes(name) || await page.getByLabel(`Search secrets in ${name}`).count() === 1, `vaults: the page is of “${name}”`, is.text);
      if (view === "memory" || view === "sessions") ok(is.text.includes(name) && !seen.includes(is.text), `${view}: “${name}” has its own words`, is.text.slice(0, 120));
      seen.push(is.text);
      await rows.nth(at).click({ button: "right" });
      await menu(`${view} “${name}”`, name);
    }
  }
  await show("right", "todos");
  const todos = page.locator(".w-todo"), says = await todos.first().locator(":scope > button").innerText(), box = todos.first().getByRole("checkbox");
  await todos.first().locator(":scope > button").click(); await wait(420);
  ok(!(await box.isChecked()), "a press on a todo's words ticks nothing", says);
  ok((await front()).text.includes(says), "and opens it", await front());
  await todos.first().locator("label, [data-scope='checkbox']").first().click({ position: { x: 7, y: 9 } }); await wait(250);
  ok(await box.isChecked(), "its box ticks it", says);
  await todos.nth(1).locator(":scope > button").click({ button: "right" }); await menu("a todo", await todos.nth(1).locator(":scope > button").innerText());
});
await part("menus", async ({ page, wait, show, menu }) => {
  const project = page.locator(".w-project-now[aria-current]");
  await project.click({ button: "right" }); const rows = await menu("the project's square", "lantern");
  ok(!rows.some((one) => /^Publish/.test(one)), "no Publish for a project that is out already", rows);
  const head = page.locator(".w-pane").first(), box = await head.boundingBox();
  await page.evaluate(() => window.whole.open("0:0")); await wait(600);
  const tab = page.locator(".w-tab[data-on]"); await tab.click({ button: "right" });
  const own = await menu("a tab"); ok(own.some((one) => /^Close the (other|\d)/.test(one)) && own.some((one) => /^(Unpin|Pin) its tab/.test(one)) && own.some((one) => /^Close the pane/.test(one)), "a tab's menu has Close, Pin and Close the others", own);
  const screen = page.locator(".w-pane .xterm").first(), at = await screen.boundingBox();
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2, { button: "right" }); const term = await menu("a terminal"); ok(term.some((one) => /^Split/.test(one)), "a terminal's menu is its pane's", term);
  const who = page.locator(".w-pane .w-pane-head, .w-pane .w-who").first();
  if (await who.count()) { await who.click({ button: "right", position: { x: 60, y: 10 } }); await menu("a pane's head"); }
  ok(box !== null, "a pane is there", box);
  for (const label of await page.locator('button[aria-label="More views"]').all()) { await label.click(); await menu("More views"); }
  for (const [side, view] of [["right", "updates"], ["right", "notices"], ["right", "memory"], ["left", "explorer"], ["left", "repos"], ["left", "skills"]]) {
    await show(side, view); await page.locator(`[data-view="${view}"] .w-head button[aria-label^="More for"]`).click(); await menu(`the dots of ${view}`);
  }
});
await part("title", async ({ page, wait, front, show }) => {
  await page.getByRole("button", { name: "Project not saved" }).click(); await wait(500);
  ok((await front()).tab.includes("Saving"), "Project not saved opens Saving", await front());
  await show("right", "notices");
  for (const name of ["Review the hosts", "Link the skills", "Shorten the memory", "Add an email address"]) {
    const card = page.locator('[data-view="notices"] .w-row');
    for (const row of await card.all()) { await row.click().catch(() => undefined); if (await page.getByRole("button", { name }).count()) break; }
    const button = page.getByRole("button", { name }); if (await button.count() === 0) { ok(false, `the notice with “${name}” is there`, name); continue; }
    await button.click(); await wait(300);
    ok(!/Too soon/.test(await page.locator("body").innerText()), `“${name}” goes at once, as it gives no right`, name);
    await wait(300); await page.evaluate(() => window.settings.put({ open: false })); await show("right", "notices");
  }
  const text = await page.locator("body").innerText();
  ok(!/\bforges?\b/i.test(text.replace(/forge\.example\.com/g, "")), "the word forge stands nowhere in the window", /.{30}\bforges?\b.{20}/i.exec(text)?.[0]);
}, "&heavy=0");
console.log(bad.length ? `FAIL signs ${bad.length} of ${pressed}` : `PASS signs ${pressed}`);
process.exit(bad.length ? 1 : 0);
