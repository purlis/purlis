// PROTOTYPE (#10909), throwaway. One broken ask is one row (attack 43, S1), and one count everywhere after Resume (S6).
// Run: node one/oneask.mjs
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const bad = [], ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: "?theme=dark", width: 1440, height: 900, scale: 1 });
page.setDefaultTimeout(9000);
const counts = () => page.evaluate(() => ({ hand: document.querySelector(".w-hand span")?.textContent, asks: [...document.querySelectorAll("h2")].map((one) => /^Asks, (\d+) waiting/.exec(one.textContent)?.[1]).find(Boolean), back: document.querySelectorAll('[data-view="asks"] [data-back]').length, real: window.notices.q().asks.length, drawn: document.querySelectorAll('[data-view="asks"] [data-ask]').length, broke: /could not be drawn/.test(document.body.innerText) }));
try {
  await page.waitForTimeout(900);
  const before = await counts(); ok(before.hand === before.asks && Number(before.hand) === before.drawn, `at the start ${JSON.stringify(before)}`);
  await page.evaluate(() => window.notices.put({ turned: { ...window.notices.q().turned, "stopped-1": true } }));
  const stopped = page.locator('[data-view="asks"] [data-ask="stopped-1"]'); await stopped.scrollIntoViewIfNeeded(); await page.waitForTimeout(1900);
  await stopped.getByRole("button", { name: "Resume" }).first().click();
  for (const ms of [300, 1500, 4000, 6000]) { await page.waitForTimeout(ms); const is = await counts(); ok(is.hand === is.asks && Number(is.hand) === is.drawn + is.back, `after Resume, ${ms} ms on: ${JSON.stringify(is)}`); }
  // Two that are alike and whose chat is gone, and one with nothing in it.
  await page.evaluate(() => { const all = window.notices.q().asks, one = all.find((ask) => ask.command); window.notices.put({ asks: [...all, ...["a", "b"].map((n) => ({ ...one, id: `lost-${n}`, chat: "9:9" })), { ...one, id: "lost-c", chat: null, short: undefined, command: undefined, q: undefined }] }); });
  await page.waitForTimeout(700); let is = await counts(); ok(!is.broke && is.drawn >= 5, `three broken asks are three rows: ${JSON.stringify(is)}`);
  await page.evaluate(() => window.notices.put({ asks: window.notices.q().asks.filter((one) => !one.id.startsWith("lost-")) }));
  await page.reload(); await page.waitForTimeout(900);
  await page.getByRole("button", { name: "Try", exact: true }).click(); await page.getByRole("button", { name: /^500 chats, 120 asks/ }).click();
  await page.waitForTimeout(3500); is = await counts(); ok(!is.broke && is.real > 100 && is.drawn > 5, `500 chats, 120 asks: ${JSON.stringify(is)}`);
} catch (error) { ok(false, `broke off: ${String(error).slice(0, 300)}`); }
ok(errors.length === 0, `errors ${errors.length}: ${errors.slice(0, 2).join(" | ").slice(0, 900)}`);
await browser.close();
console.log(bad.length ? `FAIL oneask: ${bad.length}` : "PASS oneask");
