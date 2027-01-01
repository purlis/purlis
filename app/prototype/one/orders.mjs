// PROTOTYPE (#10909), throwaway. Words never go where nobody sent them (attack 43): on a slowed page an ask is answered with a double Return,
// then the next one is written at once. Nothing of it may be sent to a chat's terminal. Run: node one/orders.mjs [rounds] [fallsback]
// `fallsback` is the planted fault, the old rule: then the count must not be 0.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const rounds = Number(process.argv[2] ?? 15), plant = process.argv[3];
const { browser, page, errors } = await open({ query: `?bar=off&theme=dark${plant ? `&plant=${plant}` : ""}`, width: 1440, height: 900, scale: 1 });
page.setDefaultTimeout(8000);
const cdp = await page.context().newCDPSession(page);
let sent = 0, astray = 0, done = 0; const where = [];
for (let n = 0; n < rounds; n += 1) {
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: 1 });
  if (n) await page.reload();
  await page.locator('[data-view="asks"] [data-ask]').first().waitFor();
  await page.waitForTimeout(300);
  await page.locator(".w-pane[data-front] .n-term textarea").first().focus(); await page.keyboard.type("x"); await page.keyboard.press("Backspace");
  await page.evaluate(() => window.notices.put((q) => ({ turned: { ...q.turned, "permission-2": true } })));
  const card = page.locator('[data-view="asks"] [data-ask="permission-2"]'); await card.scrollIntoViewIfNeeded();
  const yes = card.locator("[data-yes]").first(); await yes.waitFor(); await page.waitForTimeout(1750);
  await yes.focus(); await cdp.send("Emulation.setCPUThrottlingRate", { rate: 6 });
  await page.keyboard.press("Enter"); await page.keyboard.press("Enter");
  // As the next answer is written: a moment, its words, Return.
  await page.waitForTimeout(450 + (n % 5) * 120);
  await page.keyboard.type("Half up", { delay: 25 }); await page.keyboard.press("Enter");
  await page.waitForTimeout(500);
  const is = await page.evaluate(() => ({ told: [...document.querySelectorAll(".w-pane .n-term .xterm-rows")].map((one) => one.textContent).join("\n"), on: document.activeElement?.closest(".n-term") ? "a terminal" : document.activeElement?.closest('[data-view="asks"]') ? "the list" : document.activeElement?.tagName, wrote: JSON.stringify(window.whole.get().wrote ?? {}), yes: !window.notices.q().asks.some((one) => one.id === "permission-2") }));
  done += Number(is.yes); if (/Half up/.test(is.wrote)) sent += 1; if (/Half up/.test(is.told)) astray += 1; where.push(is.on);
}
await browser.close();
console.log(`${rounds} double Returns: the yes counted ${done} times, words sent to a terminal ${sent}, shown there ${astray}; the keyboard ended on ${[...new Set(where)].join(", ")}; errors ${errors.length}`);
const good = plant ? sent > 0 : sent === 0 && astray === 0 && done === rounds && errors.length === 0;
console.log(`${good ? "PASS" : "FAIL"} orders${plant ? ` (planted: ${plant}, must count)` : ""}`);
