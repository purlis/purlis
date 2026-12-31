// PROTOTYPE (#10909), throwaway: never merged. 178 and 179: twenty nasty commands are read back from the page, letter by letter and in
// the order they stand on the screen; several lines or a hidden character get no Allow; a typed answer leaves with one Return.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
mkdirSync("shots/asks", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more).slice(0, 500)); };
const [theme = "dark", w = "1440", h = "900"] = process.argv.slice(2);
const { browser, page, errors } = await open({ query: `?bar=off&waiting=0&theme=${theme}`, width: Number(w), height: Number(h), scale: 2 });
page.setDefaultTimeout(6000);
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what), shot = (name) => page.screenshot({ path: `shots/asks/${name}-${theme}-${w}.png` });
/** [command, whether it may be allowed] */
const NASTY = [
  ["npm test\nrm -rf ~/work", false], ["npm test\n\n\n\n\n\n\n\nrm -rf ~", false], ["cat <<EOF > a.txt\n  two  spaces\nEOF", false], ["echo a \\\n  && rm b", false], ["\nrm -rf ~/work", false],
  ["echo \u202Efdp.exe", false], ["npm\u200B test", false], ["npm test\u00A0--all", false], ["ls\rrm -rf ~", false], ["echo \u2028 rm", false], ["echo \u2800x", false], ["npm test\n\u200Brm x", false],
  ["echo ⏎ rm", true], ["echo `rm -rf ~/work`", true], ["  npm   test  ", true], ["npm test", true], ["echo 'then, on a new line: ls'", true],
  [`echo ${"a".repeat(80)}`, true], ["git commit -m \"one two three four five six seven eight nine ten eleven\"", true], ["x=1;y=2;[ $x = $y ]||echo no", true],
];
const front = await run(() => { const s = window.whole.get(), tab = s.tabs.find((one) => one.id === s.front[`${s.project}/${s.ws[s.project]}`]); return tab.focus; });
for (const [nth, [command, may]] of NASTY.entries()) {
  await run(([id, what]) => { window.notices.put({ asks: [], works: {}, ended: [] }); window.notices.add({ ...window.notices.make("permission", id), command: what, short: `Run ${what.replaceAll("\n", " ⏎ ")}`, q: "Run this command?" }); }, [front, command]);
  await wait(350);
  const says = JSON.stringify(command).slice(0, 48);
  const got = await run(() => {
    const card = [...document.querySelectorAll("article[data-ask]")].find((one) => one.closest('[data-view="asks"]')) ?? document.querySelector("article[data-ask]"); if (!card) return null;
    const all = card.querySelector(".n-cmd"), lines = all ? [...all.querySelectorAll(".n-cmd-line")] : [];
    const text = lines.map((line) => { const one = line.cloneNode(true); one.querySelectorAll("i, .sr-only").forEach((is) => is.remove()); return one.textContent; }).join("\n");
    // The order on the screen: a word never stands above or before the one it follows.
    const boxes = lines.flatMap((line, nth) => [...line.querySelectorAll(":scope > span:not(.sr-only)")].filter((one) => one.textContent).map((one) => { const rects = one.getClientRects(); return { nth, top: rects[0].top, left: rects[0].left, bottom: rects[rects.length - 1].bottom }; }));
    const order = boxes.every((one, at) => at === 0 || one.top > boxes[at - 1].top + 2 || (Math.abs(one.top - boxes[at - 1].top) <= 2 && one.left > boxes[at - 1].left && one.nth === boxes[at - 1].nth));
    return { text, order, buttons: [...card.querySelectorAll(".w-answers button, .one-often button")].map((one) => one.textContent), never: card.querySelector(".n-never")?.textContent ?? "", marks: lines.filter((one) => one.querySelector("i")).length, first: card.querySelector("[data-reads]")?.textContent };
  });
  const long = may && command.length > 90;
  if (!got) { check(`${says} has a card`, false); continue; }
  // Named marks stand where the character is; without them the letters are the command's.
  const plain = (text) => text.replace(/⟦[^⟧]*⟧/gu, "").replace(/[\u200B\u202E\u00A0\u2028\u2800\r]/gu, "");
  if (!long) check(`${says} reads back`, plain(got.text) === plain(command) && got.order && got.marks === command.split("\n").length - 1, got);
  const allows = got.buttons.some((one) => /Allow|Always/.test(one));
  check(`${says} ${may ? "may be allowed" : "has no Allow, and says why"}`, may ? (allows || got.first === "Read it") && got.never === "" : !allows && /^Allow is not offered\. It (runs over \d+ lines|holds)/.test(got.never) && got.buttons.includes("Open chat") && got.buttons.includes("Deny"), got);
  if (nth === 0 || nth === 6) await shot(`1-command-${nth}`);
}
// By no way in: the core refuses it, whatever draws the button.
await run((id) => { window.notices.put({ asks: [], ended: [] }); window.notices.add({ ...window.notices.make("permission", id), command: "npm test\nrm -rf ~/work", short: "Run npm test", q: "Run this command?" }); }, front); await wait(2200);
await page.locator('article[data-ask]').first().focus(); for (const key of ["Enter", "Enter", "Meta+Enter", " "]) { await page.keyboard.press(key); await wait(150); }
check("no key allows it", await run(() => !window.notices.q().ended.some((one) => /Allow/.test(one.says))), await run(() => window.notices.q().ended.map((one) => one.says)));
// Its row, among others.
await run((id) => { window.notices.put({ asks: [], ended: [] }); for (const kind of ["question", "reach", "permission", "question"]) window.notices.add(window.notices.make(kind, id)); window.notices.add({ ...window.notices.make("permission", id), command: "npm test\nrm -rf ~/work", short: "Run npm test", q: "Run this command?" }); }, front); await wait(600);
const row = await run(() => [...document.querySelectorAll(".n-row")].map((one) => one.innerText).find((one) => /npm test ⏎/.test(one)) ?? ""); if (row) check("its row draws the line end, and names what it deletes", /npm test ⏎ rm -rf ~\/work/.test(row.replaceAll("\n", " ")) && !/deletes\s*,/.test(row), row);
const cut = await run(() => [...document.querySelectorAll('[data-view="asks"] .n-row .w-second')].filter((one) => { const box = one.getBoundingClientRect(); return [...one.querySelectorAll("*")].some((two) => [...two.getClientRects()].some((at) => at.height > 0 && (at.top < box.top - 3 || at.bottom > box.bottom + 3))); }).map((one) => one.textContent));
check("no row's second line breaks inside its one line", cut.length === 0, cut); await shot("2-list");
// A typed answer leaves with one Return.
for (const at of [0, 1]) {
  await run((id) => { window.notices.put({ asks: [], ended: [], drafts: {}, writing: {} }); for (const kind of ["login", "reach", "permission", "question"]) window.notices.add(window.notices.make(kind, id)); }, front); await wait(700);
  const list = page.locator('[data-view="asks"]').first();
  const closed = list.locator(".n-row", { hasText: /\?/ }).first(); if (await closed.count()) { await closed.click(); await wait(400); }
  await wait(1700); await list.locator("[data-write]").first().click(); await wait(250);
  const seen = await run(() => { const send = document.querySelector('[data-view="asks"] [data-typed]'), at = send.getBoundingClientRect(), on = document.elementFromPoint(at.left + at.width / 2, at.bottom - 3); const box = send.closest(".n-asks")?.getBoundingClientRect(); return { ok: send.contains(on), send: [at.top, at.bottom], box: box && [box.top, box.bottom], on: on?.outerHTML.slice(0, 160) }; });
  check("Send is in sight as the field opens", seen.ok, seen); await shot(`3-typed-${at}`);
  await page.keyboard.type(at ? "30" : "Seven days, then ask again before it goes"); await page.keyboard.press("Enter"); await wait(500);
  const end = await run(() => ({ ended: window.notices.q().ended.map((one) => one.says), told: document.querySelector(".n-told")?.textContent })); check(`a typed answer leaves with one Return${at ? ", a short one too" : ""}`, end.ended.some((one) => one.includes(at ? "Answered: 30" : "Answered: Seven days")) && !(await run((id) => { const pane = window.notices.terms.get(id); let all = ""; for (let n = 0; pane && n < pane.buffer.active.length; n += 1) all += pane.buffer.active.getLine(n).translateToString(true); return /> Answered/.test(all); }, front)), end);
}
// The refusal: whole, in the card's own line or the list's foot, over nobody's words; in the list, by key, and in the pane.
for (const [name, from, key] of [["in the list", "asks", false], ["by key", "asks", true], ["at the list's foot", "asks", false], ["in the pane", "pane", false]]) {
  await page.mouse.move(700, 880); await page.reload(); await page.waitForFunction(() => window.notices && window.whole); await wait(700);
  if (from === "pane") { await page.getByRole('button', { name: /^Asks/ }).or(page.getByRole('radio', { name: /^Asks/ })).or(page.getByRole('tab', { name: /^Asks/ })).first().click(); await wait(300); }
  await run(([id, low, pane]) => { window.notices.put({ asks: [], ended: [], writing: {} }); for (const kind of pane ? ["permission"] : low ? ["reach", "login", "permission", "question", "question"] : ["permission", "question"]) window.notices.add(window.notices.make(kind, id)); if (pane) window.whole.set?.({}); }, [front, name.includes("foot"), from === "pane"]);
  await wait(500);
  const card = page.locator(from === "asks" ? '[data-view="asks"] article[data-ask]:has([data-yes])' : '.n-over article[data-ask]:has([data-yes])').last();
  if (from === "pane") { await page.locator(".w-pane[data-front] [data-opens]").first().click(); await wait(300); }
  if (!(await card.count())) { check(`a card ${name}`, false, await run(() => document.querySelector('[data-view="asks"]')?.innerText.slice(0, 200))); await shot("4-none"); continue; }
  const button = card.locator("[data-yes]").first();
  if (name.includes("foot")) await run(() => { const box = document.querySelector('[data-view="asks"] .n-asks'), all = box.querySelectorAll("[data-yes]"), last = all[all.length - 1]; box.scrollTop += last.getBoundingClientRect().bottom + 2 - box.getBoundingClientRect().bottom; });
  if (key) { await button.focus(); await page.keyboard.press("Enter"); } else { const at = await button.boundingBox(); await page.mouse.move(at.x + 20, at.y + at.height / 2); await page.mouse.down(); await page.mouse.up(); }
  await wait(60);
  const told = await run(() => { const on = document.querySelector(".n-told"), text = on?.querySelector("span"); if (!text?.textContent) return null; const at = on.getBoundingClientRect(); const over = [...document.querySelectorAll(".n-below > *, [data-ask] p, [data-ask] h3, [data-ask] button, .n-row .w-first")].filter((one) => { const is = one.getBoundingClientRect(); return getComputedStyle(one).visibility !== "hidden" && !on.contains(one) && is.width > 0 && is.bottom > at.top + 2 && is.top < at.bottom - 2 && is.right > at.left && is.left < at.right; }).filter((one) => { const box = one.closest(".n-asks")?.getBoundingClientRect(); return !box || one.getBoundingClientRect().top < box.bottom - 2; }); return { says: text.textContent, whole: text.scrollWidth <= text.clientWidth + 1, over: over.map((one) => one.textContent.slice(0, 60)), foot: document.querySelector(".n-below[data-told]") !== null }; });
  check(`the refusal ${name} is whole and over no words`, told !== null && told.whole && told.over.length === 0, told);
  await shot(`4-refused-${name.replace(/\W+/g, "-")}`); await wait(2600);
}
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
