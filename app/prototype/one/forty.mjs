// PROTOTYPE (#10909), throwaway: never merged. Attack 12's own count (150): forty mixed asks, answered by a hand that reads new
// words at 0.1 s each, a card of known words in 0.4 s, and then presses, whatever the button looks like.
// `node one/forty.mjs mouse|keys|careful [how many] [first]`. A refused press is one the window answered with "Not counted".
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const [how = "mouse", many = "40", from = "0"] = process.argv.slice(2);
/** A hand that looks at the button waits until it has its ground; one that does not presses as soon as it has read. */
const looks = process.argv.includes("looks");
const keys = how === "keys", pace = how === "careful" ? 200 : 100, least = how === "careful" ? 800 : 400;
const { browser, page, errors } = await open({ query: "?waiting=0&bar=off" });
page.setDefaultTimeout(6000);
mkdirSync("shots/forty", { recursive: true });
const wait = (ms) => page.waitForTimeout(ms), run = (what, more) => page.evaluate(what, more);
const KINDS = ["permission", "question", "permission", "reach", "merge", "dispatch", "permission", "risky", "login", "stopped", "permission", "question", "same", "run", "permission", "small", "ci6", "permission", "policy", "permission", "question", "tag", "permission", "reach"];
const COMMANDS = ["npm test", "npm run lint", "npm test -- --coverage", "cargo fmt --check", "git fetch origin", "npm run build", "rm -rf dist", "node tools/check.mjs", "git log -5", "npm ci"];
await run(([kinds, commands, many, from]) => {
  const chats = notices.HIDDEN, s = window.whole.get(), mine = s.order.filter((id) => s.chats[id].project === s.project && !id.startsWith("page:"));
  const asks = Array.from({ length: many }, (_, n) => n + from).map((n) => {
    const kind = kinds[n % kinds.length], one = { ...notices.make(kind, kind === "policy" ? null : mine[n % mine.length] ?? chats), until: undefined, since: Date.now() - (90 - n) * 60_000 };
    return kind === "permission" ? { ...one, command: commands[n % commands.length], q: `Run \`${commands[n % commands.length]}\`?`, short: `Run ${commands[n % commands.length]}` } : one;
  });
  notices.put({ asks, ended: [], turned: {}, seen: {}, opened: {}, scope: "project" });
}, [KINDS, COMMANDS, Number(many), Number(from)]);
await run(() => { const s = window.whole.get(); window.whole.set({ right: { ...s.right, top: "asks" }, shut: { ...s.shut, right: false } }); });
await wait(1500);
const LIST = '[data-view="asks"] .n-asks';
const known = new Set(), count = { answered: 0, presses: 0, refused: 0, opened: 0, scrolls: 0, no: 0, read: 0 }, why = {};
/** What is to be answered now: the view if it is open, else the next card below the last one; what it says, and its first answer. */
const target = (last) => run(([LIST, last]) => {
  const list = document.querySelector(LIST), all = [...list.querySelectorAll("[data-ask], [data-ghost]")];
  const view = document.querySelector(".n-view"), at = all.findIndex((one) => (one.dataset.ghost ?? one.dataset.ask) === last);
  const live = (one) => one.dataset.ask !== undefined, open = (one) => one.matches(".n-ask");
  const card = view ?? all.slice(Math.max(0, at)).find(live) ?? all.find(live);
  if (!card) return null;
  const box = list.getBoundingClientRect(), is = card.getBoundingClientRect(), row = !view && !open(card);
  const walk = document.createTreeWalker(card, NodeFilter.SHOW_TEXT), words = [];
  for (let one = walk.nextNode(); one; one = walk.nextNode()) if (one.parentElement.checkVisibility({ visibilityProperty: true }) && !one.parentElement.closest(".w-answers, .n-asker, .n-asker-place, [aria-hidden=true]")) words.push(...one.nodeValue.split(/\s+/).filter(Boolean));
  const ways = [...card.querySelectorAll(".w-answers button")].filter((one) => one.checkVisibility({ visibilityProperty: true }));
  const yes = ways.find((one) => !one.matches("[data-no], [data-cancel]")), no = ways.find((one) => one.matches("[data-no], [data-cancel]"));
  const spot = (one) => { if (!one) return null; const b = one.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2, says: one.textContent, off: one.getAttribute("aria-disabled") === "true" || one.disabled, early: one.matches("[data-early]") }; };
  return { id: card.dataset.ask ?? "view", view: !!view, row, words, yes: spot(yes), no: spot(no), top: is.top, foot: is.bottom, from: box.top, to: box.bottom, mid: [is.left + is.width / 2, is.top + 16], work: ways.some((one) => one.matches("[data-work]")) };
}, [LIST, last]);
const said = () => run(() => document.querySelector(".n-told")?.textContent ?? "");
const quiet = () => run(() => { const one = document.querySelector(".n-told"); if (one) one.textContent = ""; });
const left = () => run(() => notices.q().asks.length);
const began = Date.now();
let last = null, tries = 0, was = "", shot = 0;
while ((await left()) > 0 && Date.now() - began < 540_000) {
  let to = await target(last);
  if (!to) { if (process.argv.includes("trace")) console.log("none", JSON.stringify(await run(() => [notices.q().asks.map((one) => [one.id, one.kind, one.project, one.chat]), notices.q().scope, document.querySelector("[data-view=asks]")?.textContent.slice(0, 300)]))); await wait(2000); continue; }
  if (process.argv.includes("trace")) console.log(Math.round((Date.now() - began) / 1000), to.id, to.row ? "row" : to.yes?.says, to.yes?.off ? "off" : "", to.work ? "works" : "", tries);
  if (to.id !== was) { was = to.id; tries = 0; }
  if (to.row) {
    count.opened += 1; count.presses += 1;
    if (to.foot > to.to || to.top < to.from) { count.scrolls += 1; await page.mouse.move(to.mid[0], (to.from + to.to) / 2); await page.mouse.wheel(0, to.top - to.from - 40); await wait(150); to = await target(last); }
    if (keys) await page.keyboard.press("Enter"); else await page.mouse.click(...to.mid);
    await wait(80); last = to.id; continue;
  }
  // By hand it scrolls to a card that is not whole in sight.
  if (!keys && !to.view && (to.foot > to.to + 2 || to.top < to.from - 2)) {
    count.scrolls += 1; await page.mouse.move(to.mid[0], (to.from + to.to) / 2, { steps: 4 });
    await page.mouse.wheel(0, to.foot - to.top > to.to - to.from ? to.foot - to.to + 8 : to.top - to.from); await wait(120);
    to = await target(last); if (!to || to.row) continue;
  }
  const fresh = to.words.filter((one) => !known.has(one)); for (const one of fresh) known.add(one);
  const reads = Math.max(least, fresh.length * pace); count.read += reads; await wait(reads);
  if (to.view) for (let n = 0; n < 12 && (await target(last))?.yes?.off; n += 1) { await page.mouse.move(700, 450); await page.mouse.wheel(0, 380); await wait(1100); }
  to = await target(last); if (!to || to.row) continue;
  if (looks) for (const at = Date.now(); to?.yes?.early && Date.now() - at < 5000;) { await wait(50); count.waited = (count.waited ?? 0) + 50; to = await target(last); }
  if (!to || to.row) continue;
  const way = to.yes && !to.yes.off && tries < 6 ? to.yes : to.yes?.off && tries < 6 ? null : to.no;
  tries += 1;
  if (!way) { await wait(500); continue; }
  // A button that is not whole in the list is brought there first: a press beside the list would choose another scope.
  if (!keys && !to.view && (way.y < to.from + 8 || way.y > to.to - 8)) { if (process.argv.includes("trace")) console.log("outside", way.says, Math.round(way.y), Math.round(to.from), Math.round(to.to)); tries -= 1; await page.mouse.move(to.mid[0], (to.from + to.to) / 2); await page.mouse.wheel(0, way.y - (to.from + to.to) / 2); await wait(400); continue; }
  if (way === to.no) count.no += 1;
  await quiet();
  const n = await left();
  if (keys) {
    if (await run(() => document.activeElement?.closest(".w-answers") === null)) await page.keyboard.press("Tab");
    for (let k = 0; k < 5 && (await run(() => document.activeElement?.textContent)) !== way.says; k += 1) await page.keyboard.press(k < 3 ? "ArrowLeft" : "ArrowRight");
    if ((await run(() => document.activeElement?.textContent)) !== way.says) { await page.locator(to.view ? ".n-view" : `${LIST} [data-ask="${to.id}"]`).locator(".w-answers button", { hasText: way.says }).first().focus(); count.lost = (count.lost ?? 0) + 1; }
    count.presses += 1; await page.keyboard.press("Enter");
  } else { await page.mouse.move(way.x, way.y, { steps: 5 }); await wait(60); count.presses += 1; await page.mouse.down(); await wait(40); await page.mouse.up(); }
  await wait(60);
  const note = await said();
  if (/^Not counted|counted once/.test(note)) { count.refused += 1; const key = `${way.says}: ${note}`; why[key] = (why[key] ?? 0) + 1; if (shot++ < 4) await page.screenshot({ path: `shots/forty/${how}-refused-${shot}.png` }); await wait(1000); continue; }
  if (!to.view) last = to.id;
  // The hand goes to the next one while the last is still at work.
  for (let k = 0; k < 14 && (await left()) === n && (await target(last))?.work; k += 1) await wait(100);
}
count.answered = Number(many) - (await left());
if (process.argv.includes("shot")) await page.screenshot({ path: `shots/forty/${how}-end.png` });
console.log(how, JSON.stringify({ ...count, read: Math.round(count.read / 1000), waited: Math.round((count.waited ?? 0) / 1000), seconds: Math.round((Date.now() - began) / 1000), share: `${Math.round((count.refused / count.presses) * 1000) / 10}%` }));
for (const [says, n] of Object.entries(why)) console.log(` ${n}x ${says}`);
if (errors.length) console.log(errors.join("\n"));
await browser.close();
