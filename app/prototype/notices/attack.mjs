// PROTOTYPE (#10907), throwaway: never merged. Every answer of every kind of ask pressed twice, by
// click, Enter and Space, in the list and in a pane's card. Each case takes the next of the gaps.
//   node prototype/notices/attack.mjs [list|pane|last] [kind …]
// Wrong is: two asks ended; an ask ended whose first press only asks once more or opens something;
// an Enter in a terminal.
import { launch, serve } from "../shoot.mjs";

const [place = "list", ...some] = process.argv.slice(2);
const KINDS = some.length ? some : ["run", "policy", "permission", "risky", "reach", "question", "login", "merge", "dispatch", "stopped", "save", "small", "ci2", "slow"];
const GAPS = [100, 250, 450, 700, 1000, 1350, 1700];
const browser = await launch("chromium");
const page = await serve(browser);
const wait = (ms) => page.waitForTimeout(ms);
const run = (f, arg) => page.evaluate(f, arg);
const pane = place === "pane";
await page.goto(`http://window.invalid/one.html?bar=off&${pane ? "stop=line&program=diff" : "stop=hand&waiting=0"}`);
await page.waitForFunction(() => document.querySelector(".w-window") && globalThis.notices, undefined, { timeout: 25_000 });
await run(() => { window.typed = ""; const heard = new Set(); setInterval(() => { for (const one of notices.terms.values()) if (!heard.has(one)) { heard.add(one); one.onData((data) => { window.typed += data; }); } }, 50); });
await run(() => { window.presses = []; const heard = (event) => { if (event.type === "pointerdown" || event.key === "Enter" || event.key === " ") window.presses.push(event.timeStamp); }; addEventListener("pointerdown", heard, true); addEventListener("keydown", heard, true); });
await wait(500);

const set = async (kind) => {
  await page.keyboard.press("Escape");
  await page.mouse.move(1, 1);
  await run(() => notices.put({ asks: [], ended: [], shows: null, works: {}, stops: {}, troubles: {}, writing: {} }));
  await wait(260);
  await run(([first, where]) => {
    const chat = where === "pane" ? notices.LINED[0] : notices.HIDDEN;
    const asks = [first, ...(where === "last" ? [] : ["question", "login"])].map((card, at) => ({ ...notices.make(card, chat), since: Date.now() - (9 - at) * 60_000, ...(at === 0 ? { until: Date.now() + 200_000 } : { until: Date.now() + 800_000 }) }));
    const [one] = asks;
    // As read, so every answer is there.
    notices.put({ asks, folded: [], ended: [], works: {}, troubles: {}, shows: null, scope: "project", turned: Object.fromEntries(asks.map((two) => [two.id, true])),
      ...(one.files ?? one.others ?? one.brief ? { opened: { [one.id]: { at: "14:02", lines: 1 } }, seen: { [one.id]: [...(one.files ?? []).map((file) => file.path), "brief"] } } : {}) });
    window.typed = "";
  }, [kind, place]);
  // What came takes no answer for a second.
  await wait(1650);
  if (pane) { await page.locator("[data-pane] [data-opens]").first().click(); await page.mouse.move(1, 1); await wait(1650); }
};
let bad = 0, all = 0, at = 0, late = 0;
const root = pane ? ".n-over" : ".n-asks";
const from = Date.now();
try {
  for (const kind of KINDS) {
    await set(kind);
    const names = await run((css) => [...document.querySelector(`${css} [data-ask]`).querySelectorAll(".w-answers button[data-scope=button]")].map((one) => one.querySelector(".n-words > span")?.textContent ?? one.textContent), root);
    const wrong = [];
    for (let n = 0; n < names.length; n++) for (const by of ["click", "Enter", " "]) {
      const gap = GAPS[at++ % GAPS.length];
      all += 1;
      // A busy machine makes a gap longer: past the 1.8 s of the guard it is a second press that was meant.
      for (let again = 0; ; again++) {
      await set(kind);
      const button = page.locator(`${root} [data-ask]`).first().locator(".w-answers button[data-scope=button]").nth(n);
      const box = await button.boundingBox({ timeout: 3000 });
      const x = box.x + box.width / 2, y = box.y + box.height / 2;
      await run(() => { window.presses = []; });
      if (by === "click") { await page.mouse.move(x, y, { steps: 3 }); await page.mouse.click(x, y); await wait(gap); const slip = [0, 15, 22][at % 3]; await page.mouse.click(x + slip, y); }
      else { await button.focus(); await page.keyboard.press(by); await wait(gap); await page.keyboard.press(by); }
      await wait(names[n] === "Push" || names[n] === "Go on" || names[n] === "Save again" ? 1500 : 300);
      const now = await run(() => ({ ended: notices.q().ended.map((one) => one.says), typed: window.typed, on: document.activeElement === document.body ? "NOTHING" : "" }));
      const asks = /…$|^View|^Read/.test(names[n]);
      const why = now.ended.length > (asks ? 0 : 1) ? `ended ${now.ended.length}: ${now.ended.join(", ")}` : /\r/.test(now.typed) && (place !== "last" || gap < 1000) ? "an Enter in the terminal" : by !== "click" && now.on ? "the keyboard on nothing" : "";
      const real = await run(() => Math.round(window.presses[1] - window.presses[0]));
      if (why && real >= 1800 && again < 4) { late += 1; continue; }
      if (why) wrong.push(`${names[n]}, ${by === " " ? "Space" : by}, ${gap} ms, really ${real}: ${why}`);
      break;
      }
    }
    bad += wrong.length;
    console.log(`${wrong.length ? "BAD " : "ok  "} ${place}, ${kind}: ${names.join(" | ")}${wrong.length ? `\n       ${wrong.join("\n       ")}` : ""}`);
  }
  if (page.troubles.length) { bad += 1; console.log("BAD  errors on the page", page.troubles[0]); }
} catch (error) { bad += 1; console.log("BAD  could not go on:", String(error).split("\n").slice(0, 3).join(" ")); } finally { await browser.close().catch(() => undefined); }
console.log(`${all} pressed twice, ${bad} wrong, ${late} pressed again because their gap came out over 1.8 s, ${Math.round((Date.now() - from) / 1000)} s`);
process.exitCode = bad ? 1 : 0;
