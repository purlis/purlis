// PROTOTYPE (#10909), throwaway. The open points of "Every dialog, by keys alone" (attack 40: 8, 10, 11, 12, 13, Command K, and the two that could go away).
// Run: node one/questions.mjs [folder for pictures]
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const pics = process.argv[2], bad = [], ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: "?bar=off&theme=dark", width: 1440, height: 900, scale: 1 });
page.setDefaultTimeout(5000);
const wait = (ms) => page.waitForTimeout(ms), shot = (name) => pics && page.screenshot({ path: `${pics}/${name}.png` });
const ask = (dialog) => page.evaluate((one) => window.whole.ask(one), dialog);
const box = page.locator('[role="dialog"], [role="alertdialog"]').first();
const gone = async () => { await page.keyboard.press("Escape"); await wait(300); };
const step = async (name, run) => { try { await run(); } catch (error) { ok(false, `${name}: ${String(error).slice(0, 220)}`); await gone(); } };
await wait(900);
const chat = await page.evaluate(() => Object.values(window.whole.get().chats).find((one) => one.project === window.whole.get().project && one.state === "working" && window.whole.get().order.includes(one.id)).id);
await step("8 workspace", async () => {
  await ask({ is: "workspace" }); await box.waitFor(); await wait(300); await shot("workspace-empty");
  const make = box.getByRole("button", { name: "Make it" });
  ok(/Give it a name\./.test(await box.innerText()) && (await make.getAttribute("aria-disabled")) === "true", "an empty workspace: the reason stands beside a button that is not lit");
  await page.keyboard.type("Winter sale"); await wait(200); ok(!/Give it a name\./.test(await box.innerText()) && (await make.getAttribute("aria-disabled")) !== "true", "with a name it is lit and the reason is gone");
  await gone();
});
await step("13 persona", async () => {
  await ask({ is: "modal", row: 25, chat }); await box.waitFor(); await wait(300); await shot("persona");
  const text = await box.innerText(); ok(/Ask a persona/.test(text) && /Who/.test(text) && /Give it a name\./.test(text), "Ask a persona has a field to choose who, and says what is missing");
  await box.getByRole("button", { name: /Who/ }).click(); await page.getByRole("option", { name: "writer" }).click(); await wait(250);
  ok(await box.getByRole("button", { name: "Ask writer" }).count() === 1 && /A task starts as writer on these words, with writer's own/.test(await box.innerText()), "the one chosen stands in the button and in the help");
  await gone();
});
await step("12 delete", async () => {
  const quiet = await page.evaluate(() => { const s = window.whole.get(); return [...document.querySelectorAll(".title-bar [data-ws], .title-bar button")].map((one) => one.dataset.ws ?? one.innerText.trim()).find((ws) => Object.values(s.chats).some((one) => one.project === s.project && one.ws === ws) && !Object.values(s.chats).some((one) => one.project === s.project && one.ws === ws && ["working", "needs", "stuck"].includes(one.state))) ?? "search-rewrite"; });
  if (quiet === "search-rewrite") await page.evaluate(() => window.whole.set((s) => ({ chats: Object.fromEntries(Object.entries(s.chats).map(([id, one]) => [id, one.ws === "search-rewrite" && ["working", "needs", "stuck"].includes(one.state) ? { ...one, state: "idle" } : one])) })));
  await ask({ is: "modal", row: 67, name: quiet }); await box.waitFor(); await wait(300); await shot("delete");
  const id = await box.getAttribute("aria-describedby"), read = id && await page.evaluate((all) => all.split(" ").map((one) => document.getElementById(one)?.innerText ?? "").join(" "), id);
  ok(/There is no undo/.test(read ?? "") && /storefront/.test(read ?? ""), "11: its text and its list are read aloud");
  await wait(1900); await box.getByRole("button", { name: /^Delete/ }).click(); await wait(2600); await shot("deleted");
  ok(await box.count() === 0 && await page.evaluate((quiet) => (window.whole.get().gone[window.whole.get().project] ?? []).includes(quiet), quiet), "a workspace is deleted after one question");
});
await step("10 end", async () => {
  await page.locator(`[data-row="${chat}"], [data-key="${chat}"]`).first().focus().catch(() => {});
  await ask({ is: "end", id: chat }); await box.waitFor(); await wait(300); await shot("end");
  ok(await page.evaluate(() => document.activeElement?.textContent?.trim()) === "Cancel", "End chat starts on Cancel");
  await page.keyboard.press("Enter"); await wait(300); ok(await box.count() === 0 && (await page.evaluate((id) => window.whole.get().chats[id].state, chat)) === "working", "Return there closes it and ends nothing");
});
await step("nothing to merge", async () => {
  const none = await page.evaluate(() => Object.values(window.whole.get().chats).find((one) => one.project === window.whole.get().project && !window.whole.truth(one.id).branch)?.id);
  await ask({ is: "modal", row: 70, chat: none }); await wait(400);
  ok(await box.count() === 0 && /No branch yet\./.test(await page.evaluate(() => document.body.innerText)), "No branch yet is one line, no dialog"); await shot("no-branch");
});
await step("trash", async () => {
  await page.evaluate(() => window.ways.way.go(51, { id: "package.json", name: "package.json" })); await wait(400);
  ok(await box.count() === 0 && await page.evaluate(() => window.whole.get().result?.undo !== undefined && /Trash/.test(window.whole.get().result.says)), "Move to Trash is done at once, with Undo");
  await page.evaluate(() => window.ways.way.go(51, { id: "src/basket/keep.ts", name: "keep.ts" })); await box.waitFor(); ok(true, "a file a chat works on is still asked about"); await gone();
});
for (const [words, line] of [["settings sandbox", /^Settings: Sandbox/], ["delete", /^Delete the workspace/], ["publish", /^Publish the project/], ["new project", /^New project/], ["help", /^Help/]]) await step(`K ${words}`, async () => {
  await page.keyboard.press("Meta+k"); const field = page.getByRole("combobox").first(); await field.waitFor(); await field.fill(words); await wait(150);
  const found = await page.locator('#w-found [role="option"]').allInnerTexts(); ok(found.some((one) => line.test(one.trim())), `Command K finds "${words}": ${found.slice(0, 2).join(" | ").replaceAll("\n", " ")}`); await gone();
});
ok(errors.length === 0, `errors ${errors.length} ${(errors[0] ?? "").slice(0, 300)}`);
await browser.close();
console.log(bad.length ? "FAIL questions" : "PASS questions");
