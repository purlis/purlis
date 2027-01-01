// PROTOTYPE (#10909), throwaway. What was left of attack 52: where "Too soon. Press again" stands, a long Arabic answer, and the four new scenes.
// Run: node one/asks52c.mjs [theme] [folder for pictures]
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", pics = process.argv[3], bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 400)); if (!is) bad.push(says); };
async function part(says, query, run) {
  const { browser, page, errors } = await open({ query: `?theme=${theme}${query}`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(9000); await page.waitForTimeout(1000);
  try { await run(page, (ms) => page.waitForTimeout(ms), (name) => (pics ? page.screenshot({ path: `${pics}/${name}.png` }) : undefined)); } catch (error) { ok(false, `${says} runs`, String(error).slice(0, 260)); }
  ok(errors.length === 0, `${says}: errors ${errors.length}`, errors[0]); await browser.close();
}
const cardOf = (page, id) => page.locator(`.w-side [data-view="asks"] [data-ask="${id}"]`);
await part("too soon", "&bar=off", async (page, wait, shot) => {
  const card = cardOf(page, "permission-2"); await card.click(); const yes = card.locator("[data-yes]").first(); await yes.waitFor(); await yes.scrollIntoViewIfNeeded(); await wait(350);
  const at = await yes.boundingBox(); await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2); await page.mouse.down(); await page.mouse.up(); await wait(200);
  const told = page.locator(".n-told"), its = await told.boundingBox(), says = (await told.innerText()).trim(), now = await yes.boundingBox(); await shot("5-too-soon");
  ok(/^(Not counted\. )?Too soon\. Press again$/.test(says), "5 it says: Too soon. Press again", says);
  const gap = its && Math.max(0, now.y - (its.y + its.height), its.y - (now.y + now.height)), over = its && its.y < now.y + now.height && its.y + its.height > now.y && its.x < now.x + now.width && its.x + its.width > now.x;
  ok(its && gap <= 24 && !over && its.x < now.x + now.width + 24 && its.x + its.width > now.x - 24, "5 it stands beside the button and not over it", [its, now]);
  await wait(2200); await page.mouse.move(at.x + at.width / 2 + 3, now.y + now.height / 2); await page.mouse.down(); await page.mouse.up(); await wait(500);
  ok(!(await page.evaluate(() => window.notices.get().asks.some((one) => one.id === "permission-2"))), "5 pressed again, the yes counts"); ok(!/Too soon/.test(await told.innerText().catch(() => "")), "5 and the words are gone", await told.innerText().catch(() => ""));
});
await part("Arabic", "&bar=off", async (page, wait, shot) => {
  const long = "احفظها على الجهاز لمدة أسبوع كامل ثم احذفها بعد أن يسجل الشخص خروجه من المتجر في كل النوافذ المفتوحة";
  await cardOf(page, "question-4").click(); const field = cardOf(page, "question-4").locator("textarea, input[type=text], input:not([type])").first(); if (!await field.count()) await cardOf(page, "question-4").getByRole("button", { name: /Write|Something else|Other/ }).first().click();
  await field.waitFor(); await field.fill(long); await wait(2100); await field.press("Enter"); await wait(900); await shot("10-arabic");
  const is = await page.locator(".w-side .n-gave").first().evaluate((el) => { const own = el.querySelector("span + span"), at = own.getBoundingClientRect(), box = el.closest("[data-ghost]").getBoundingClientRect(); return { lines: Math.round(at.height / parseFloat(getComputedStyle(own).lineHeight || "18")), cut: own.scrollWidth > own.clientWidth, dir: getComputedStyle(own).direction, inside: at.right <= box.right + 1 && at.left >= box.left - 1, label: el.firstElementChild.textContent }; });
  ok(is.cut && is.dir === "rtl" && is.inside && is.lines <= 1, "10 a long Arabic answer is one line, cut at its own end, inside its row", is);
});
const scene = async (page, wait, name) => { await page.getByRole("button", { name: "Try", exact: true }).click(); const one = page.getByRole("button", { name, exact: true }); await one.waitFor(); const was = await page.evaluate(() => window.notices.get().asks.map((two) => two.id)); await one.click(); await wait(900); return page.evaluate((was) => window.notices.get().asks.find((two) => !was.includes(two.id))?.id, was); };
await part("phone", "", async (page, wait, shot) => { const id = await scene(page, wait, "An ask, answered on your phone after 6 s"); ok(id !== undefined, "the ask comes"); await wait(6300); await shot("scene-phone"); ok(!(await page.evaluate((id) => window.notices.get().asks.some((one) => one.id === id), id)), "and goes as the phone answers"); ok(/on your phone/.test(await page.locator(".w-window").innerText()), "the window says where it was answered"); });
await part("40 lines", "", async (page, wait, shot) => { const id = await scene(page, wait, "A command of 40 lines"); await wait(900); await shot("scene-40-lines"); const row = await cardOf(page, id).innerText(); ok(/Run 40 lines\. (?!First)/.test(row), "its row says how long it is, and the gravest of its lines", row); });
await part("200 words", "", async (page, wait, shot) => { const id = await scene(page, wait, "A question of 200 words"); await wait(900); await shot("scene-200-words"); ok(id !== undefined && /Which way to keep a basket/.test(await page.locator(".w-window").innerText()), "a question of 200 words comes, by its short name"); });
await part("changes", "", async (page, wait, shot) => { const id = await scene(page, wait, "An ask that changes after 6 s"); await cardOf(page, id).click().catch(() => {}); const yes = cardOf(page, id).locator("[data-yes]").first(); await yes.waitFor(); await yes.scrollIntoViewIfNeeded(); await page.waitForFunction((id) => /snapshots/.test(window.notices.get().asks.find((one) => one.id === id)?.command ?? window.notices.q().asks.find((one) => one.id === id)?.command ?? ""), id, { timeout: 9000 }); await yes.click({ force: true }); await wait(300); await shot("scene-changes"); ok(await page.evaluate((id) => window.notices.get().asks.some((one) => one.id === id), id), "an ask that changed after it was read takes no yes at once"); await wait(2200); await yes.click(); await wait(600); ok(!(await page.evaluate((id) => window.notices.get().asks.some((one) => one.id === id), id)), "and takes it once the new words stood"); });
console.log(bad.length ? `FAIL asks52c ${bad.length}` : "PASS asks52c");
