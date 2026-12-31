// PROTOTYPE (#10909), throwaway. Two checks for ever (attack 29): a slow scroll changes no box and no paint outside its own list, and an ask
// added or taken at 7 to 10 moves nothing that was in sight. Each is seen to find its planted fault first.
// `node one/calmlist.mjs [theme] [width] [height]`
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const [, , theme = "dark", w = "1440", h = "900"] = process.argv;
let bad = 0;
const ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad++; };

/** Every box and paint outside `list`, by a name that stays. */
const reader = () => {
  window.__read = (list) => {
    const area = document.querySelector(list)?.closest(".n-area, .w-view") ?? document.querySelector(list), all = new Map(), names = new Map();
    for (const el of document.querySelectorAll(".w-window *")) {
      // The list, its own bar and its foot; the terminal's letters, which go on by themselves; what turns.
      if (area?.contains(el) || el.closest(".xterm, svg") || el.getAnimations().length > 0) continue;
      const b = el.getBoundingClientRect(); if (b.width === 0) continue;
      const c = getComputedStyle(el), base = `${el.tagName}.${el.className?.baseVal ?? el.className}|${el.getAttribute("aria-label") ?? el.textContent.slice(0, 30)}`;
      const n = names.get(base) ?? 0; names.set(base, n + 1);
      all.set(`${base}#${n}`, [Math.round(b.x * 2), Math.round(b.y * 2), Math.round(b.width * 2), Math.round(b.height * 2), c.backgroundColor, c.color, c.borderColor, c.opacity, c.boxShadow, c.visibility].join());
    }
    return all;
  };
  window.__first = (list) => { window.__was = window.__read(list); };
  window.__differs = (list) => {
    const now = window.__read(list), was = window.__was, said = [];
    for (const [k, v] of was) if (!now.has(k)) said.push(`went: ${k}`); else if (now.get(k) !== v) said.push(`changed: ${k}`);
    for (const k of now.keys()) if (!was.has(k)) said.push(`came: ${k}`);
    return said.map((one) => one.slice(0, 110));
  };
};
async function scroll(page, list) {
  const box = await page.locator(list).first().boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + Math.min(box.height / 2, 200)); await page.waitForTimeout(2600);
  await page.evaluate((one) => window.__first(one), list);
  const said = new Set();
  for (const by of [3, -3]) for (let n = 0; n < 110; n++) {
    await page.mouse.wheel(0, by); await page.waitForTimeout(24);
    if (n % 5 === 4) for (const one of await page.evaluate((each) => window.__differs(each), list)) said.add(one);
  }
  return [...said];
}
const ASKS = '[data-view="asks"] .n-asks', CHATS = '[data-view="chats"] .w-scroll, [data-view="chats"] [role="treegrid"]';
async function scrolls(plant) {
  const { browser, page, errors } = await open({ query: `?theme=${theme}&bar=off${plant ? "&plant=scroll" : ""}`, width: Number(w), height: Number(h) });
  await page.evaluate(reader); if (!(await page.locator(ASKS).count())) { await page.evaluate(() => window.whole.showEnd("right", "asks")); await page.waitForTimeout(500); }
  const said = await scroll(page, ASKS);
  if (plant) ok(said.length > 0, `planted, the question over a chat goes by the scroll of Asks: found (${said[0] ?? "nothing"})`);
  else {
    ok(said.length === 0, `Asks, 330 px down and up by 3: nothing outside it changes ${JSON.stringify(said.slice(0, 5))}`);
    if (await page.locator(CHATS).count()) { const more = await scroll(page, (await page.locator('[data-view="chats"] .w-scroll').count()) ? '[data-view="chats"] .w-scroll' : '[data-view="chats"] [role="treegrid"]'); ok(more.length === 0, `Chats: nothing outside it changes ${JSON.stringify(more.slice(0, 5))}`); }
    ok(errors.length === 0, "no error");
  }
  await browser.close();
}
async function number(plant) {
  const { browser, page } = await open({ query: `?theme=${theme}&bar=off&plant=${plant ? "heads" : "none"}`, width: Number(w), height: Number(h) });
  if (!(await page.locator(ASKS).count())) { await page.evaluate(() => window.whole.showEnd("right", "asks")); await page.waitForTimeout(500); }
  await page.mouse.move(Number(w) / 2, Number(h) / 2); await page.waitForTimeout(1500);
  const n = () => page.evaluate(() => window.notices.q().asks.filter((one) => one.project === window.whole.get().project).length);
  const seen = () => page.evaluate((list) => { const box = document.querySelector(list), view = box.getBoundingClientRect(); return Object.fromEntries([...box.querySelectorAll("[data-ask], .n-head")].map((el) => [el.dataset.ask ?? `head ${el.textContent}`, el.getBoundingClientRect()]).filter(([, b]) => b.bottom > view.top && b.top < view.bottom).map(([k, b]) => [k, [Math.round(b.top), Math.round(b.height)]])); }, ASKS);
  // From eight, or whatever is there, down to seven by taking the last, then up to ten and down again.
  const said = [];
  const step = async (act, says) => {
    const was = await seen(); await act(); await page.waitForTimeout(1300); const now = await seen(), at = await n();
    for (const [k, b] of Object.entries(was)) if (now[k] && Math.abs(now[k][0] - b[0]) > 0) said.push(`${says}, now ${at}: ${k} by ${now[k][0] - b[0]} px`);
    for (const k of Object.keys(now)) if (k.startsWith("head") && !was[k]) said.push(`${says}, now ${at}: "${k}" came`);
  };
  const last = () => page.evaluate(() => { const mine = window.notices.q().asks.filter((one) => one.project === window.whole.get().project), rows = [...document.querySelectorAll('[data-view="asks"] .n-asks [data-ask]')].map((el) => el.dataset.ask); window.notices.withdraw([rows.at(-1) ?? mine.at(-1).id], "elsewhere"); });
  const more = () => page.evaluate(() => { const s = window.whole.get(); window.notices.add(window.notices.make("question", Object.values(s.chats).find((one) => one.project === s.project && one.state === "working").id)); });
  console.log(`   ${await n()} at first`);
  while ((await n()) > 7) await step(last, "one taken");
  for (let k = 0; k < 3; k++) await step(more, "one added");
  for (let k = 0; k < 3; k++) await step(last, "one taken");
  if (plant) ok(said.length > 0, `planted, headings by the number: found (${said[0] ?? "nothing"})`);
  else ok(said.length === 0, `asks added and taken between 7 and 10: nothing in sight moves ${JSON.stringify(said.slice(0, 5))}`);
  await browser.close();
}
await scrolls(true); await scrolls(false); await number(true); await number(false);
console.log(bad ? `${bad} not as it should be` : "PASS");
