// PROTOTYPE (#10909), throwaway. The new chat page: persona, harness, where, repo and branch stand there and can be changed there, by pointer and by keys;
// the row fits at 1440, 1024 and text 20; and what the maintainer decided on 1 January is the look from the start. Run: node one/newchat.mjs [folder for pictures]
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const pics = process.argv[2], bad = [], ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad.push(says); };
const ALL = ["Persona", "Harness", "Where", "Repo", "Branch"];
for (const [name, width, height, theme] of [["1440", 1440, 900, "light"], ["1024", 1024, 700, "dark"], ["text20", 665, 455, "dark"]]) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width, height, scale: 2 });
  page.setDefaultTimeout(20000); const wait = (ms) => page.waitForTimeout(ms);
  try {
    await wait(900); if (pics) await page.screenshot({ path: `${pics}/window-${name}.png` });
    if (name === "1440") {
      const look = await page.evaluate(() => ({ low: document.querySelectorAll('[aria-label="Attention"] .w-view').length, low_: /Search memory/.test(document.querySelector('[aria-label="Attention"]').innerText), question: getComputedStyle(document.querySelector(".n-line")).position, filled: [...document.querySelectorAll('.n-ask [data-variant="primary"]')].map((one) => getComputedStyle(one).backgroundColor) }));
      ok(!look.low_, "the lower part on the right starts closed"); ok(look.question === "static", "the question stands on its own line");
    }
    await page.keyboard.press("Meta+t"); await page.locator(".pg-new").waitFor(); await wait(400);
    if (pics) await page.screenshot({ path: `${pics}/new-${name}.png` });
    const fits = await page.evaluate((all) => { const box = document.querySelector(".pg-new").closest(".pg, .w-pane").getBoundingClientRect(); return all.filter((one) => { const at = document.querySelector(`.pg-new [aria-label*="${one}"], .pg-new [aria-labelledby]`) && [...document.querySelectorAll(".pg-new-picks > .dg-field")].find((two) => two.innerText.startsWith(one))?.getBoundingClientRect(); return !at || at.left < box.left - 1 || at.right > box.right + 1 || at.bottom > box.bottom + 1; }); }, ALL);
    ok(fits.length === 0, `${name}: all five stand in the pane${fits.length ? `, but not ${fits.join(", ")}` : ""}`);
    if (name === "1440") {
      const pick = async (label, to) => { await page.locator(".pg-new-picks").getByRole("button", { name: new RegExp(label) }).first().click(); await page.getByRole("option", { name: to, exact: true }).click(); await wait(150); };
      await pick("Persona", "writer"); await pick("Repo", "parcel-api");
      await page.locator(".pg-new-picks").getByRole("button", { name: /Where/ }).first().focus(); await page.keyboard.press("Enter"); await wait(150); await page.keyboard.press("ArrowDown"); await page.keyboard.press("Enter"); await wait(150);
      ok(/runner-1/.test(await page.locator(".pg-new-picks").innerText()), "a pool is chosen by keys alone");
      await page.getByRole("button", { name: "More choices…" }).click(); const box = page.getByRole("dialog").first(); await box.waitFor(); await wait(250); if (pics) await page.screenshot({ path: `${pics}/more.png` });
      ok(/writer/.test(await box.innerText()) && /parcel-api/.test(await box.innerText()) && /runner-1/.test(await box.locator(".pg-new-picks").innerText()), "More choices opens with what is chosen"); await page.keyboard.press("Escape"); await wait(300);
      await page.keyboard.press("Meta+n"); const small = page.getByRole("dialog").first(); await small.waitFor(); await wait(250); if (pics) await page.screenshot({ path: `${pics}/start.png` });
      const order = await small.evaluate((one) => [...one.querySelectorAll(".pg-new-picks > .dg-field > span")].map((two) => two.innerText).join()); const lines = await small.evaluate((one) => new Set([...one.querySelectorAll(".pg-new-picks > .dg-field")].map((two) => Math.round(two.getBoundingClientRect().top))).size); ok(lines === 1, `in the window they stand in one line: ${lines}`); ok(order === ALL.join() && await small.locator("[aria-expanded]:not([aria-haspopup])").count() === 0, `Command N shows the same five, open: ${order}`); await page.keyboard.press("Escape"); await wait(300);
      await page.locator(".pg-new-picks").getByRole("button", { name: /Harness/ }).first().click(); ok(await page.getByRole("option", { name: "A shell" }).count() === 0, "a shell is a button, no harness"); await page.keyboard.press("Escape"); await wait(200);
      await pick("Persona", "writer"); await pick("Harness", "Codex"); const field = page.getByLabel("What should it do?"); await field.fill("Write the winter page"); await field.press("Enter"); await wait(400);
      ok(await page.getByRole("button", { name: "Approve and start" }).count() === 1, "a program new here is not started by Return: it shows what it would run"); await page.keyboard.press("Escape"); await wait(300);
      await pick("Persona", "writer"); await field.fill("Write the winter page"); await field.press("Enter"); await wait(700);
      const made = await page.evaluate(() => { const s = window.whole.get(); return Object.values(s.chats).filter((one) => /:new/.test(one.id) || /winter/i.test(one.name)).map((one) => `${one.who} ${one.name}`); });
      ok(made.some((one) => /^writer/.test(one)), `Return starts it as chosen: ${made.join(", ")}`);
    }
  } catch (error) { ok(false, `${name}: ${String(error).slice(0, 260)}`); }
  ok(errors.length === 0, `${name}: errors ${errors.length} ${(errors[0] ?? "").slice(0, 200)}`);
  await browser.close();
}
console.log(bad.length ? "FAIL newchat" : "PASS newchat");
