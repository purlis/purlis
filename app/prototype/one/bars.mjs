// PROTOTYPE (#10909), throwaway: never merged. A bar at a list's foot never changes the list (187). Each list is scrolled pixel by pixel through
// its whole height, two frames at each stop: the bar changes at most once for each row that waits, never back, and at rest nothing changes for a
// second. `node one/bars.mjs [1440|1024] [13|24]`. The prototype has no text size, so 24 is put on by hand. frames.mjs runs it too.
import { open } from "./look.mjs";
const go = ([list, bar]) => (async () => {
  const frame = () => new Promise(requestAnimationFrame), foot = () => { const one = document.querySelector(bar); return one && one.innerText.trim() ? one.innerText.trim().replace(/\d+ ?(s|min)( left)?/g, "time").replace(/\s+/g, " ") : ""; };
  const root = document.querySelector(list), box = root?.querySelector('[data-in-part] [data-scope="tree"][data-part="body"]') ?? root; if (!box) return { none: true };
  box.scrollTop = 0; for (let n = 0; n < 4; n += 1) await frame();
  const size = () => `${box.clientHeight}/${root.clientHeight}`, high = box.scrollHeight - box.clientHeight, said = [[0, foot()]], sizes = new Set([size()]), stuck = [];
  for (let at = 1; at <= high; at += 1) {
    box.scrollTop = at; await frame(); await frame();
    const now = foot(); if (now !== said.at(-1)[1]) said.push([at, now]); sizes.add(size()); if (Math.abs(box.scrollTop - at) > 1) stuck.push(at);
  }
  let restless = 0; const stops = said.slice(1).flatMap(([at]) => [at - 1, at]).slice(-8);
  for (const at of stops) { box.scrollTop = at; await frame(); await frame(); await frame(); let had = foot(), had2 = size(); const end = performance.now() + 1000; while (performance.now() < end) { await frame(); if (foot() !== had || size() !== had2) { restless += 1; had = foot(); had2 = size(); } } }
  return { high, said, sizes: [...sizes], stuck: stuck.length, restless, rested: stops.length };
})();
export async function bars(width, text, planted = true) {
  let bad = 0; const check = (says, ok, more) => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", `bars ${width}, text ${text}: ${says}`, JSON.stringify(more ?? "").slice(0, 420)); };
  const { browser, page, errors } = await open({ query: "?bar=off&waiting=0", width, height: width < 1200 ? 700 : 900 }); page.setDefaultTimeout(8000);
  if (text > 13) await page.addStyleTag({ content: `html { --t12: ${text}px !important; --t13: ${text}px !important; --l16: ${text + 8}px !important; --l20: ${text + 8}px !important; } .w-window { font-size: ${text}px !important; }` });
  const one = async (says, list, bar, most) => {
    await page.mouse.move(width / 2, 690); await page.waitForTimeout(300); const it = await page.evaluate(go, [list, bar]); if (it.none || it.high < 40) return check(`${says}: it scrolls`, false, it);
    const counts = it.said.map(([, words]) => Number(words.match(/^\d+/)?.[0] ?? 0)), back = counts.some((n, at) => at && n > counts[at - 1]);
    return check(`${says}: ${it.high} px, ${it.said.length - 1} changes, never back, one size, ${it.rested} rests of a second`, it.said.length - 1 <= most && !back && it.sizes.length === 1 && it.stuck === 0 && it.restless === 0 && it.said.length > 1, { changes: it.said.slice(0, 12), sizes: it.sizes, stuck: it.stuck, restless: it.restless });
  };
  const chats = '[data-view="chats"] .w-scroll', foot = '[data-view="chats"] > .n-below', waits = await page.evaluate(() => Object.values(window.whole.get().chats).filter((c) => c.state === "needs").length);
  if (width < 1200) { await page.evaluate(() => window.whole.set((s) => ({ shut: { ...s.shut, left: false } }))); await page.waitForTimeout(400); }
  for (let n = 0; n < 8; n += 1) { const row = page.locator('[data-view="chats"] [role="row"][aria-expanded="false"]').first(); if (!await row.count()) break; await row.focus(); await page.keyboard.press("ArrowRight"); await page.waitForTimeout(150); }
  await one("the chats", chats, foot, waits + 1);
  if (planted) {
    const css = await page.addStyleTag({ content: '[data-view="chats"] > .n-below { position: static !important; }' }), it = await page.evaluate(go, [chats, foot]);
    check("planted: a bar that takes its room from the list is seen", !it.none && (it.sizes.length > 1 || it.restless > 0), { sizes: it.sizes, changes: it.said?.length - 1, restless: it.restless }); await css.evaluate((el) => el.remove());
  }
  await page.evaluate(() => {
    const id = document.querySelector(".w-pane[data-front]").dataset.pane, kinds = ["question", "permission", "owners", "question", "small", "permission", "question", "owners"];
    window.notices.put({ asks: [], ended: [], turned: {} }); kinds.forEach((kind, at) => window.notices.add({ ...window.notices.make(kind, id), id: `bar-${at}`, short: `Ask ${at + 1}`, until: undefined })); window.notices.put({ turned: Object.fromEntries(kinds.map((_, at) => [`bar-${at}`, true])) }); window.whole.showEnd("right", "asks");
  }); await page.waitForTimeout(700);
  await one("the asks", '[data-view="asks"] .n-asks', '[data-view="asks"] .n-below', 10);
  await page.evaluate(() => window.whole.set((s) => ({ shut: { ...s.shut, right: true } }))); await page.waitForTimeout(400); await page.locator(".w-pane[data-front] [data-opens]").first().click(); await page.waitForTimeout(500);
  await one("a pane's card", ".n-over .n-asks", ".n-over .n-below", 10);
  await page.screenshot({ path: `shots/bars-${width}-${text}.png` }); check("no error", errors.length === 0, errors.slice(0, 3)); await browser.close(); return bad;
}
if (process.argv[1].endsWith("bars.mjs")) { const bad = await bars(Number(process.argv[2] ?? 1440), Number(process.argv[3] ?? 13)); console.log(bad ? `FAIL ${bad}` : "PASS"); }
