// PROTOTYPE (#10909), throwaway: never merged. What the eye sees on an ask's card before a yes, a voice hears: for every kind of ask
// the words in sight are compared with the name and description that Chromium itself works out for the card and for each yes (162 M1).
// `node one/heard.mjs [theme]`.
import { open } from "./look.mjs";
const [theme = "dark"] = process.argv.slice(2);
const { browser, page, errors } = await open({ query: `?theme=${theme}&bar=off&waiting=0`, width: 1440, height: 900, scale: 1 });
page.setDefaultTimeout(8000);
const KINDS = "small owners signin refused slow permission same risky reach run question keep banner name secret login merge tag release policy dispatch stopped save runner".split(" ");
const cdp = await page.context().newCDPSession(page);
const run = (what, more) => page.evaluate(what, more), wait = (ms) => page.waitForTimeout(ms);
const { root } = await cdp.send("DOM.getDocument", { depth: 0 });
/** What Chromium tells a voice of the elements marked so. */
async function heard(mark) {
  const { root: now } = await cdp.send("DOM.getDocument", { depth: 0 });
  const { nodeIds } = await cdp.send("DOM.querySelectorAll", { nodeId: now.nodeId, selector: `[data-asked-of="${mark}"]` });
  const out = [];
  for (const nodeId of nodeIds) {
    const { nodes } = await cdp.send("Accessibility.getPartialAXTree", { nodeId, fetchRelatives: false });
    out.push({ name: nodes[0]?.name?.value ?? "", says: nodes[0]?.description?.value ?? "" });
  }
  return out;
}
void root;
const words = (text) => (text.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []);
let bad = 0, cards = 0, yeses = 0;
for (const kind of KINDS) {
  // Each begins on a fresh page, as what was asked before leaves its room for a while.
  await page.reload(); await page.waitForFunction(() => window.whole && window.notices); await wait(300);
  const made = await run((kind) => {
    try {
      const s = window.whole.get(), chat = s.order.map((id) => s.chats[id]).find((one) => one.project === s.project && one.ws === s.ws[s.project] && one.from === undefined);
      notices.put({ asks: [] });
      const ask = notices.make(kind, chat.id, s.project);
      notices.add(ask);
      window.whole.set({ right: { ...window.whole.get().right, top: "asks" }, shut: { ...s.shut, right: false } });
      return ask.id;
    } catch (error) { return `fault: ${error.message}`; }
  }, kind);
  if (made.startsWith("fault")) { bad += 1; console.log("BAD", kind, made); continue; }
  const card = page.locator(`article[data-ask="${made}"]`).first();
  if (!(await card.waitFor({ timeout: 4000 }).then(() => true, () => false))) { bad += 1; console.log("BAD", kind, "no card came"); continue; }
  await wait(150);
  for (const step of ["closed", "read"]) {
    if (step === "read") {
      const first = card.locator(".w-answers button[data-reads]:not([data-leads]):not([aria-haspopup])").first();
      if ((await first.count()) === 0 || !/^(Read|View)/.test((await first.innerText()).trim())) break;
      await wait(1700); await first.click(); await wait(500);
      if ((await card.locator(".n-folded").count()) === 0) break;
    }
    const seen = await run((id) => {
      document.querySelectorAll("[data-asked-of]").forEach((one) => one.removeAttribute("data-asked-of"));
      const card = document.querySelector(`article[data-ask="${id}"]`), out = [];
      card.dataset.askedOf = "card";
      card.querySelectorAll(".w-answers :is([data-grants], [data-yes], [data-typed])").forEach((one) => { one.dataset.askedOf = "yes"; });
      const walk = document.createTreeWalker(card, NodeFilter.SHOW_TEXT);
      for (let node = walk.nextNode(); node; node = walk.nextNode()) {
        const at = node.parentElement;
        if (at.closest('[aria-hidden="true"], .sr-only, .w-answers, .n-fold, .n-readto, form') || (at.closest("button") && !at.closest(".n-asker-name"))) continue;
        const folded = at.closest(".n-folded");
        if (folded && !at.closest("[data-read-part]")) continue;
        const box = document.createRange(); box.selectNodeContents(node);
        if (box.getClientRects().length > 0) out.push({ text: node.textContent, folded: Boolean(folded) });
      }
      return out;
    }, made);
    const [told] = await heard("card"), yes = await heard("yes");
    cards += 1; yeses += yes.length;
    const miss = (all, some) => { const has = new Set(words(`${all.name} ${all.says}`)); return [...new Set(some.flatMap((one) => words(one.text)))].filter((one) => !has.has(one)); };
    const lost = miss(told, seen.filter((one) => !one.folded));
    if (lost.length) { bad += 1; console.log("BAD", kind, step, "the card leaves out:", lost.join(" "), `| ${told.name} | ${told.says}`); }
    for (const one of yes) { const not = miss(one, seen); if (not.length) { bad += 1; console.log("BAD", kind, step, `“${one.name}” leaves out:`, not.join(" ")); } }
    if (["reach", "owners"].includes(kind)) console.log(`    ${kind}: ${told.name}. ${told.says}`);
  }
}
if (errors.length) { bad += 1; console.log("BAD console", errors.join(" | ").slice(0, 500)); }
console.log(`${cards} cards of ${KINDS.length} kinds, ${yeses} yeses:`, bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
