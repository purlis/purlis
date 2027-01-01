// PROTOTYPE (#10909), throwaway. Attack 55, nothing jumps: after an answer by the pointer every row keeps its place for 4 s; no button of a head comes in
// where another one stood; one width, one window; Asks keeps its place when Memory shuts and opens; ten asks at once move nothing in sight.
// Run: node one/still55.mjs [theme] [folder for pictures]; PLANT=opens has to fail the first. ONLY=1..5 runs one part.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", pics = process.argv[3], only = process.env.ONLY, bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 420)); if (!is) bad.push(says); };
async function part(n, run, width = 1440) {
  if (only && only !== String(n)) return;
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${process.env.PLANT ? `&plant=${process.env.PLANT}` : ""}`, width, height: 900, scale: 1 }); page.setDefaultTimeout(9000); await page.waitForTimeout(1000);
  try { await run(page, (ms) => page.waitForTimeout(ms)); } catch (error) { ok(false, `${n} runs`, String(error).slice(0, 260)); }
  ok(errors.filter((one) => one !== "no window").length === 0, `${n} no error`, errors[0]); await browser.close();
}
const rows = (page) => page.evaluate(() => Object.fromEntries([...document.querySelectorAll('.w-side [data-view="asks"] [data-ask]')].map((one) => [one.dataset.ask, `${Math.round(one.getBoundingClientRect().top)}/${Math.round(one.getBoundingClientRect().height)}`])));
await part(1, async (page, wait) => {
  for (const says of ["Don't push", "Dismiss", "Resume", "Keep", "Deny"]) {
    const it = page.locator('.w-side [data-view="asks"] [data-ask]').getByRole("button", { name: says, exact: true }).first();
    if (!await it.count() || !await it.isVisible()) { console.log("   no such answer in sight:", says); continue; }
    const at = await it.boundingBox(); await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2); await wait(2100); const id = await it.evaluate((el) => el.closest("[data-ask]").dataset.ask), was = await rows(page); delete was[id]; await page.mouse.down(); await wait(60); await page.mouse.up();
    const moved = []; for (let n = 0; n < 20; n += 1) { await wait(200); const now = await rows(page); for (const one of Object.keys(was)) if (now[one] !== undefined && now[one] !== was[one]) moved.push(`${one} ${was[one]} to ${now[one]} after ${(n + 1) * 200}`); if (moved.length) break; }
    ok(moved.length === 0, `1 after "${says}" by the pointer every row keeps its place for 4 s`, moved);
  }
  const shut = () => page.evaluate(() => [...document.querySelectorAll('.w-side [data-view="asks"] [data-ask]')].map((one) => one.getBoundingClientRect().height)); const before = await shut(); await page.mouse.move(700, 500); await wait(4200); const then = await shut();
  ok(JSON.stringify(before) !== JSON.stringify(then), "1 when the hand has left, the list puts itself in order and the next one opens", [before, then]);
});
await part(2, async (page, wait) => {
  const ids = await page.evaluate(() => [...document.querySelectorAll(".w-pane[data-pane]")].map((one) => one.dataset.pane).filter((id) => !id.startsWith("page:")));
  const places = (id) => page.evaluate((id) => { const pane = document.querySelector(`.w-pane[data-pane="${id}"]`), head = pane.querySelector(".w-pane-head") ?? document.querySelector(".w-tab-acts"); return Object.fromEntries([...head.querySelectorAll(".n-bell button, .w-new-files, .w-pane-buttons button")].filter((one) => one.getBoundingClientRect().width > 0 && !one.closest("h2")).map((one) => [(one.getAttribute("aria-label") ?? one.textContent).replace(/^Needs you.*/, "hand").replace(/\d+ files?/, "files").replace(/^More for.*/, "more"), [Math.round(one.getBoundingClientRect().left), Math.round(one.getBoundingClientRect().right)]])); }, id);
  for (const id of ids) {
    const all = {}; for (const state of ["idle", "working", "needs", "stuck", "failed", "waiting", "ended"]) { await page.evaluate(([id, state]) => window.whole.set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state } } })), [id, state]); await wait(250); all[state] = await places(id); if (pics && id === ids[0] && ["idle", "working"].includes(state)) await page.screenshot({ path: `${pics}/55-head-${state}.png` }); }
    const faults = []; for (const a in all) for (const b in all) for (const [one, [l, r]] of Object.entries(all[a])) for (const [two, [l2, r2]] of Object.entries(all[b])) { if (one === two ? one !== "files" && one !== "hand" && l !== l2 : Math.min(r, r2) - Math.max(l, l2) > 2) faults.push(`${a}: ${one} ${l}-${r}, ${b}: ${two} ${l2}-${r2}`); }
    ok(Object.keys(all.working).includes("Stop") && faults.length === 0, `2 in the head of ${id} no button stands where another one stood, in seven states`, [all.idle, all.working, faults.slice(0, 3)]);
  }
});
await part(3, async (page, wait) => {
  const more = () => page.evaluate(() => { const chats = Object.values(window.whole.get().chats).filter((one) => one.project === window.whole.get().project && !one.id.startsWith("page:")).slice(0, 10); for (const one of chats) window.notices.add(window.notices.make("permission", one.id)); });
  const cards = () => page.evaluate(() => [...document.querySelectorAll('.w-side [data-view="asks"] [data-ask]')].filter((one) => one.querySelector(".w-answers")).map((one) => one.dataset.ask)), first = await cards(); await page.mouse.move(700, 500); await more(); await wait(1200); const then = await cards(); ok(first.length > 0 && first.every((id) => then.includes(id)), "3 at the top of the list too every card stays a card", [first, then]);
  const list = page.locator('.w-side [data-view="asks"] .n-asks'); await list.evaluate((el) => { el.scrollTop = 150; }); await wait(300); ok(await list.evaluate((el) => el.scrollTop) === 150, "3 the list is scrolled, so the check can fail"); await page.mouse.move(700, 500); await wait(3200); const inSight = async () => { const all = await rows(page), box = await list.boundingBox(); return Object.fromEntries(Object.entries(all).filter(([, at]) => { const top = Number(at.split("/")[0]); return top > box.y && top < box.y + box.height - 20; })); }, was = await inSight();
  await more(); await wait(1500); const now = await rows(page), moved = Object.keys(was).filter((id) => now[id] !== was[id]).map((id) => `${id} ${was[id]} to ${now[id]}`);
  ok(Object.keys(was).length > 1 && moved.length === 0, "3 ten asks at once leave what is in sight as it was", moved);
});
await part(4, async (page, wait) => {
  const open = () => page.evaluate(() => JSON.stringify(window.whole.get().shut)), at = {}; for (const wide of [1440, 1300, 1180, 1080, 980, 860, 760]) { await page.setViewportSize({ width: wide, height: 900 }); await wait(250); at[wide] = await open(); } const back = []; for (const wide of [860, 980, 1080, 1180, 1300, 1440]) { await page.setViewportSize({ width: wide, height: 900 }); await wait(250); const now = await open(); if (now !== at[wide]) back.push(`${wide}: ${at[wide]} became ${now}`); }
  ok(back.length === 0, "4 one width gives one window, smaller and back", back);
});
await part(5, async (page, wait) => {
  await page.evaluate(() => window.whole.showEnd("right", "memory")); await wait(700); const list = page.locator('.w-side [data-view="asks"] .n-asks'), top = () => list.evaluate((el) => el.scrollTop); const faults = [];
  for (const to of [100, 150, 300]) { await list.evaluate((el, to) => { el.scrollTop = to; }, to); await wait(300); const was = await top(); const before = await page.evaluate(() => window.whole.get().right); await page.evaluate(() => window.whole.set((s) => ({ right: { ...s.right, low: null } }))); await wait(500); await page.evaluate((right) => window.whole.set({ right }), before); await wait(600); const now = await top(); if (Math.abs(now - was) > 1 || was === 0) faults.push(`${was} became ${now}`); }
  ok(faults.length === 0, "5 Asks goes back to its place when Memory shuts and opens", faults);
});
console.log(bad.length ? `FAIL still55 ${bad.length}` : "PASS still55");
