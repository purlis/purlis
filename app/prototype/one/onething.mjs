// PROTOTYPE (#10909), throwaway: never merged. "One thing, one look, measured" (attack 35), its rules read from the page, and each one
// seen to fail on a planted fault. `node one/onething.mjs [theme]`
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", shots = process.env.TMPDIR ?? "/tmp";
let bad = 0;
const ok = (is, says, saw = "") => { if (!is) bad++; console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(saw)?.slice(0, 500)); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900 });
page.setDefaultTimeout(10_000);
const run = (what, ...more) => page.evaluate(what, ...more), wait = (ms) => page.waitForTimeout(ms);
const css = async (text, does) => { const tag = await page.addStyleTag({ content: text }); const saw = await does(); await tag.evaluate((one) => one.remove()); return saw; };
await wait(900);

// 1 and 2: a held row has one plate, and is told from a hovered one.
const held = async (view) => {
  const row = page.locator(`[data-view="${view}"] [data-part="root"]:is([data-scope="tree"], [data-scope="list"])`).nth(view === "chats" ? 4 : 0), at = await row.boundingBox();
  const read = () => row.evaluate((one) => ({ row: getComputedStyle(one).backgroundColor, plate: getComputedStyle(one.querySelector('[role="gridcell"]'), "::before").backgroundColor }));
  await page.mouse.move(at.x + at.width * 0.6, at.y + at.height / 2); await wait(150); const over = await read();
  await page.mouse.down(); await wait(150); const down = await read(); await page.mouse.move(2, 890); await page.mouse.up(); await wait(150);
  return { over, down };
};
const CLEAR = /, 0\)$|\/ 0\)$/, one = (saw) => CLEAR.test(saw.down.row) && CLEAR.test(saw.over.row) && !CLEAR.test(saw.down.plate) && saw.down.plate !== saw.over.plate;
for (const view of ["chats", "repos"]) { const saw = await held(view); ok(one(saw), `${view}: a held row has one plate, and is no hovered one`, saw); }
ok(!one(await css('#root .w-window[data-new] .w-side [data-scope][data-part="root"][data-part]:active { background: rgb(90 90 90 / .5) !important; }', () => held("chats"))), "  planted: two plates are seen");

// What is said of a branch stands whole or not at all: "merged" where it is "not merged" would be untrue.
const facts = () => run(() => [...document.querySelectorAll('[data-view="repos"] .calm-fact')].map((one) => { const box = one.getBoundingClientRect(), text = document.createRange(); text.selectNodeContents(one); const is = text.getBoundingClientRect(); return [one.textContent, is.top >= box.bottom - 1 ? "away" : is.left >= box.left - 1 && is.right <= box.right + 1 ? "whole" : "cut"]; }));
const now = await facts(); ok(now.length > 3 && now.every(([, how]) => how !== "cut") && now.some(([, how]) => how === "whole"), "a branch's word is whole or not there", now);
ok((await css('.w-view[data-view="repos"] .calm-fact.calm-fact::before { block-size: 0 !important; }', facts)).some(([, how]) => how === "cut"), "  planted: half a word is seen");

// 3: an act that gives a right looks as it waits, says why a press did not count, at the button, and counts after.
await run(() => window.settings.put({ open: true, expects: "waits" })); await wait(400);
await page.locator(".sf-pages").getByText("Sandbox", { exact: true }).first().click(); await wait(60);
const allow = page.getByRole("button", { name: "Allow here" });
const ground = () => allow.evaluate((one) => getComputedStyle(one).backgroundColor);
await wait(250); const early = await ground(), at = await allow.boundingBox(); await page.mouse.click(at.x + 30, at.y + 12); await wait(120);
const told = await run(() => { const word = document.querySelector(".n-told"), is = word.getBoundingClientRect(); return { says: word.textContent, x: is.left, y: is.top, over: [...document.querySelectorAll(".sf-row button")].some((one) => { const b = one.getBoundingClientRect(); return b.left < is.right && b.right > is.left && b.top < is.bottom && b.bottom > is.top; }) }; });
ok(/^Not counted\./.test(told.says) && Math.abs(told.x - at.x) < 24 && told.y > at.y + at.height && told.y - (at.y + at.height) < 48 && !told.over, "an early press on a grant says why, under it", [told, at]);
await page.screenshot({ path: `${shots}/onelook-grant-${theme}.png` });
await page.mouse.move(2, 890); await wait(1900); const late = await ground(); ok(early !== late, "a grant that waits looks weaker", [early, late]);
// 8: nothing leaves its column.
const out = () => run(() => [...document.querySelectorAll(".sf-row .sf-control")].flatMap((one) => { const edge = one.getBoundingClientRect().right; return [...one.querySelectorAll("button")].filter((two) => two.getBoundingClientRect().right > edge + 1).map((two) => two.textContent); }));
ok((await out()).length === 0, "nothing leaves its column", await out());
ok((await css(".sf-control .r2-pair { flex-wrap: nowrap !important; } .sf-control .r2-pair button { min-inline-size: 180px !important; }", out)).length > 0, "  planted: a pair too wide is seen");
await wait(1900); await allow.click(); await wait(700); ok(await run(() => window.settings.now().expects) === "allowed", "and after its time it counts");

