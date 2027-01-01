// PROTOTYPE (#10909), throwaway. The other points of attack 52, each with its own line. Run: node one/asks52b.mjs [theme] [folder for pictures]
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", pics = process.argv[3], bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 400)); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(12000); await page.waitForTimeout(1000);
const card = (id) => page.locator(`[data-view="asks"] [data-ask="${id}"]`), wait = (ms) => page.waitForTimeout(ms), shot = (name) => (pics ? page.screenshot({ path: `${pics}/${name}.png` }) : undefined);
const openIt = async (id) => { if (await card(id).locator(".w-answers").count() === 0) await card(id).click(); await card(id).locator(".w-answers button").first().waitFor(); await card(id).scrollIntoViewIfNeeded(); await wait(2100); };
const waiting = (id) => page.evaluate((id) => window.notices.get().asks.some((one) => one.id === id), id);
const part = async (says, run) => { try { await run(); } catch (error) { ok(false, `${says} runs`, String(error).slice(0, 220)); } };

await part("look-alike", async () => { // 6
  await page.evaluate(() => { const n = window.notices, chat = n.get().asks.find((one) => one.id === "permission-2").chat; n.add({ ...n.make("reach", chat), id: "alike", q: "Reach `api.examp1e.com`?", short: "Reach api.examp1e.com" }); });
  await openIt("alike"); await card("alike").getByRole("button", { name: "Allow for…" }).click(); const all = page.locator('[role="menu"][aria-label="Other answers"]'); await all.waitFor(); await wait(2100); await all.getByRole("menuitem", { name: /everyone/i }).click(); await wait(500); await shot("6-alike");
  const two = await card("alike").evaluate((one) => ({ rows: [...one.querySelectorAll(".n-alike dd")].map((dd) => dd.innerText), marked: [...one.querySelectorAll(".n-alike mark")].map((mark) => mark.innerText), x: [...one.querySelectorAll(".n-alike dd code")].map((code) => Math.round(code.getBoundingClientRect().left)) }));
  ok(await waiting("alike") && two.rows.join() === "api.examp1e.com,api.example.com" && two.marked.join() === "1,l" && two.x[0] === two.x[1], "a look-alike host for everyone is asked again, both names one under the other, the letter marked", two);
  ok(await page.evaluate(() => document.activeElement?.hasAttribute("data-cancel")), "the keyboard is on Cancel");
  await wait(2100); await card("alike").getByRole("button", { name: "Allow for everyone" }).click(); await wait(900); ok(!(await waiting("alike")), "its own yes opens it");
  const undo = await page.locator("button:visible", { hasText: /^Undo$/ }).count(); ok(undo === 1, "one Undo stands in the window", undo);
});
await part("one line", async () => { // 10
  await openIt("permission-2"); const says = await card("permission-2").locator(".w-answers").innerText(), more = await page.evaluate(() => window.notices.q().asks.find((one) => one.id === "permission-2").more);
  ok(more.length > 1 ? /Allow for…/.test(says) : says.includes(more[0]) && !/Allow for…/.test(says), `a menu of one line is a button (this one has ${more.length})`, says);
});
await part("column", async () => { // 10
  await openIt("question-4"); const buttons = card("question-4").locator(".w-answers[data-choices] button"), n = await buttons.count(); await buttons.first().focus(); const on = () => page.evaluate(() => document.activeElement?.innerText ?? ""); const seen = [await on()];
  for (let at = 1; at < n; at++) { await page.keyboard.press("ArrowDown"); seen.push(await on()); } await page.keyboard.press("ArrowUp"); const back = await on();
  ok(n > 2 && new Set(seen).size === n && back === seen[n - 2], "Down and Up go through the choices of a question", { n, seen, back });
});
await part("draft", async () => { // 7
  await card("question-4").getByRole("button", { name: "Write an answer…" }).click(); await page.keyboard.type("Half even, but ask"); await page.evaluate(() => { const was = window.notices.q().writing; window.notices.put({ writing: { ...was, "question-4": false } }); }); await wait(400); await shot("7-draft");
  ok(/Draft/.test(await card("question-4").locator("[data-write]").innerText()) && /Half even/.test(await card("question-4").locator("[data-write]").innerText()), "Write… shows that there is a draft, and its first words", await card("question-4").innerText());
  await openIt("permission-2"); await wait(400); ok(/Draft/.test(await card("question-4").innerText()), "its closed row says Draft", await card("question-4").innerText());
  await openIt("question-4"); await card("question-4").locator(".w-answers[data-choices] button").first().click(); await wait(900); const ghost = await page.locator('[data-ghost="question-4"]').innerText().catch(() => "gone"); ok(/Your draft is kept in Log/.test(ghost), "a choice over a draft says that the draft is kept", ghost);
  const kept = await page.evaluate(() => window.notices.q().ended.find((one) => one.ask.id === "question-4")?.draft); ok(kept === "Half even, but ask", "and it is", kept);
});
await part("both", async () => { // 9
  await openIt("expects-10"); await card("expects-10").getByRole("button", { name: "Read them" }).click(); await wait(700); const says = await card("expects-10").innerText(); ok(/Can start and stop every container/.test(says) && /until you take them back in Settings/.test(says), "43.6 Allow both says what the socket gives, and how long", says); await shot("9-both");
});
await part("dismiss", async () => { // one Undo
  await openIt("stopped-1"); await card("stopped-1").getByRole("button", { name: "Dismiss" }).click(); await wait(900); const undo = await page.locator("button:visible", { hasText: /^Undo$/ }).count(); ok(undo === 1, "after Dismiss one Undo stands in the window", undo);
});
ok(errors.length === 0, `errors ${errors.length}`, errors[0]); await browser.close(); console.log(bad.length ? `FAIL asks52b ${bad.length}` : "PASS asks52b");
