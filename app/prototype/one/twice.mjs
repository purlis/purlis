// PROTOTYPE (#10909), throwaway. A slow machine: a double press on "Done, next" reads one piece and no more, and a press on
// "Open project" that was in sight for 2 s opens. `node one/twice.mjs [times slower] [ms between the presses]`
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const [, , slow = "8", gap = "120"] = process.argv;
let bad = 0;
const ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad++; };
const slowed = async (page, by) => { const cdp = await page.context().newCDPSession(page); await cdp.send("Emulation.setCPUThrottlingRate", { rate: by }); };
{
  const { browser, page, errors } = await open({ query: "?bar=off&waiting=0" });
  const list = await page.locator('[data-view="chats"]').boundingBox();
  await page.mouse.move(list.x + 120, list.y + 200);
  const row = page.locator('[data-view="chats"] [data-row="0:9101"]');
  for (let n = 0; n < 14 && !(await row.isVisible().catch(() => false)); n++) { await page.mouse.wheel(0, 120); await page.waitForTimeout(90); }
  await row.click(); await page.waitForTimeout(900);
  const read = () => page.evaluate(() => Object.values(window.whole.get().fin).filter((one) => one.read).length);
  for (const [says, n] of [["the first double press", 1], ["the second double press", 2]]) {
    const at = await page.locator("[data-main]").boundingBox();
    if (!at) { ok(false, `${says}: no main button`); break; }
    const x = at.x + at.width - 20, y = at.y + at.height / 2;
    await page.mouse.move(x, y); await page.waitForTimeout(200);
    await slowed(page, Number(slow));
    // Sent without waiting for the page, as a hand does.
    const cdp = await page.context().newCDPSession(page), send = (type) => cdp.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    const all = [send("mousePressed"), send("mouseReleased")];
    await new Promise((done) => setTimeout(done, Number(gap)));
    all.push(send("mousePressed"), send("mouseReleased"));
    await Promise.all(all); await page.waitForTimeout(2500); await slowed(page, 1); await page.waitForTimeout(400);
    ok((await read()) === n, `${says}: ${await read()} read, ${n} wanted`);
  }
  ok(errors.length === 0, `no error ${errors.slice(0, 1).join().slice(0, 200)}`);
  await browser.close();
}
for (const rate of [1, Number(slow)]) {
  const { browser, page } = await open({ query: "?bar=off&way=trust", width: 1024, height: 700 });
  const main = page.getByRole("button", { name: "Open project" });
  await main.waitFor({ timeout: 8000 }).catch(() => undefined);
  await page.mouse.move(500, 350); await page.mouse.wheel(0, 3000); await slowed(page, rate); await page.waitForTimeout(2600);
  const at = await main.boundingBox().catch(() => null);
  if (!at) { ok(false, `${rate} times slower: no "Open project"`); console.log((await page.locator("body").innerText()).slice(0, 300)); await browser.close(); continue; }
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2); await page.waitForTimeout(1500);
  ok((await main.count()) === 0, `${rate} times slower: the first press on "Open project" opens. ${(await page.locator('[role="status"]').allInnerTexts()).join(" ").slice(0, 160)}`);
  await browser.close();
}
console.log(bad ? `${bad} not as it should be` : "PASS");
