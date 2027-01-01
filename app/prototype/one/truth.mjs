// PROTOTYPE (#10909), throwaway. Can finished work be trusted? Every pair of facts of one piece is put side by side, and head, row, tab, foot,
// Merge, Discard and Close must agree and hide none of them. Then seven faults are planted, one for each rule, and each must be found.
// `node one/truth.mjs [theme] [width] [height]`
import { mkdirSync } from "node:fs";
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const [, , theme = "dark", w = "1440", h = "900"] = process.argv;
mkdirSync("shots/truth", { recursive: true });
const { browser, page: first, errors } = await open({ query: `?bar=off&theme=${theme}`, width: Number(w), height: Number(h), scale: 2 });
const ID = "0:9102", FILES = 7;
const RUNS = { failed: ["npm test failed", "Tests failed", "failed test"], skipped: ["npm test passed, 1 test skipped", "1 test skipped", "skipped test"], after: ["3 edits came after npm test passed", "3 edits after the tests", "edits after the tests"], "none ran": ["No tests ran", "No tests ran", "no test run"], main: ["main came in after npm test passed", "main came in after the tests", "no test since main came in"] };
const FACTS = [...Object.keys(RUNS), "read", "works", "comment", "words", "unseen", "loose", "merged", "later", "gone", "back", "cut"];
const APART = [Object.keys(RUNS), ["merged", "later"]];
const pairs = FACTS.flatMap((a, at) => FACTS.slice(at + 1).map((b) => [a, b])).filter((pair) => !APART.some((all) => pair.every((one) => all.includes(one))));

