// PROTOTYPE (#10909), throwaway. 64.1: "passed" and the tick stand only for a plain run of the command that ended with 0. In every other
// case it "ran", the page says why nobody can tell, and Merge names it as a doubt.
//   node one/ran.mjs [dark|light]      PLANT=passes has to fail
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", bad = [];
const ok = (is, says, saw) => { if (!is) bad.push(`${says} ${JSON.stringify(saw)}`); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${process.env.PLANT ? `&plant=${process.env.PLANT}` : ""}`, width: 1440, height: 900 });
const wait = (ms) => page.waitForTimeout(ms), ID = "0:9101";
const look = async (to, codex) => {
  await page.evaluate(([id, to, codex]) => window.whole.set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], harness: codex ? "Codex" : undefined } }, fin: { ...s.fin, [id]: { on: "changes", sent: [], comments: [], ...to } } })), [ID, to, codex]);
  await page.evaluate((id) => window.whole.open(id), ID); await wait(500);
  return page.evaluate((id) => {
    const fw = document.querySelector(`[data-pane="${id}"] .fw`), t = window.whole.truth(id);
    return { head: fw.querySelector(".fw-proof").textContent.trim(), tick: fw.querySelector(".fw-proof .lucide-check") !== null, facts: fw.querySelector(".fw-now")?.textContent ?? "", row: document.querySelector(`[data-view="chats"] [data-row="${id}"]`)?.textContent ?? "", doubt: t.doubt };
  }, ID);
};
const plain = await look({}, false);
ok(plain.head === "npm test passed after the last edit" && plain.tick && /Tests passed/.test(plain.row), "a plain run that ended with 0 passed, with its tick", plain);
for (const [name, to, codex, why] of [
  ["inside another command", { proof: { is: "unknown", why: "inside" } }, false, "It ran inside another command, so purlis can't tell if it passed."],
  ["under Codex", {}, true, "Codex doesn't say how it ended, so purlis can't tell if it passed."],
  ["under Codex, said to have failed", { proof: { is: "failed" } }, true, "Codex doesn't say how it ended, so purlis can't tell if it passed."],
]) {
  const is = await look(to, codex);
  ok(is.head === "npm test ran after the last edit", `${name}: it ran, and no more is said`, is);
  ok(!is.tick, `${name}: no tick`, is);
  ok(is.facts.includes(why), `${name}: the page says why`, is);
  ok(/Tests ran/.test(is.row) && !/passed/.test(is.row), `${name}: the row in Chats says the same`, is.row);
  ok(is.doubt, `${name}: the work is in doubt`, is);
  await page.evaluate((id) => window.whole.ask({ is: "modal", row: 70, chat: id, name: window.whole.truth(id).branch }), ID); await wait(500);
  const asks = await page.locator('[role="dialog"], [role="alertdialog"]').innerText();
  ok(/can't (tell|judge)/.test(asks) && !/npm test passed/.test(asks), `${name}: Merge names the doubt`, asks.slice(0, 500));
  await page.keyboard.press("Escape"); await wait(300);
}
// Merge in a branch's menu asks first, and names the commits.
await page.evaluate(() => window.whole.showEnd?.("left", "repos")); await wait(300);
const branch = page.locator('[data-view="repos"] [role="row"]').filter({ hasText: /ahead/ }).first(); const named = (await branch.innerText()).split("\n")[0];
await branch.click({ button: "right" }); await page.getByRole("menuitem", { name: "Merge…" }).click(); await wait(700);
const question = page.locator('[role="dialog"], [role="alertdialog"]'), words = await question.innerText(), n = Number(/(\d+) commits? of/.exec(words)?.[1]);
ok(words.startsWith("Merge ") && words.includes(named.replace(/\u2026.*/, "").slice(0, 12)) && n > 0, "Merge in the branch's menu asks first, for that branch", [named, words.slice(0, 300)]);
ok(/The commits?\n/.test(words) && words.split(/The commits?\n/)[1].split("\n")[0].split(", ").length === n && words.indexOf("The commit") < words.indexOf("There is no undo"), "and names every commit", words.slice(0, 600));
if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
ok(errors.length === 0, "no error on the page", errors);
await browser.close();
for (const one of bad) console.log(`BAD ${one}`);
console.log(bad.length ? `FAIL ran ${bad.length}` : "PASS ran");
process.exit(bad.length ? 1 : 0);
