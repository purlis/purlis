// PROTOTYPE (#10909), throwaway. The asks, eighth time (attack 59). 59.1: an ask whose words changed after it was open says so, in every place, until it
// is answered. 59.2: what came, changed or moved less than 1.5 s ago takes no answer, neither yes nor no; what stands longer answers at once.
//   node one/asks59.mjs [dark|light]      ONLY=changed|wait|small      PLANT=silent|soonno has to fail
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", only = process.env.ONLY, plant = process.env.PLANT ? `&plant=${process.env.PLANT}` : "", bad = [];
const ok = (is, says, saw) => { if (!is) { bad.push(says); console.log("BAD", says, JSON.stringify(saw)?.slice(0, 380)); } };
async function part(name, run) {
  if (only && only !== name) return;
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${plant}`, width: 1440, height: 900, scale: 1 });
  page.setDefaultTimeout(6000);
  const wait = (ms) => page.waitForTimeout(ms);
  await wait(900);
  // One ask of a kind, alone in the list, so that nothing else moves it.
  const alone = (kind, id) => page.evaluate(([kind, id]) => { const one = { ...window.notices.make(kind, "0:1"), id, until: undefined }; window.notices.put({ asks: [one], ended: [], turned: { [id]: true } }); return one; }, [kind, id]);
  const card = (id) => page.locator(`.n-asks [data-ask="${id}"]`).first();
  const has = (id) => page.evaluate((id) => window.notices.q().asks.some((one) => one.id === id), id);
  try { await run({ page, wait, alone, card, has }); } catch (error) { ok(false, `${name} runs`, String(error).slice(0, 300)); }
  ok(errors.length === 0, `${name}: no error on the page`, errors[0]);
  await browser.close();
}
await part("changed", async ({ page, wait, alone, card }) => {
  const kinds = ["permission", "question", "reach", "run", "ci2", "dispatch", "login", "secret", "merge", "tag", "save"];
  for (const kind of kinds) {
    const id = `c-${kind}`, was = await alone(kind, id);
    await wait(700);
    ok(await card(id).locator(".n-changed").count() === 0, `59.1 ${kind}: nothing is said before it changes`, kind);
    // One word more, in the text this kind is about.
    await page.evaluate(([id, kind]) => window.notices.put((s) => ({ asks: s.asks.map((one) => (one.id !== id ? one : { ...one, ...(one.command ? { command: `${one.command} --zebra` } : one.words ? { words: `${one.words} zebra` } : one.brief ? { brief: [...one.brief, "Then zebra"] } : { notes: [...(one.notes ?? []), "It zebra too"] }) })) })), [id, kind]);
    await wait(350);
    const line = card(id).locator(".n-changed"), says = await line.count() ? await line.innerText() : "";
    ok(/^Changed since you opened it: .*zebra/.test(says), `59.1 ${kind}: the card names what is new`, [says, was.short]);
    ok(/Changed since you opened it/.test(await page.evaluate(() => window.notices.q().said)), `59.1 ${kind}: and it is spoken`, await page.evaluate(() => window.notices.q().said));
    ok(await page.evaluate((id) => window.notices.q().opened[id] === undefined, id), `59.1 ${kind}: what was read counts as not read`, kind);
    if (kind === "permission") ok(await page.evaluate(() => [...(CSS.highlights.get("changed") ?? [])].some((one) => /zebra/.test(one.toString()))), "59.1 the new words are marked where they stand", "no mark");
    await wait(4000 * Number(kind === "permission"));
    ok(await line.count() === 1, `59.1 ${kind}: it stays until it is answered`, kind);
  }
  // As a row, and on the line over its pane.
  await alone("permission", "c-row"); await wait(700);
  await page.evaluate(() => { const s = window.notices.q(), one = s.asks[0]; window.notices.put({ asks: [{ ...one, command: "npm test -- --zebra", short: "Run npm test -- --zebra" }, ...[1, 2, 3, 4].map((n) => ({ ...window.notices.make("question", "0:2"), id: `more-${n}` }))], turned: { "c-row": false } }); });
  await page.evaluate(() => window.whole.open("0:1")); await wait(700);
  const text = await page.evaluate(() => ({ row: document.querySelector('.n-row[data-ask="c-row"]')?.textContent, line: document.querySelector('[data-pane="0:1"] .n-line-says')?.textContent, card: document.querySelector('[data-ask="c-row"] .n-changed')?.textContent }));
  ok(/Changed since you opened it/.test(text.row ?? text.card ?? ""), "59.1 in the list it says so as well", text);
  ok(text.line === undefined || /^Changed/.test(text.line), "59.1 and on the line over its pane", text);
});
await part("wait", async ({ page, wait, alone, card, has }) => {
  const press = async (button) => { const at = await button.boundingBox(); await page.mouse.move(at.x + at.width / 2 - 3, at.y + at.height / 2); await page.mouse.down(); await page.mouse.up(); await wait(120); };
  for (const [name, which] of [["no", "[data-no]"], ["yes", "[data-yes]"]]) {
    for (const ms of [100, 500, 800, 1300]) {
      const id = `w-${name}-${ms}`; await alone("permission", id);
      await card(id).waitFor();
      const since = Date.now(); await wait(Math.max(0, ms - 40)); await press(card(id).locator(which).first());
      const took = Date.now() - since;
      if (took < 1500) ok(await has(id), `59.2 a ${name} ${ms} ms after it came is no answer`, took); else console.log("slow", name, ms, took);
    }
    // It changed under the hand.
    const id = `w-${name}-new`; await alone("permission", id); await wait(1900);
    await page.evaluate((id) => window.notices.put((s) => ({ asks: s.asks.map((one) => (one.id === id ? { ...one, command: "rm -r build/zebra", short: "Run rm -r build/zebra" } : one)) })), id);
    await wait(700); await press(card(id).locator(which).first());
    ok(await has(id), `59.2 a ${name} soon after its words changed is no answer`, id);
    await wait(2300); await press(card(id).locator(which).first()); await wait(1200);
    const gone = !(await has(id)) || (name === "yes" && await card(id).locator("[data-cancel]").count() > 0);
    ok(gone, `59.2 and it answers once it stood there: ${name}`, await card(id).innerText().catch(() => ""));
  }
  // What came on top pushes the other away under the hand.
  await alone("permission", "under"); await wait(1900);
  await page.evaluate(() => { const top = { ...window.notices.make("question", "0:1"), id: "over" }; window.notices.put((s) => ({ asks: [top, ...s.asks], turned: { ...s.turned, over: true } })); });
  await wait(500); const no = card("over").locator("[data-no]").first(); if (await no.count()) { await press(no); ok(await has("over"), "59.2 what came on top takes no press of a hand that was on its way", "over"); }
});
await part("small", async ({ page, wait, alone, card }) => {
  await alone("permission", "pub"); await page.evaluate(() => window.notices.put((s) => ({ asks: s.asks.map((one) => ({ ...one, id: "pub2", command: "npm publish", short: "Run npm publish" })), turned: { pub2: true } }))); await wait(500);
  const order = await card("pub2").evaluate((one) => { const grave = one.querySelector(".n-grave")?.getBoundingClientRect().top, what = one.querySelector(".n-what, .n-command")?.getBoundingClientRect().top; return { grave, what, text: one.innerText }; });
  ok(order.grave !== undefined && (order.what === undefined || order.grave < order.what), "59.4 what is heaviest stands above the command", order);
  await alone("reach", "host"); await wait(500);
  const head = await card("host").locator("h3").innerText();
  ok(!/until/.test(head), "59.6 the head does not say how long", head);
  await wait(1600); await card("host").getByRole("button", { name: /^Allow for…$/ }).click(); await wait(300);
  const rows = await page.getByRole("menuitem").allInnerTexts();
  ok(rows.length > 1 && rows.every((one) => /until (you take it back in Settings|the task ends)/.test(one)), "59.6 the menu says how long each holds", rows);
  // The one wider yes stands whole in its card, so a press on it counts.
  await page.keyboard.press("Escape"); await wait(200); await alone("permission", "one-way"); await wait(1900);
  const wider = card("one-way").getByRole("button", { name: /^Allow for this chat/ }), at = await wider.evaluate((el) => { const a = el.getBoundingClientRect(), b = el.closest("[data-ask]").getBoundingClientRect(); return { right: a.right, card: b.right, says: el.textContent }; });
  ok(at.right <= at.card && !/Settings/.test(at.says), "59.6 a yes for this chat does not say that it holds longer, and stands in its card", at);
  await wider.click(); await wait(500); ok(await page.evaluate(() => !window.notices.q().asks.some((one) => one.id === "one-way")), "59.6 and it counts", at);
  await alone("reach", "host"); await wait(1900); await card("host").getByRole("button", { name: /^Allow for…$/ }).click(); await wait(300);
  // A menu that came just now takes no press either, and says so in itself.
  const told = await page.evaluate(() => { const row = document.querySelector('[role="menu"] [role="menuitem"]:last-child') ?? [...document.querySelectorAll('[role="menuitem"]')].at(-1), at = row.getBoundingClientRect(); row.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: at.left + 20, clientY: at.top + 8, button: 0 })); const word = document.querySelector(".n-told"), is = word?.getBoundingClientRect(), menu = row.closest('[role="menu"]').getBoundingClientRect(); return { says: word?.textContent, inside: !!is && is.left >= menu.left && is.right <= menu.right + 1 && is.top >= menu.top && is.bottom <= menu.bottom + 1, is, menu }; });
  ok(/Too soon|Not counted/.test(told.says ?? "") && told.inside, "59.8 too soon in a menu is said in that menu", told);
  await page.keyboard.press("Escape"); await wait(300);
  await page.evaluate(() => { const one = window.notices.q().asks[0]; window.notices.put({ asks: [{ ...one, id: "long", q: "Reach `packages.eu-north-1.example-registry.com`?", short: "Reach packages.eu-north-1.example-registry.com" }], turned: { long: true } }); }); await wait(500);
  const lines = await card("long").locator("h3 code").first().evaluate((one) => Math.round(one.getBoundingClientRect().height / parseFloat(getComputedStyle(one).lineHeight || "18")));
  ok(lines <= 1 || await card("long").locator("h3 code").first().evaluate((one) => one.scrollWidth >= one.parentElement.clientWidth - 2), "59.9 a host is whole on its line", lines);
  // The line over a pane and its terminal: one command (59.5).
  const said = () => page.evaluate(() => { const pane = document.querySelector('[data-pane="0:1"]'); return { line: pane?.querySelector(".n-line-says")?.textContent ?? "", term: pane?.querySelector(".xterm-rows")?.textContent?.replaceAll("\u00a0", " ") ?? "", any: !!pane }; });
  await page.evaluate(() => { const one = { ...window.notices.make("permission", "0:1"), id: "t1", until: undefined, command: "npm run zebra" , short: "Run npm run zebra" }, two = { ...window.notices.make("question", "0:1"), id: "t2", until: undefined }; window.notices.put({ asks: [one, two], ended: [] }); window.whole.open("0:1"); }); await wait(900);
  const now = await said();
  ok(now.any && /npm run zebra/.test(now.term), "59.5 the terminal asks for the command its ask names", now);
  ok(now.line === "" || /npm run zebra/.test(now.line), "59.5 and the line over it names that one too", now);
  await page.evaluate(() => window.notices.put((s) => ({ asks: s.asks.map((one) => (one.id === "t1" ? { ...one, command: "npm run tiger", short: "Run npm run tiger" } : one)) }))); await wait(400);
  const then = await said();
  ok(/npm run tiger/.test(then.term) && !/zebra/.test(then.term + then.line), "59.5 and both follow when it changes", then);
  await alone("secret", "key"); await wait(1700); await card("key").locator("input").click(); await page.keyboard.press("Enter"); await wait(250);
  ok(/Paste the key first/.test(await card("key").innerText()), "59.10 Return in the empty field says what is missing", await card("key").innerText());
});
console.log(bad.length ? `FAIL asks59 ${bad.length}` : "PASS asks59");
process.exit(bad.length ? 1 : 0);