/** Everything that is said of the piece with these facts, and what is not as it should be. */
async function look(page, facts) {
  const has = (one) => facts.includes(one), run = Object.keys(RUNS).find(has), wait = (ms) => page.waitForTimeout(ms);
  await page.evaluate(([id, all, run_]) => {
    const { get, set, seen } = window.whole, s = get(), on = (one) => all.includes(one);
    const files = ["src/invoice/tax.ts", "src/invoice/TaxLine.tsx", "docs/tax.md", "src/invoice/tax.test.ts", "src/invoice/pdf.ts", "src/invoice/export.ts", "src/money/round.ts"], had = seen(id);
    had.clear(); for (const one of on("unseen") ? files.slice(0, 5) : files) had.add(one);
    set({
      dialog: null, result: null, chats: { ...s.chats, [id]: { ...s.chats[id], state: on("works") ? "working" : "ended", news: !on("read"), committed: !on("loose") } },
      fin: { ...s.fin, [id]: {
        on: "changes", seen: "22:01", sent: [], comments: on("comment") ? [{ id: "k", file: files[0], hunk: "r1", from: 1, to: 1, line: "- const sum", says: "Why" }] : [], words: on("words") ? "Say why" : "",
        proof: { is: run_ ?? "passed", n: run_ === "after" ? 3 : run_ === "main" ? undefined : 1 }, whole: !on("cut"), ...(on("read") ? { read: "22:17" } : {}), ...(on("gone") ? { gone: "pushed" } : {}),
        ...(on("merged") || on("later") ? { merged: true, mergedAt: "22:20", later: on("later") ? [files[0]] : [] } : {}),
        ...(on("back") ? { asked: "1 comment", since: [{ file: files[0], hunks: [{ id: "r1s", at: "taxOf", from: 21, lines: ["  a", "+ b"] }] }], left: on("unseen") ? files.slice(5) : [] } : {}),
      } },
    });
  }, [ID, facts, run]);
  await wait(110);
  const now = await page.evaluate((id) => {
    const fw = document.querySelector(`[data-pane="${id}"] .fw`), text = (one) => fw.querySelector(one)?.innerText.replaceAll("\n", " ").trim() ?? "", row = document.querySelector(`[data-view="chats"] [data-row="${id}"]`), tab = document.querySelector('.w-tabs [role=tab][aria-selected="true"]');
    return { head: text(".fw-proof"), warn: fw.querySelector(".fw-proof").hasAttribute("data-warn"), facts: text(".fw-now"), where: text(".fw-where"), foot: text(".fw-foot > p"), main: text("[data-main]"), send: text("[data-send]"), done: [...fw.querySelectorAll(".fw-foot button")].some((one) => /^Read/.test(one.innerText)), blue: fw.querySelector("[data-main]").dataset.variant, merge: /Merge…/.test(text(".fw-acts")), row: row?.innerText.replaceAll("\n", " ") ?? "none", mark: row?.querySelector(".calm-mark")?.dataset.state, tab: tab?.querySelector(".calm-mark")?.dataset.state, said: tab?.getAttribute("aria-label") ?? "" };
  }, ID);
  const ask = async (what) => { await page.evaluate((one) => { window.whole.set({ result: null }); window.whole.ask(one); }, what); await wait(130); const says = await page.evaluate(() => [...document.querySelectorAll('[role="dialog"], [role="alertdialog"]')].at(-1)?.innerText.replaceAll("\n", " ") ?? /* What has nothing to ask is one line (226): only one said since this press. */ window.whole.get().result?.says ?? ""); await page.evaluate(() => window.whole.set({ dialog: null })); await wait(60); return says; };
  const unsent_ = has("comment") || has("words");
  const name = await page.evaluate((id) => window.whole.truth(id).branch, ID);
  const merge = await ask({ is: "modal", row: 70, name, chat: ID }), discard = await ask({ is: "modal", row: 71, name, chat: ID });
  const close = (has("loose") || unsent_) && !has("works") && !has("gone") ? await ask({ is: "leave", id: ID }) : "";
  // In sight is not read: what stands in "Since you looked" is counted until it was in view for a second.
  const unseen = has("unseen");
  const no = [], must = (says, is) => { if (!is) no.push(says); };
  const loose = has("loose") && !has("gone"), merged = has("merged"), cut = has("cut"), doubt = merged ? run === "failed" || run === "skipped" || cut : Boolean(run) || loose || has("later") || cut, unsent = has("comment") || has("words"), files = has("later") ? 1 : FILES;
  must("the head says the verdict", now.head.startsWith(run ? RUNS[run][0] : "npm test passed after the last edit") && now.warn === Boolean(run));
  must("read stands beside it", has("read") === /You read this at 22:17/.test(now.facts) || has("works"));
  must("a test that lost lines alarms", (cut && !has("gone")) === /A test lost 4 lines: tax\.test\.ts/.test(now.facts));
  must("after a merge it says where main is", !merged || (/on this Mac\./.test(now.facts) && /main is ahead by \d+/.test(now.facts)));
  must("working stands beside it", has("works") === /It works again/.test(now.facts));
  must("a runner that is gone stands beside it", has("gone") === /Its runner is gone/.test(now.facts));
  must("merged, with where to", merged === /Merged into main of storefront at 22:20/.test(now.facts));
  must("what came after the merge is not in main", has("later") === /1 change not in main/.test(now.facts) && (has("gone") || has("later") === /1 change not in main/.test(now.where)));
  must("not committed is said", loose === /2 files not committed/.test(now.where));
  must("not merged is said in every view", has("gone") || (!merged && !has("later")) === /not merged/.test(now.where));
  must("Merge is there in every view while something is not in main", has("gone") || run === "failed" || merged !== now.merge);
  must("never in sight stays counted", !unseen || has("works") || /2 of 7 files/.test(has("read") ? now.facts : now.foot));
  must("row and tab wear one mark, a tick only without a doubt", now.mark === (has("works") ? "working" : doubt ? "doubt" : "ended") && now.tab === now.mark && (now.mark !== "doubt" || /done, with a doubt/.test(now.said)));
  must("the row says each doubt", has("works") || (has("later") ? /1 change not in main/.test(now.row) : merged ? (run === "failed" || run === "skipped" || cut) === /, in main/.test(now.row) : ((!run || now.row.toLowerCase().includes(RUNS[run][1].toLowerCase())) && loose === /not committed/i.test(now.row) && cut === /a test lost lines/i.test(now.row))));
  must("words that were not sent have Send beside them, and no other button turns into it", !unsent || has("gone") || (/^Send/.test(now.send) && !/^Send/.test(now.main)));
  must("no blue on a button that leaves a doubt", !/^Read/.test(now.main) || !doubt || now.blue !== "primary");
  must("a failure keeps its own button", run !== "failed" || has("read") || has("works") || unsent || has("gone") || /what failed|Ask it to fix/.test(now.main));
  const waits = has("works") ? /It works\. Merge when it has ended/ : unsent ? /Send or remove your/ : has("gone") ? /runner is gone/ : loose ? /2 files are not committed/ : null;
  if (merged) must("Merge has nothing to do", /Nothing to merge yet/.test(merge));
  else if (waits) must("Merge says before the question why not", waits.test(merge) && /can't be merged yet/.test(merge));
  else {
    must("Merge names the run", !run || (merge.includes(RUNS[run][0]) && new RegExp(`Merge with .*${RUNS[run][2]}`).test(merge)));
    must("Merge names what was never in sight", unseen === /2 of 7 files not shown/.test(merge) && (!unseen || /Merge with .*2 files not shown/.test(merge)));
    must("Merge counts what is not in main", new RegExp(`with ${files} changed file`).test(merge));
  }
  must("Discard names first what is lost", (loose && !has("works")) === /\?\s*2 files not committed go for good: src\/invoice\/tax\.ts and src\/invoice\/TaxLine\.tsx/.test(discard));
  must("no Discard under a chat at work", has("works") === /Stop that chat, then discard/.test(discard));
  must("Close names what was not sent", close === "" || unsent_ === /not sent/.test(close));
  must("Close names it too", close === "" || !loose || /2 files not committed stay in its folder: src\/invoice\/tax\.ts and/.test(close));
  return { no, now, merge, discard };
}
/** Two that need a hand: sent words are not looking, and the button that shows a failure never becomes the one that leaves. */
async function hands(page) {
  const no = [], main = page.locator(`[data-pane="${ID}"] [data-main]`);
  await look(page, ["failed"]); await main.click(); await page.waitForTimeout(700);
  if (/^Read/.test(await main.innerText()) || (await page.locator(".fw-out:visible").count()) !== 1) no.push("Show what failed never turns into Read, next");
  await look(page, ["unseen", "comment"]); await page.locator(`[data-pane="${ID}"] [data-send]`).click(); await page.waitForTimeout(6800);
  const is = await page.evaluate((id) => ({ seen: window.whole.truth(id).unseen, list: [...document.querySelectorAll(`[data-pane="${id}"] .pg-file`)].map((one) => one.dataset.of), since: Boolean(window.whole.get().fin[id].since) }), ID);
  // The list is short now, so what was never in sight may well come into sight: that it stands there is the point.
  if (!is.since || !is.list.includes("src/invoice/export.ts") || !is.list.includes("src/money/round.ts")) no.push("sending is not looking");
  // Lost with its runner: said in row and Repos, and nothing goes to a runner that is gone.
  const put = (fin) => page.evaluate(([id, fin]) => { const s = window.whole.get(); window.whole.set({ dialog: null, chats: { ...s.chats, [id]: { ...s.chats[id], state: "ended", news: true } }, fin: { ...s.fin, [id]: { on: "changes", comments: [], sent: [], ...fin } } }); }, [ID, fin]);
  for (const words of ["", "Go on"]) {
    await put({ gone: "only", words }); await page.waitForTimeout(250);
    const lost = await page.evaluate((id) => ({ row: document.querySelector(`[data-view="chats"] [data-row="${id}"]`)?.innerText ?? "", mark: document.querySelector(`[data-view="chats"] [data-row="${id}"] .calm-mark`)?.dataset.state, main: document.querySelector(`[data-pane="${id}"] [data-main]`).innerText }), ID);
    if (!/Lost with its runner/.test(lost.row) || lost.mark !== "doubt" || /^Send/.test(lost.main)) no.push(`lost with its runner ${JSON.stringify(lost)}`);
  }
  // Each button of the foot: what stands under the pointer after the press does nothing else.
  for (const [says, fin] of [["Merge…", { proof: { is: "passed" } }], ["Read", { proof: { is: "passed" }, whole: true }], ["Show what failed", { proof: { is: "failed" } }], ["Send", { words: "Say why" }], ["Ask it to fix", { proof: { is: "failed" }, shown: true }], ["Take back", { words: "x", held: true }]]) {
    await page.evaluate((id) => window.whole.open(id), ID); await put(fin); await page.waitForTimeout(1700);
    const one = page.locator(`[data-pane="${ID}"] .fw-foot button`, { hasText: says }).first(); if (!(await one.count())) { no.push(`no button ${says}`); continue; }
    const at = await one.boundingBox(), x = at.x + at.width / 2, y = at.y + at.height / 2, state = () => page.evaluate(() => { const s = window.whole.get(); return JSON.stringify([s.fin, s.dialog, s.front, s.tabs]); });
    await page.mouse.click(x, y); if (says === "Send") await page.waitForFunction(([x, y]) => !/^Send/.test(document.elementFromPoint(x, y)?.closest("button")?.innerText ?? ""), [x, y], { polling: 50, timeout: 6000 }).catch(() => {}); else await page.waitForTimeout(700); const was = await state(), under = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest("button")?.innerText ?? "", [x, y]);
    if (under !== "" && !under.startsWith(says)) { await page.mouse.click(x, y); await page.waitForTimeout(150); if (await state() !== was) no.push(`after ${says}, ${under} stands there and acts`); }
    await page.keyboard.press("Escape"); await page.waitForTimeout(100);
  }
  return no;
}
const ready = async (page) => { await page.evaluate((id) => { const s = window.whole.get(); window.whole.set({ fin: { ...s.fin, [id]: { on: "changes", comments: [], sent: [] } } }); window.whole.open(id); }, ID); await page.waitForTimeout(700); const row = page.locator(`[data-view="chats"] [data-row="${ID}"]`); if (!(await page.locator('[data-view="chats"]').first().isVisible())) { await page.getByRole("button", { name: /^Chats/ }).first().click(); await page.waitForTimeout(400); } const box = await page.locator('[data-view="chats"]').boundingBox(); await page.mouse.move(box.x + 100, box.y + 200); for (let n = 0; n < 14 && !(await row.count()); n += 1) { await page.mouse.wheel(0, 120); await page.waitForTimeout(80); } await page.mouse.move(Number(w) / 2, 60); };

