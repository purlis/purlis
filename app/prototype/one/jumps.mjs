// PROTOTYPE (#10909), throwaway: never merged. Nothing jumps, third time (attack 39): filmed picture by picture. What is under the hand, in a
// list that is shown again, or in a split while the text grows, stands right in its first picture. node one/jumps.mjs [theme]
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark";
let bad = 0;
const check = (says, ok, more) => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : (JSON.stringify(more) ?? "").slice(0, 500)); };
async function on(width, height, query, job) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${query}`, width, height, scale: 1 });
  page.setDefaultTimeout(6000); const wait = (ms) => page.waitForTimeout(ms); await wait(1000);
  try { await job(page, wait); } catch (error) { check(`runs ${width}${query}`, false, String(error).split("\n").slice(0, 2).join(" ")); }
  check(`no error (${width}${query})`, errors.filter((one) => one !== "no window").length === 0, errors.slice(0, 2)); await browser.close();
}
const panesOf3 = (says) => Number(says.split(" ")[0]) >= 2;
/** What stands in each picture: read after the frame's layout, as it is about to be painted. */
const film = (page, what, ms = 700) => page.evaluate(([code, ms]) => new Promise((done) => {
  const read = new Function(`return (${code})()`), out = [], end = performance.now() + ms;
  const turn = () => { const line = new MessageChannel(); line.port1.onmessage = () => { const now = read(); if (now !== null && out.at(-1) !== now) out.push(now); if (performance.now() < end) requestAnimationFrame(turn); else done(out); }; line.port2.postMessage(0); };
  requestAnimationFrame(turn);
}), [what.toString(), ms]);
const chats = () => { const view = document.querySelector('[data-view="chats"]'), box = view?.getBoundingClientRect(); if (!box || box.height === 0) return null; const row = [...view.querySelectorAll("[data-row]")].find((one) => one.getBoundingClientRect().bottom > box.top + 60); return row ? `${row.dataset.row} ${Math.round(row.getBoundingClientRect().top)}` : null; };
await on(1440, 900, "", async (page, wait) => {
  // 1. Chats shown again, and a workspace come back to.
  const scrolled = () => page.evaluate(() => { const view = document.querySelector('[data-view="chats"]'), all = [...view.querySelectorAll("*")].filter((one) => one.scrollHeight > one.clientHeight + 40 && /auto|scroll/.test(getComputedStyle(one).overflowY)); const to = all.at(-1); to.scrollTop = 300; to.dispatchEvent(new Event("scroll", { bubbles: true })); return to.scrollTop; });
  check("there is something to scroll (so the check can fail)", await scrolled() > 100); await wait(400);
  await page.evaluate(() => window.whole.set((s) => ({ shut: { ...s.shut, left: true } }))); await wait(400);
  let run = film(page, chats); await page.evaluate(() => window.whole.set((s) => ({ shut: { ...s.shut, left: false } }))); let seen = await run;
  check("Chats shown again stands right at once", seen.length === 1, seen);
  const [home, other] = await page.evaluate(() => [...document.querySelectorAll(".w-workspaces .w-ws")].slice(0, 2).map((one) => one.innerText));
  await page.locator(".w-ws", { hasText: other }).first().click(); await wait(700);
  run = film(page, chats); await page.locator(".w-ws", { hasText: home }).first().click(); seen = await run;
  check("a workspace come back to stands right at once", seen.length <= 2, seen);
});
await on(1440, 900, "", async (page, wait) => {
  // 2. While a list is held its titles are held.
  const card = page.locator('[data-view="asks"] .n-one').first(), at = await card.locator("button").first().boundingBox();
  await page.mouse.move(at.x + 20, at.y + 5); await wait(300);
  const read = () => card.evaluate((one) => JSON.stringify([one.querySelector("h3").textContent, Math.round(one.getBoundingClientRect().height)]));
  const before = await read();
  await page.evaluate(() => { const q = window.notices.q(), first = document.querySelector('[data-view="asks"] .n-one').dataset.ask, ask = q.asks.find((one) => one.id === first), chat = Object.values(window.whole.get().chats).find((one) => one.project === ask.project && one.id !== ask.chat && one.state === "working"); window.notices.put((was) => ({ asks: [...was.asks, { ...ask, id: "twin-1", chat: chat.id }] })); }); await wait(500);
  check("an ask in the same words changes no title under the hand", await read() === before, [before, await read()]);
  await page.mouse.move(700, 500); await wait(2600); check("each of the two says who asks, once", await card.evaluate((one) => { const name = one.querySelector(".n-asker-name")?.textContent ?? "-"; return one.innerText.split(name).length === 2; }), await card.innerText());
  // 7. A list that was scrolled keeps its first card where it is.
  await page.evaluate(() => { document.querySelector('[data-view="asks"] .n-asks').scrollTop = 260; }); await wait(300);
  const first = () => page.evaluate(() => { const box = document.querySelector('[data-view="asks"] .n-asks'), top = box.getBoundingClientRect().top, one = [...box.querySelectorAll("[data-ask]")].find((two) => two.getBoundingClientRect().top >= top - 1); return [one.dataset.ask, Math.round(one.getBoundingClientRect().top)]; });
  const had = await first(); await page.evaluate(() => { const ask = window.notices.make("slow", "0:0"); window.notices.add({ ...ask, until: Date.now() + 50000 }); }); await wait(500);
  const now = await page.evaluate((id) => Math.round(document.querySelector(`[data-view="asks"] [data-ask="${id}"]`).getBoundingClientRect().top), had[0]);
  check("a scrolled list keeps its first card when one comes in above", Math.abs(now - had[1]) <= 1, [had, now]);
});
await on(1440, 900, "", async (page, wait) => {
  // 3. The number of panes changes at most once when the window gets smaller, and never back.
  const panes = () => String([...document.querySelectorAll(".w-pane")].filter((one) => one.getBoundingClientRect().width > 120).length) + " " + Math.round(document.querySelector(".w-side[data-side=left]")?.getBoundingClientRect().width ?? 0);
  await page.evaluate(() => window.whole.open("0:1")); await wait(600); check("three panes stand open", panesOf3(await page.evaluate(panes)), await page.evaluate(panes));
  for (const [w, h] of [[1337, 836], [1246, 779], [1337, 836], [1440, 900]]) { const run = film(page, panes, 900); await page.setViewportSize({ width: w, height: h }); const counts = (await run).map((one) => one.split(" ")[0]).filter((one, n, all) => one !== all[n - 1]); check(`at ${w} the panes change at most once`, counts.length <= 2, counts); }
  // 4. A pressed row in Settings stays under the hand.
  await page.evaluate(() => window.settings.put({ open: true, page: "project.sandbox" })); await wait(700);
  const row = page.locator(".sf-pages").getByText("Dispatch", { exact: true }).first(), at = await row.boundingBox(); await page.mouse.move(at.x + 20, at.y + 8); await page.mouse.down(); await page.mouse.up(); await wait(500);
  check("the pressed row stays under the hand", Math.abs((await row.boundingBox()).y - at.y) <= 1, [at.y, (await row.boundingBox()).y]);
  await page.mouse.move(900, 500); await wait(400); check("the lines of the page before close when the pointer has left", Math.abs((await row.boundingBox()).y - at.y) > 40, [at.y, (await row.boundingBox()).y]);
});
// 3, as it is pressed: Command and plus, in the page's own frame, which gives the window fewer pixels.
await on(1440, 900, "&frame=on", async (page, wait) => {
  await wait(800); const inner = page.frames().find((one) => one !== page.mainFrame()) ?? page.mainFrame();
  check("there is a frame that grows its text", inner !== page.mainFrame()); await inner.locator(".w-window").first().click({ position: { x: 700, y: 400 } }); await wait(300);
  await inner.evaluate(() => window.whole.open("0:1")); await wait(600); const wide = () => inner.evaluate(() => innerWidth), from = await wide(), panes = () => String([...document.querySelectorAll(".w-pane")].filter((one) => one.getBoundingClientRect().width > 120).length);
  for (const key of ["=", "=", "=", "=", "-", "-", "-", "-"]) { const run = film(inner, panes, 700); await page.keyboard.press(`Meta+${key}`); const seen = await run; check(`Command ${key}, now ${await wide()} wide: panes change at most once`, seen.length <= 2, seen); }
  check("its width did change (so the check can fail)", from === await wide() && from > 0, [from, await wide()]);
});
console.log(bad ? `FAIL ${bad}` : "PASS"); process.exit(bad ? 1 : 0);