// 4: words 8 px from the plate, in the lists of pages too.
const inset = () => run(() => [...document.querySelectorAll('.lp-list [data-part="root"], .r2-pools [data-part="root"]')].slice(0, 6).map((row) => { const cell = row.querySelector('[role="gridcell"]'), words = document.createRange(); words.selectNodeContents(row.querySelector('[data-part="label"]')); return Math.round(words.getBoundingClientRect().left - row.getBoundingClientRect().left - parseFloat(getComputedStyle(cell, "::before").left)); }));
await run(() => { window.settings.put({ open: false }); window.whole.page("skills", "all"); }); await wait(700);
let far = await inset(); ok(far.length > 2 && far.every((n) => n === 8), "Skill studio: words 8 px inside", far);
ok((await css('.w-window[data-new] .lp-list [data-part="root"] { --plate-out: 5px !important; }', inset)).some((n) => n !== 8), "  planted: 5 px is seen");
await page.getByRole("button", { name: "Test again" }).click(); await wait(400); ok(await run(() => /Testing/.test(document.querySelector(".lp-page").innerText) || document.querySelector('.lp-page [aria-busy="true"], .lp-page [data-pending]') !== null), "Test again answers on its page");
await wait(2700); ok(await run(() => /Its last test, just now/.test(document.querySelector(".lp-page").innerText)), "and says when it is done");
await page.screenshot({ path: `${shots}/onelook-studio-${theme}.png` });

// 7: words that are cut end in an ellipsis.
await run(() => window.whole.page("table", "all")); await wait(700);
const cut = () => run(() => [...document.querySelectorAll(".pg-table td span, .pg-table td")].filter((one) => one.childNodes.length === 1 && one.firstChild.nodeType === 3 && one.scrollWidth > one.clientWidth + 1 && getComputedStyle(one).textOverflow !== "ellipsis").map((one) => one.textContent)
  .concat([...document.querySelectorAll(".pg-state")].filter((one) => one.scrollWidth > one.clientWidth + 1).map((one) => one.textContent)));
await run(() => { document.querySelector(".pg-table").style.width = "420px"; }); await wait(100);
ok((await cut()).length === 0, "a state that is cut ends in …", await cut());
ok((await css(".pg-state > span { overflow: visible !important; min-inline-size: max-content !important; } .pg-state { inline-size: 40px !important; }", cut)).length > 0, "  planted: a hard cut is seen");

// One letter for a persona, in dialogs too. 5: letters and weights of a dialog's fields.
const marks = () => run(() => [...new Set([...document.querySelectorAll(".calm-who")].map((one) => getComputedStyle(one, "::before").content.replaceAll('"', "")))].filter((one) => one.length !== 1 && one !== "none"));
await run(() => { const s = window.whole.get(), id = s.order.find((one) => Object.values(s.chats).some((two) => two.from === one && two.state === "working")); window.whole.showEnd ? window.whole.ask({ is: "end", id }) : null; }); await wait(600);
ok(await page.getByRole("alertdialog").count() === 1 && (await marks()).length === 0, "one letter for a persona, in End chat too", await marks());
const apart = await run(() => { const at = (says) => [...document.querySelectorAll('[role="alertdialog"] button')].find((one) => one.textContent.startsWith(says))?.getBoundingClientRect(); const a = at("Cancel"), b = at("End now"), c = at("Save a record"); return a && b && c ? [Math.round(b.left - a.right), Math.round(c.left - b.right)] : null; });
ok(apart?.[0] === 8 && apart[1] === 24, "Cancel 8 from End now, End now 24 from the blue one", apart);
await page.screenshot({ path: `${shots}/onelook-end-${theme}.png` }); await page.keyboard.press("Escape"); await wait(300);
await run(() => window.whole.ask({ is: "modal", row: 16, name: "lantern" })); await wait(600);
const fields = () => run(() => [...document.querySelectorAll('[role="dialog"] *, [role="alertdialog"] *')].filter((one) => one.checkVisibility() && [...one.childNodes].some((two) => two.nodeType === 3 && two.nodeValue.trim())).map((one) => { const is = getComputedStyle(one); return [one.textContent.slice(0, 30), is.fontSize, is.fontWeight]; }).filter(([, size, weight]) => !["12px", "13px", "15px", "18px"].includes(size) || !["400", "600", "700"].includes(weight)));
ok((await page.locator('[role="dialog"], [role="alertdialog"]').count()) === 1 && (await fields()).length === 0, "a dialog has the letters of the rule", await fields());
ok((await css('[data-scope="field"][data-part="help"] { font-size: 11px !important; }', fields)).length > 0, "  planted: help of 11 px is seen");
await page.screenshot({ path: `${shots}/onelook-publish-${theme}.png` }); await page.keyboard.press("Escape"); await wait(300);

// What pops up: 32 high, the chosen one lighter than the ground.
await page.getByRole("button", { name: /^More for lantern/ }).last().click(); await wait(400); await page.keyboard.press("ArrowDown"); await wait(150);
const rows = await run(() => [...document.querySelectorAll('[role="menu"] [role="menuitem"]')].map((one) => Math.round(one.getBoundingClientRect().height))); ok(rows.length > 0 && rows.every((n) => n >= 32), "a menu's rows are 32 high", rows);
await page.screenshot({ path: `${shots}/onelook-menu-${theme}.png` });
ok(errors.length === 0, "no error on the page", errors);
await browser.close();
console.log(bad ? `${bad} not as it should be` : "PASS");