let bad = 0;
// PART=1/3 walks a third of the pairs; PART=hands the hands and the plants. Without it, all of it.
const PART = process.env.PART, [nth, of] = (PART ?? "1/1").split("/").map(Number), walked = PART === "hands" ? [] : [[], ...pairs].filter((_, at) => at % of === nth - 1);
await ready(first);
for (const facts of walked) {
  const { no, now, merge, discard } = await look(first, facts);
  if (no.length) { bad += 1; console.log("BAD", facts.join(" + ") || "none", "|", no.join("; "), "|", JSON.stringify({ ...now, merge, discard }).slice(0, bad < 4 ? 1100 : 0)); }
}
console.log(`${pairs.length + 1} pairs looked at, ${bad} not as they should be`);
if (PART && PART !== "hands") { console.log(bad ? `FAIL ${bad}` : `PASS part ${PART}, ${walked.length} pairs`); await browser.close(); process.exit(0); }
for (const [n, facts] of [["1-failed-read", ["failed", "read", "unseen"]], ["2-merged-later", ["skipped", "later"]], ["3-after-loose", ["after", "loose"]]]) { await look(first, facts); await first.screenshot({ path: `shots/truth/${n}-${theme}-${w}.png` }); }
for (const no of await hands(first)) { bad += 1; console.log("BAD", no); }

// Each planted fault must turn at least one of these red.
const PLANTS = { read: ["failed", "read"], merged: ["after", "later"], unsent: ["failed", "comment"], doubts: ["failed", "unseen"], loose: ["loose", "read"], sent: null, turns: null };
await Promise.all(Object.entries(PLANTS).map(async ([plant, facts]) => {
  const page = await first.context().newPage(); await page.setViewportSize({ width: Number(w), height: Number(h) });
  const at = new URL(first.url()); at.searchParams.set("plant", plant); await page.goto(at.href); await page.waitForFunction(() => window.whole); await page.waitForTimeout(1200); await ready(page);
  const no = facts ? (await look(page, facts)).no : await hands(page);
  if (no.length === 0) { bad += 1; console.log("BAD the planted fault was not found:", plant); } else console.log("ok  planted and found:", plant, "|", no.join("; "));
  await page.close();
}));
if (errors.length) { bad += 1; console.log("BAD errors", errors.slice(0, 2).join(" | ")); }
console.log(bad ? `FAIL ${bad}` : "PASS");
await browser.close();
