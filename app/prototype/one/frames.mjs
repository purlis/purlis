// PROTOTYPE (#10909), throwaway: never merged. Attack 16 (159): `node one/frames.mjs [only]` reads every frame between a press and
// rest. A box may go from where it stood to where it rests, straight; standing anywhere else, for one frame, is a fault. What is
// new must first be drawn where it rests, unless an animation of its own carries it.
import { bars } from "./bars.mjs";
import { open } from "./look.mjs";
const only = process.argv[2];
const wait = (page, ms) => page.waitForTimeout(ms);
let bad = 0;
const WHAT = '[data-tab], .w-rest-tabs, .w-strip > [data-scope="button"], .w-tab-acts > *, .w-pane, .w-side, .w-work, .w-rests, .n-line, [data-ask], .w-view .w-row, .w-views button, .w-space-tab, [data-ws], .w-title button, .w-foot, .sf-row, .w-head h2';
const record = (page) => page.evaluate((WHAT) => {
  const ids = new WeakMap(); let next = 0;
  const all = () => { const now = new Map(); for (const one of document.querySelectorAll(WHAT)) { const r = one.getBoundingClientRect(); if (r.width === 0 || !one.checkVisibility({ opacityProperty: true }) || r.bottom < 0 || r.top > innerHeight) continue; if (!ids.has(one)) ids.set(one, ++next); let moves = false; for (let at = one; at && at !== document.body; at = at.parentElement) if (at.getAnimations().some((a) => a.effect.getKeyframes().some((k) => "transform" in k || "translate" in k || "scale" in k))) moves = true; now.set(ids.get(one), { x: r.left, y: r.top, w: r.width, moves, says: `${one.className?.split?.(" ")[0] ?? ""} ${(one.getAttribute("aria-label") ?? one.textContent ?? "").trim().slice(0, 34)}` }); } return now; };
  const frames = [all()]; let on = true;
  // Read after the frame's own layout and its observers: a message from the frame's end.
  const step = () => { if (!on) return; requestAnimationFrame(() => { const to = new MessageChannel(); to.port1.onmessage = () => { frames.push(all()); step(); }; to.port2.postMessage(0); }); };
  step();
  window.__ends = () => {
    on = false; const out = [], first = frames[0], last = frames.at(-1), seen = new Set(frames.flatMap((one) => [...one.keys()]));
    for (const id of seen) {
      const end = last.get(id), start = first.get(id); if (!end) continue;
      const born = frames.findIndex((one) => one.has(id));
      for (const key of ["x", "y", "w"]) for (let n = Math.max(1, born); n < frames.length; n += 1) {
        const at = frames[n].get(id); if (!at || at.moves) continue;
        const from = start ? start[key] : end[key], low = Math.min(from, end[key]) - 0.6, high = Math.max(from, end[key]) + 0.6;
        const third = at[key] < low || at[key] > high || (start && Math.abs(at[key] - from) > 0.6 && Math.abs(at[key] - end[key]) > 0.6);
        if (third) { out.push(`${end.says}: ${key} ${Math.round(from)}, ${Math.round(at[key])}, ${Math.round(end[key])} (frame ${n})`); break; }
      }
    }
    return { out, frames: frames.length };
  };
}, WHAT);
const press = async (page, says, act) => {
  if (only && !says.includes(only)) return;
  await wait(page, 500); await record(page);
  try { await act(); } catch (error) { bad += 1; console.log("BAD", says, "not pressed:", String(error).split("\n")[0]); }
  await wait(page, 900); const { out, frames } = await page.evaluate(() => window.__ends());
  if (out.length) bad += 1;
  console.log(out.length ? "BAD" : "ok ", `${says} (${frames} frames)`, out.length ? `${out.length}: ${out.slice(0, 5).join("; ")}` : "");
};
for (const [width, height] of [[1440, 900], [1024, 700]]) {
  const { browser, page, errors } = await open({ query: "?waiting=0", width, height });
  page.setDefaultTimeout(5000);
  const say = (one) => `${width}: ${one}`, name = (one) => page.getByRole("button", { name: one, exact: true }).first(), tab = (n) => page.locator(".w-tab [role=tab]").nth(n);
  const key = (one) => page.keyboard.press(one);
  await press(page, say("a tab at the back"), () => page.locator('.w-tab:not([data-on]) [role=tab]').first().click());
  await press(page, say("the last tab in sight"), () => page.locator(".w-tab [role=tab]").last().click());
  await press(page, say("the first tab"), () => tab(0).click());
  await press(page, say("cmd B"), () => key("Meta+b"));
  await press(page, say("cmd B again"), () => key("Meta+b"));
  await press(page, say("alt cmd B"), () => key("Alt+Meta+b"));
  await press(page, say("alt cmd B again"), () => key("Alt+Meta+b"));
  await press(page, say("cmd J"), () => key("Meta+j"));
  await press(page, say("cmd J again"), () => key("Meta+j"));
  for (const one of ["Search", "Chats", "Log", "Asks"]) await press(page, say(one), () => page.locator(`.w-window button[aria-label^="${one}"]`).first().click());
  await press(page, say("an ask arrives"), () => page.evaluate(() => { const one = window.notices.make("permission", window.notices.HIDDEN); window.notices.put((was) => ({ asks: [{ ...one, until: Date.now() + 60_000, since: Date.now() }, ...was.asks] })); }));
  // The card of a chat whose program is gone.
  await page.evaluate(() => { window.whole.open("0:29"); window.whole.set((s) => ({ rest: { ...s.rest, "0:29": "ended" } })); });
  await press(page, say("cmd B under an ended chat"), () => key("Meta+b"));
  await press(page, say("cmd B again under it"), () => key("Meta+b"));
  await press(page, say("another workspace"), () => key("Meta+2"));
  await press(page, say("back"), () => key("Meta+1"));
  if (errors.length) { bad += 1; console.log("BAD errors", errors.slice(0, 3)); }
  await browser.close();
}
if (!only) for (const [width, text] of [[1440, 13], [1440, 24], [1024, 13], [1024, 24]]) bad += await bars(width, text, width === 1440 && text === 13);
console.log(bad ? `FAIL ${bad}` : "PASS");
