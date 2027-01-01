// PROTOTYPE (#10909), throwaway. What the person wrote is there after every way a piece can go (attack 42): Discard from its page and from Repos.
// Run: node one/words.mjs [forgets]   `forgets` is the planted fault, Discard as in build 204.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const plant = process.argv[2], bad = [], ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=dark${plant ? `&plant=${plant}` : ""}`, width: 1440, height: 900, scale: 1 });
page.setDefaultTimeout(6000);
for (const [id, way] of [["0:9104", "its page"], ["0:9101", "Repos"]]) try {
  await page.waitForTimeout(600);
  const branch = await page.evaluate((id) => { const file = window.whole.truth(id).piece.files[0], hunk = file.hunks[0]; window.whole.set((s) => ({ fin: { ...s.fin, [id]: { ...(s.fin[id] ?? { sent: [] }), on: "changes", sent: [], words: "Start over, smaller.", comments: ["Not this name", "Nor this one"].map((says, n) => ({ id: `k${n}`, file: file.file, hunk: hunk.id, from: n, to: n, line: hunk.lines[n], says })) } } })); window.whole.open(id); return window.whole.truth(id).branch; }, id);
  await page.locator(".fw").first().waitFor();
  if (way === "its page") { await page.locator(".fw-acts button[aria-haspopup]").first().click(); await page.getByRole("menuitem", { name: /^Discard/ }).click(); }
  else await page.evaluate(([id, name]) => window.whole.ask({ is: "modal", row: 71, name, chat: id }), [id, branch]);
  const box = page.getByRole("alertdialog").or(page.getByRole("dialog")).first(); await box.waitFor();
  const says = await box.innerText();
  ok(/Your 2 comments and your words stay with the chat/.test(says), `${way}: the question names them`);
  await page.waitForTimeout(1900); await box.getByRole("button", { name: /^Discard/ }).click(); await page.waitForTimeout(600);
  const is = await page.evaluate((id) => ({ gone: window.whole.truth(id).discarded, n: window.whole.get().fin[id].comments.length, words: window.whole.get().fin[id].words, seen: document.querySelector(".fw")?.innerText ?? "", field: document.querySelector(".fw-foot textarea")?.value }), id);
  ok(is.gone, `${way}: the folder is gone`);
  ok(is.n === 2 && is.words === "Start over, smaller." && is.field === is.words && /Not this name/.test(is.seen) && /Nor this one/.test(is.seen), `${way}: the words are there and in sight`);
} catch (error) { ok(false, `${way}: ${String(error).slice(0, 260)}`); }
ok(errors.length === 0, `errors ${errors.length} ${errors[0] ?? ""}`);
await browser.close();
console.log(plant ? (bad.length ? "PASS words (planted, found)" : "FAIL words (planted, not found)") : bad.length ? "FAIL words" : "PASS words");
