// PROTOTYPE (#10909), throwaway. Under the hand nothing moves (attack 45): after an answer by the pointer no list scrolls, what comes into Log, Notices and Chats
// waits while the hand is there, and a list keeps its place. Run: node one/hands.mjs [theme] [folder for pictures]
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", pics = process.argv[3], bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 300)); if (!is) bad.push(says); };
async function on(name, width, height, job) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width, height, scale: 1 }); page.setDefaultTimeout(15000); const wait = (ms) => page.waitForTimeout(ms); await wait(900);
  try { await job(page, wait); } catch (error) { ok(false, `${name} runs`, String(error).slice(0, 260)); }
  ok(errors.length === 0, `${name}: errors ${errors.length}`, errors[0]); await browser.close();
}
const tops = (page, view, attr) => page.evaluate(([view, attr]) => Object.fromEntries([...document.querySelectorAll(`[data-view="${view}"] [${attr}]`)].filter((one) => one.getBoundingClientRect().height > 0).map((one) => [one.getAttribute(attr), Math.round(one.getBoundingClientRect().top)])), [view, attr]);
const moved = (was, now) => Object.keys(was).filter((id) => id in now && Math.abs(was[id] - now[id]) > 1).map((id) => `${id} ${was[id]} to ${now[id]}`);
for (const [width, height, from] of [[1440, 640, 0], [1440, 640, 100], [1440, 640, 220], [1024, 700, 100]]) for (const words of ["Dismiss", "Resume", "Save again"]) await on(`${words} at ${width}, ${from}`, width, height, async (page, wait) => {
  const list = page.locator('[data-view="asks"] .n-asks'); await list.evaluate((one, to) => { one.scrollTop = to; }, from); await wait(2100);
  const button = list.getByRole("button", { name: words, exact: true }).first(), at = await button.boundingBox(), view = await list.boundingBox();
  const y = Math.min(at.y + at.height * 0.7, view.y + view.height - 6); await page.mouse.move(at.x + at.width / 2, y); await wait(2000);
  const was = Object.fromEntries(Object.entries(await tops(page, "asks", "data-ask")).filter(([, top]) => top <= y)), scroll = await list.evaluate((one) => one.scrollTop); await page.mouse.down(); await page.mouse.up();
  let worst = []; for (let n = 0; n < 20; n += 1) { await wait(200); const now = moved(was, await tops(page, "asks", "data-ask")); if (now.length > worst.length) worst = now; }
  const under = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest("button")?.innerText ?? "", [at.x + at.width / 2, y]);
  ok(worst.length === 0 && !/^(Allow|Deny)/.test(under) && await list.evaluate((one) => one.scrollTop) === scroll, `${width}, ${from}: after "${words}" by the pointer nothing slides, and no other answer is under it`, { worst, under, scroll: [scroll, await list.evaluate((one) => one.scrollTop)] });
});
await on("lists", 1440, 900, async (page, wait) => {
  const rows = () => page.evaluate(() => [...document.querySelectorAll('[aria-label="Attention"] :is([role="row"], .w-row)')].map((one) => [one.innerText.slice(0, 40), Math.round(one.getBoundingClientRect().top)]));
  const same = (was, now) => was.every(([says, top]) => now.some(([two, at]) => two === says && Math.abs(at - top) <= 1));
  for (const [icon, name, come] of [["Log", "Log", () => window.whole.set((s) => ({ past: [{ at: Date.now(), says: "A test line", project: s.project }, ...s.past] }))], ["Notices", "Notices", () => window.ways.leftBy.put([20, ...window.ways.leftBy.get()])]]) {
    await page.locator('[aria-label="Attention"]').locator("..").getByRole("button", { name: new RegExp(`^${icon}`) }).first().click(); await wait(500);
    const first = page.locator('[aria-label="Attention"] :is([role="row"], .w-row)').first(), at = await first.boundingBox(); await page.mouse.move(at.x + 60, at.y + 14); await wait(1100);
    const was = await rows(); await page.evaluate(come); await wait(400); const now = await rows(), says = await page.locator('[aria-label="Attention"] .w-new').allInnerTexts();
    ok(was.length > 0 && same(was, now) && says.join() === "1 new", `${name}: what comes in waits for the hand, and the heading says so`, { was: was.slice(0, 2), now: now.slice(0, 2), says });
    if (pics) await page.screenshot({ path: `${pics}/hand-${name}.png` }); await page.mouse.move(700, 500); await wait(1500);
    ok((await rows()).length > was.length && await page.locator(".w-new").count() === 0, `${name}: with the hand gone it comes`, (await rows()).length);
  }
  const row = page.locator('[data-view="chats"] [data-row]').nth(3), at = await row.boundingBox(); await page.mouse.move(at.x + 80, at.y + 14); await wait(1100);
  const was = await tops(page, "chats", "data-row");
  await page.evaluate(() => window.whole.set((s) => { const old = s.chats["0:1"], id = "0:test"; return { chats: { [id]: { ...old, id, name: "A test chat", from: undefined, state: "working" }, ...s.chats }, order: [id, ...s.order] }; })); await wait(500);
  const now = await tops(page, "chats", "data-row"); ok(moved(was, now).length === 0 && !("0:test" in now) && await page.locator('[data-view="chats"] .w-new').count() === 1, "Chats: what comes in waits for the hand", moved(was, now));
  if (pics) await page.screenshot({ path: `${pics}/hand-chats.png` }); await page.locator('[data-view="chats"] .w-new').click(); await wait(300); ok("0:test" in await tops(page, "chats", "data-row"), "Chats: a press on 1 new shows it");
});
await on("places", 1440, 640, async (page, wait) => {
  const scroll = (view, to) => page.evaluate(([view, to]) => { const all = [...document.querySelectorAll(`[data-view="${view}"] *`)].filter((one) => one.scrollHeight > one.clientHeight + 30 && /auto|scroll/.test(getComputedStyle(one).overflowY)), box = all.at(-1); if (to !== null) box.scrollTop = to; return Math.round(box?.scrollTop ?? -1); }, [view, to]);
  await wait(400); const had = await scroll("chats", 150); await wait(400); ok(had > 100, "Chats can be scrolled, the chosen chat out of sight", had);
  await page.evaluate(() => window.whole.set((s) => ({ shut: { ...s.shut, left: true } }))); await wait(400); await page.evaluate(() => window.whole.set((s) => ({ shut: { ...s.shut, left: false } }))); await wait(500);
  ok(Math.abs(await scroll("chats", null) - had) <= 1, "Chats hidden and shown stands where it stood", [had, await scroll("chats", null)]);
  const names = await page.evaluate(() => [...document.querySelectorAll(".w-workspaces .w-ws")].slice(0, 2).map((one) => one.innerText)); for (const one of [names[1], names[0]]) { await page.locator(".w-ws", { hasText: one }).first().click(); await wait(700); }
  ok(Math.abs(await scroll("chats", null) - had) <= 1, "another workspace and back: Chats stands where it stood", [had, await scroll("chats", null)]);
  const most = await scroll("asks", 9999); await wait(300); const memory = page.locator('[aria-label="Attention"]').getByRole("button", { name: /Memory/ }).first(); await memory.click(); await wait(600); await memory.click().catch(() => {}); await wait(600);
  ok(most > 20 && Math.abs(await scroll("asks", null) - most) <= 1, "Memory opened and closed: Asks stands where it stood", [most, await scroll("asks", null)]);
});
console.log(bad.length ? `FAIL hands ${bad.length}` : "PASS hands");
