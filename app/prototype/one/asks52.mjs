// PROTOTYPE (#10909), throwaway. The four MUSTs of attack 52. Run: node one/asks52.mjs [theme] [folder for pictures]; PLANT=front has to fail the first.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", pics = process.argv[3], bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 400)); if (!is) bad.push(says); };
const fresh = async () => { const it = await open({ query: `?bar=off&theme=${theme}${process.env.PLANT ? `&plant=${process.env.PLANT}` : ""}`, width: 1440, height: 900, scale: 1 }); it.page.setDefaultTimeout(15000); await it.page.waitForTimeout(1000); return it; };
const card = (page, id) => page.locator(`[data-view="asks"] [data-ask="${id}"]`);
const openIt = async (page, id) => { if (await card(page, id).locator(".w-answers").count() === 0) await card(page, id).click(); await card(page, id).locator(".w-answers button").first().waitFor(); await card(page, id).scrollIntoViewIfNeeded(); await page.waitForTimeout(2100); };
const shot = (page, name) => (pics ? page.screenshot({ path: `${pics}/${name}.png` }) : undefined);

{ // 1. What is said of an answer stands with the chat that asked, by its name.
  const { browser, page, errors } = await fresh();
  const it = await page.evaluate(() => { const ask = window.notices.get().asks.find((one) => one.id === "permission-2"); return { id: ask.id, name: window.whole.get().chats[ask.chat].name }; });
  await openIt(page, it.id); const plain = card(page, it.id).getByRole("button", { name: /^Allow for this chat/ });
  // Since 245 a menu of one line is a button.
  if (await plain.count()) await plain.click();
  else { await card(page, it.id).getByRole("button", { name: "Allow for…" }).click(); await page.locator('[role="menu"][aria-label="Other answers"]').waitFor(); await page.waitForTimeout(2100); await page.locator('[role="menu"][aria-label="Other answers"] [role="menuitem"]').first().click(); } await page.waitForTimeout(1200); await shot(page, "1-allowed");
  const said = await page.evaluate(() => ({ foot: document.querySelector(".w-status")?.innerText ?? "", heads: [...document.querySelectorAll(".w-pane-head")].map((one) => one.innerText).join(" | ") }));
  ok(said.foot.includes(it.name) && /Allowed/.test(said.foot) && !/Allowed/.test(said.heads), "the foot says which chat got it, and no other chat's head does", said);
  await page.locator(".w-status").getByRole("button", { name: "Undo" }).click(); await page.waitForTimeout(500); const foot = await page.locator(".w-status").first().innerText();
  ok(/^\s*.*run already\. Next time it asks again/s.test(foot) && foot.includes(it.name), "after Undo the heavy half comes first, with the chat's name", foot); ok(errors.length === 0, `errors ${errors.length}`, errors[0]); await browser.close();
}
if (!process.env.PLANT) {
  { // 2. "Open chat" keeps the ask it came from.
    const { browser, page, errors } = await fresh();
    const id = await page.evaluate(() => { const chat = window.notices.get().asks.find((one) => one.id === "permission-2").chat; window.notices.add({ ...window.notices.make("permission", chat), id: "two-lines", command: "npm test\nrm -rf ~/work", short: "Run npm test ⏎ rm -rf ~/work" }); return chat; });
    await openIt(page, "two-lines"); await card(page, "two-lines").getByRole("button", { name: "Open chat" }).click(); await page.waitForTimeout(1500); await shot(page, "2-open-chat");
    const line = await page.evaluate((id) => ({ says: document.querySelector(`[data-pane="${id}"] :is(.n-line, .n-asked-head)`)?.innerText ?? "", inTerm: document.activeElement?.closest(".n-term") !== null, on: document.activeElement?.closest(`[data-pane="${id}"] :is(.n-line, .n-asked-head)`) !== null }), id);
    ok(/rm -rf/.test(line.says), "the line over the pane names the ask one came from", line); ok(/Its terminal asks about something else first: npm test/.test(line.says), "it says what the terminal asks first", line); ok(line.on && !line.inTerm, "the keyboard is on the line, not in the terminal", line); ok(errors.length === 0, `errors ${errors.length}`, errors[0]); await browser.close();
  }
  { // 3. No answer counts within half a second of its coming or moving: each button that answers, in every card.
    const { browser, page, errors } = await fresh(); const without = [];
    const ids = await page.evaluate(() => window.notices.get().asks.map((one) => one.id));
    for (const id of ids) {
      await card(page, id).click().catch(() => undefined); await page.waitForTimeout(700);
      const all = card(page, id).locator(".w-answers button:not([data-reads], [data-write], [data-back], [data-cancel])");
      for (let at = 0; at < await all.count(); at++) {
        const button = all.nth(at); if (await button.getAttribute("aria-disabled") === "true") continue;
        await button.scrollIntoViewIfNeeded(); await page.waitForTimeout(600);
        // It moves by 12 px, and the press comes 150 ms later, where it stands then.
        const before = await page.evaluate(() => JSON.stringify([window.notices.q().ended.length, window.notices.q().works, window.notices.get().asks.length])); const box = await button.evaluate((one) => { one.closest("[data-ask]").style.translate = one.closest("[data-ask]").style.translate === "" ? "0 12px" : ""; const at = one.getBoundingClientRect(); return { x: at.x + at.width / 2, y: at.y + at.height / 2 }; });
        await page.waitForTimeout(150); await page.mouse.click(box.x, box.y); await page.waitForTimeout(150);
        if (await page.evaluate(() => JSON.stringify([window.notices.q().ended.length, window.notices.q().works, window.notices.get().asks.length])) !== before) { without.push(`${id}: ${await button.innerText().catch(() => "gone")}`); break; }
        await page.mouse.move(700, 880);
      }
    }
    ok(ids.length > 5 && without.length === 0, "no answer of any card counts within 500 ms of a move", without);
    const no = card(page, "permission-2").locator("button[data-no]"); await card(page, "permission-2").click().catch(() => undefined); await no.scrollIntoViewIfNeeded(); await page.waitForTimeout(900); await no.click(); await page.waitForTimeout(900);
    ok(await page.evaluate(() => !window.notices.get().asks.some((one) => one.id === "permission-2")), "a No that stands still counts", null); ok(errors.length === 0, `errors ${errors.length}`, errors[0]); await browser.close();
  }
  { // 4. After the changes were read the card keeps the way to them, and what Push costs.
    const { browser, page, errors } = await fresh(); const id = "ci2-3";
    await openIt(page, id); await card(page, id).getByRole("button", { name: "View changes" }).click(); await page.locator(".n-view").first().waitFor(); await page.waitForTimeout(2500); await page.keyboard.press("Escape"); await page.waitForTimeout(1200); await openIt(page, id); await shot(page, "4-push");
    const says = await card(page, id).innerText(); ok(/View changes/.test(says) && (!/^Push$/m.test(says) || /No undo/.test(says)), "after the way back the card has View changes, and Push says No undo", says); console.log("   the card:", says.replace(/\n+/g, " | ").slice(0, 200)); ok(errors.length === 0, `errors ${errors.length}`, errors[0]); await browser.close();
  }
}
console.log(bad.length ? `FAIL asks52 ${bad.length}` : "PASS asks52");
