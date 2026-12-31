// PROTOTYPE (#10907), throwaway: never merged. The score's eleven rules, one part each, pressed as a
// person would: a real wheel, real double clicks, the real keys.
//   node prototype/notices/rules.mjs [1 2 …]             this build
//   DIST=<round one's dist> node prototype/notices/rules.mjs   the round before, which fails them
import { launch, serve } from "../shoot.mjs";

const only = process.argv.slice(2);
let bad = 0;
const said = (what, good, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more === "" ? "" : `: ${more}`}`); };
const browser = await launch("chromium");
const page = await serve(browser);
const wait = (ms) => page.waitForTimeout(ms);
const run = (f, arg) => page.evaluate(f, arg);
const open = async (query, size = { width: 1440, height: 900 }) => {
  page.troubles.length = 0;
  await page.setViewportSize(size);
  await page.mouse.move(1, 1);
  await page.goto(`http://window.invalid/one.html?bar=off&${query}`);
  await page.waitForFunction(() => document.querySelector(".w-window") && globalThis.notices, undefined, { timeout: 25_000 });
  await wait(400);
};
const where = () => run(() => { const on = document.activeElement; return `${on?.closest("[data-ask], .n-term, .w-scopes")?.className.split(" ")[0] ?? on?.tagName} ${on?.getAttribute("aria-label") ?? on?.textContent?.slice(0, 30)}`; });
const inTerm = () => run(() => !!document.activeElement.closest(".n-term"));
/** These asks and no others, by [card, chat]. */
const only_ = (list) => run((all) => { notices.put({ asks: all.map(([card, chat]) => notices.make(card, chat === "front" ? notices.frontOf(notices.get()) : chat === "hidden" ? notices.HIDDEN : notices.LINED[chat])), folded: [] }); }, list);
const under = (at) => run(([x, y]) => { const el = document.elementFromPoint(x, y); const card = el?.closest("[data-ask]"); return `${card?.dataset.ask ?? "none"} ${el?.closest("button")?.textContent ?? "no button"}`; }, at);
const middle = async (what) => { const box = await what.boundingBox(); return [box.x + box.width / 2, box.y + box.height / 2]; };
const ids = () => run(() => notices.q().asks.map((one) => one.id));
const runOut = (id) => run((which) => notices.put((s) => ({ asks: s.asks.map((one) => (one.id === which ? { ...one, until: Date.now() - 1 } : one)) })), id);
const list = () => page.locator('[aria-label="Attention"] .n-asks, .w-side .n-asks').first();

const parts = {
  async 1() {
    await open("stop=hand&waiting=0");
    await only_([["reach", "hidden"], ["run", "hidden"], ["question", "hidden"]]);
    await run(() => notices.put({ scope: "project" }));
    await wait(300);
    const [first, second] = await ids();
    const at = await middle(page.locator(`[data-ask="${second}"] [data-no]`));
    await page.mouse.move(at[0] - 5, at[1], { steps: 4 });
    await page.mouse.move(...at, { steps: 3 });
    await wait(200);
    const was = await under(at);
    await run(() => notices.add(notices.make("reach", notices.HIDDEN)));
    await wait(400);
    said("1 an ask arrives: the same button is under the pointer", (await under(at)) === was, `${was} / ${await under(at)}`);
    await runOut(first);
    await wait(700);
    said("1 an ask above runs out: still the same button", (await under(at)) === was, `${was} / ${await under(at)}`);
    await page.mouse.click(...at);
    await wait(350);
    await page.mouse.click(...at);
    await wait(600);
    await page.mouse.click(...at);
    await wait(400);
    said("1 three clicks on one Deny answer one ask", (await ids()).length === 2, `${(await ids()).length} left of 3`);
    // The keyboard's place.
    await open("stop=hand&waiting=0");
    await only_([["reach", "hidden"], ["run", "hidden"]]);
    await run(() => notices.put({ scope: "project" }));
    await wait(300);
    const [top, mine] = await ids();
    await page.locator(`[data-ask="${mine}"] [data-no]`).focus();
    const before = await page.locator(`[data-ask="${mine}"]`).boundingBox();
    await runOut(top);
    await wait(700);
    const after = await page.locator(`[data-ask="${mine}"]`).boundingBox();
    said("1 with the keyboard in it, an ask above runs out and nothing moves", Math.abs(before.y - after.y) < 1, `${Math.round(before.y)} / ${Math.round(after.y)}`);
    for (const gap of [350, 900]) {
      await open("stop=line&program=diff");
      await only_([["reach", 0], ["reach", 0]]);
      await wait(300);
      await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click();
      await wait(600);
      const yes = await middle(page.locator(".n-over [data-yes]").first());
      await page.mouse.move(...yes, { steps: 4 });
      await page.mouse.click(...yes);
      await wait(gap);
      await page.mouse.click(...yes);
      await wait(500);
      said(`1 in a pane's card, a second click ${gap} ms after Allow answers nothing more`, (await ids()).length === 1, `${(await ids()).length} left of 2`);
    }
    await open("stop=line&program=diff");
    await only_([["reach", 0], ["reach", 0]]);
    await wait(300);
    await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click();
    await wait(600);
    await page.mouse.dblclick(...(await middle(page.locator(".n-over [data-yes]").first())));
    await wait(1600);
    said("1 a double click on Allow answers one ask", (await ids()).length === 1, `${(await ids()).length} left of 2`);
  },
  async 2() {
    await open("stop=hand&waiting=5");
    await run(() => notices.add(notices.make("reach", notices.HIDDEN)));
    await wait(200);
    await page.locator(".w-title .w-hand").click();
    await wait(400);
    const top = await run(() => { const one = document.querySelector('.n-asks [data-ask]'); const at = one?.getBoundingClientRect(); return `${one?.textContent.slice(0, 40)} at ${Math.round(at?.top ?? 0)}`; });
    said("2 the hand opens Asks with the 60 s ask of another workspace on top", /^Reach/.test(top), top);
    await open("stop=line&program=diff");
    await only_([...Array(9).fill(["question", 0]), ["reach", 0]]);
    await wait(400);
    const line = await page.locator(":is(.n-line, .n-asked-head)").first().innerText();
    said("2 behind nine questions the line says the one that runs out, and its time", /Reach/.test(line) && /\d+ s left/.test(line), line.replaceAll("\n", " "));
    await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click();
    await wait(300);
    const card = await run(() => document.querySelector(".n-over [data-ask]").textContent.slice(0, 40));
    said("2 and it is first in the pane's card", /^Reach/.test(card), card);
  },
  async 3() {
    await open("stop=hand&waiting=0");
    await only_([["ci2", "front"]]);
    await wait(300);
    const go = async () => {
      const row = list().locator("button.w-row").first();
      if (await row.count()) { await row.click(); await wait(500); }
      await list().getByRole("button", { name: "View changes" }).click();
      await wait(900);
      // To the end by the wheel, as a person reads.
      const view = await page.locator(".n-view-scroll").boundingBox();
      await page.mouse.move(view.x + 200, view.y + 200);
      for (let n = 0; n < 12; n++) { await page.mouse.wheel(0, 150); await wait(25); }
      await wait(150);
    };
    await go();
    await page.locator(".n-view > footer").getByRole("button", { name: "Push", exact: true }).click();
    await wait(100);
    await page.keyboard.press("Escape");
    await wait(250);
    const card = await list().locator("[data-ask]").first().innerText();
    said("3 Push, then Escape: the card shows it at work", /Pushing|Reading|Sending/.test(card), card.replaceAll("\n", " ").slice(-60));
    await page.keyboard.press("Escape");
    await open("stop=hand&waiting=0");
    await only_([["refused", "front"]]);
    await wait(300);
    await go();
    await page.locator(".n-view > footer").getByRole("button", { name: "Push", exact: true }).click();
    await wait(80);
    await page.keyboard.press("Escape");
    await wait(2600);
    const why = await list().innerText();
    said("3 and its failure is said there", /refused/i.test(why), why.replaceAll("\n", " ").slice(-130));
    await open("stop=line&program=diff");
    await only_([["run", 0]]);
    await wait(300);
    await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click();
    await wait(300);
    await open("stop=line&program=diff");
    await only_([["ci2", 0]]);
    await wait(300);
    await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click();
    await wait(600);
    await page.locator(".n-over").getByRole("button", { name: "View changes" }).click();
    await wait(900);
    const view = await page.locator(".n-view-scroll").boundingBox();
    await page.mouse.move(view.x + 200, view.y + 200);
    for (let n = 0; n < 12; n++) { await page.mouse.wheel(0, 150); await wait(25); }
    await page.locator(".n-view > footer").getByRole("button", { name: "Push", exact: true }).click();
    await wait(60);
    await page.keyboard.press("Escape");
    // Its mark comes 150 ms after the press.
    await page.waitForFunction(() => /Pushing/.test(document.querySelector(".n-over, .n-line")?.innerText), undefined, { timeout: 600 }).catch(() => undefined);
    const line = (await page.locator(".n-over, .n-line").first().innerText().catch(() => "no line")).replaceAll("\n", " ");
    said("3 with the changes left, the pane's card is back and shows it at work", /Pushing/.test(line), line);
  },
  async 4() {
    const covered = () => run(() => {
      const id = notices.LINED[0], term = notices.terms.get(id);
      const line = document.querySelector(".n-line, .n-asked-head")?.getBoundingClientRect();
      if (!line) return "folded";
      const grid = document.querySelector(".n-term .xterm-screen").getBoundingClientRect();
      const high = grid.height / term.rows, top = grid.top + term.buffer.active.cursorY * high;
      return line.top < top + high && line.bottom > top ? "covered" : "clear";
    });
    const write = (text) => run((what) => new Promise((done) => notices.terms.get(notices.LINED[0]).write(what, done)), text);
    await open("stop=line&program=fresh");
    await only_([["question", 0]]);
    await wait(400);
    const seen = [await covered()];
    for (let n = 0; n < 45; n++) { await write(`line ${n}\r\n`); await wait(30); seen.push(await covered()); }
    said("4 output fills a new chat's pane: the line never covers the cursor", !seen.includes("covered"), `${seen.filter((one) => one === "covered").length} of ${seen.length} steps covered, ends ${seen.at(-1)}`);
    await write("\x1b[2J\x1b[H$ ");
    await wait(200);
    said("4 nor after clear", (await covered()) !== "covered", await covered());
    await open("stop=line&program=shell");
    await only_([["question", 0]]);
    await wait(400);
    await write("\x1b[2J\x1b[H$ ");
    await wait(200);
    await page.locator(".n-term").first().click({ position: { x: 40, y: 400 } });
    await page.keyboard.type("git commit -m 'a message that is as long as people write them'");
    await wait(200);
    said("4 nor what is typed after clear in a shell", (await covered()) !== "covered", await covered());
  },
  async 5() {
    await open("stop=hand&waiting=0");
    await only_([["run", "hidden"], ["question", "front"], ["login", "front"]]);
    await wait(300);
    const term = page.locator('.w-pane[data-front] .n-term');
    await term.click({ position: { x: 60, y: 200 } });
    await wait(150);
    // They were typing there: only then is the keyboard handed back (decided).
    await page.keyboard.type("x");
    await page.keyboard.press("Meta+Shift+I");
    await wait(400);
    said("5 ⌘⇧I goes from the terminal to its own ask", await run(() => document.activeElement.closest("[data-ask]") !== null && document.activeElement.closest("[data-ask]").dataset.ask === notices.q().asks.find((one) => one.id === document.activeElement.closest("[data-ask]")?.dataset.ask && one.chat === notices.frontOf(notices.get()))?.id && !document.activeElement.matches("[data-yes]")), await where());
    const went = !(await inTerm());
    await page.keyboard.press("Meta+Shift+I");
    await wait(300);
    said("5 ⌘⇧I again goes back", went && (await inTerm()), await where());
    await page.keyboard.press("Meta+Shift+I");
    await wait(600);
    for (let n = 0; n < 3; n++) {
      // Since the second score the keyboard is on the ask itself: one Tab goes to its first answer.
      if (await run(() => document.activeElement.matches("[data-rest]"))) await page.keyboard.press("Tab");
      await page.keyboard.press("Enter");
      await wait(900);
      const left = (await ids()).length;
      if (left === 0) break;
      const on = await run(() => { const at = document.activeElement; return !!at.closest("[data-ask]") && !at.matches("[data-yes]"); });
      said(`5 answered by a key with ${left} left: the keyboard is on the next one, not on its Allow`, on, await where());
    }
    said("5 after the last answer the keyboard is in the terminal", (await inTerm()) && (await ids()).length === 0, await where());
    await only_([["reach", "front"]]);
    await wait(300);
    await page.keyboard.press("Meta+Shift+I");
    await wait(300);
    await runOut((await ids())[0]);
    await wait(900);
    // Turned round by the second score: it stays on the word, and a key goes back.
    const stays = !(await inTerm());
    await page.keyboard.press("Meta+Shift+I");
    await wait(300);
    said("5 a time that ran out leaves it on the word, and ⌘⇧I gives it back", stays && (await inTerm()), await where());
    await term.click({ position: { x: 60, y: 200 } });
    await page.keyboard.press("F6");
    await wait(200);
    said("5 F6 belongs to the program in the terminal", await inTerm(), await where());
    await term.click({ position: { x: 60, y: 200 } });
    await page.keyboard.press("Meta+k");
    await wait(300);
    said("5 ⌘K opens the palette from the terminal", await run(() => !!document.querySelector(".w-palette")), await where());
  },
  async 6() {
    await open("stop=hand&waiting=0");
    await only_([["ci6", "hidden"]]);
    await page.locator("article.n-ask").first().getByRole("button", { name: "Details" }).click();
    await wait(150);
    const card = await page.locator("article.n-ask").first().innerText();
    const names = await run(() => notices.q().asks[0].files.map((one) => one.path));
    const ends = names.map((one) => one.split("/").at(-1).slice(-9));
    said("6 the card has a row for each of the six CI files", ends.every((one) => card.includes(one)), `${ends.filter((one) => card.includes(one)).length} of ${ends.length}`);
    said("6 a changed trigger, permission and secret are said in words", /Publishes on every/.test(card) && /May only read/.test(card) && /NPM_TOKEN/.test(card));
    await page.getByRole("button", { name: "View changes" }).first().click();
    await wait(900);
    const foot = page.locator(".n-view > footer");
    const push = foot.getByRole("button", { name: "Push", exact: true });
    const off = () => push.evaluate((one) => one.disabled || one.getAttribute("aria-disabled") === "true");
    said("6 before the last file was in view Push is off, or the foot names what was not", (await off()) || /Not yet/.test(await foot.innerText()), (await foot.innerText()).replaceAll("\n", " ").slice(0, 160));
    await push.click({ force: true });
    await wait(1700);
    said("6 pressing it then pushes nothing", (await ids()).length === 1);
    const view = await page.locator(".n-view-scroll").boundingBox().catch(() => null);
    if (!view) return;
    // A jump to the end is not reading.
    await page.locator(".n-view-scroll").evaluate((one) => (one.scrollTop = one.scrollHeight));
    await wait(200);
    await page.locator(".n-view-scroll").evaluate((one) => (one.scrollTop = 0));
    await wait(200);
    const jumped = await off();
    await page.mouse.move(view.x + 200, view.y + 200);
    for (let n = 0; n < 30 && (await off()); n++) { await page.mouse.wheel(0, 120); await wait(40); }
    said("6 read by the wheel to the last CI file, Push is offered", !(await off()), `after a jump to the end and back: ${jumped ? "off" : "on"}`);
    await push.click();
    await wait(1900);
    said("6 and pushes", (await ids()).length === 0);
  },
  async 7() {
    await open("stop=hand&waiting=30");
    await run(() => notices.put({ scope: "project" }));
    await wait(300);
    const box = await list().boundingBox();
    let moved = 0, tried = 0;
    const dead = [];
    for (let y = 12; y < box.height - 10; y += 24) {
      tried += 1;
      await list().evaluate((one) => (one.scrollTop = 0));
      await page.mouse.move(box.x + box.width / 2, box.y + y);
      const over = await run(([x, at]) => document.elementFromPoint(x, at)?.closest("button, .n-ask")?.className.slice(0, 24) ?? "", [box.x + box.width / 2, box.y + y]);
      await page.mouse.wheel(0, 160);
      for (let n = 0; n < 8 && (await list().evaluate((one) => one.scrollTop)) <= 60; n++) await wait(50);
      if ((await list().evaluate((one) => one.scrollTop)) > 60) moved += 1; else dead.push(over);
    }
    said("7 the wheel moves the list from every point of its first screen", moved === tried, `${moved} of ${tried} points ${[...new Set(dead)].join(", ")}`);
    const rows = list().locator("button.w-row");
    let went = 0;
    const some = Math.min(5, await rows.count());
    for (let n = 0; n < some; n++) {
      await rows.nth(n).evaluate((one) => one.scrollIntoView({ block: "center" }));
      const from = await list().evaluate((one) => one.scrollTop);
      await page.mouse.move(...(await middle(rows.nth(n))));
      await page.mouse.wheel(0, from > 200 ? -160 : 160);
      for (let k = 0; k < 8 && Math.abs((await list().evaluate((one) => one.scrollTop)) - from) < 40; k++) await wait(50);
      if (Math.abs((await list().evaluate((one) => one.scrollTop)) - from) >= 40) went += 1;
    }
    said("7 and from every closed row", some > 0 && went === some, `${went} of ${some} rows`);
  },
  async 8() {
    /** Whether the text of an element is whole on the screen. */
    const whole = (css, text) => run(([sel, want]) => [...document.querySelectorAll(sel)].some((one) => { if (!one.textContent.includes(want)) return false; for (let el = one; el && el !== document.body; el = el.parentElement) { if (el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflowX !== "visible") return false; if (el.matches(".n-line, .w-pane-head")) break; } return one.getBoundingClientRect().height > 0; }), [css, text]);
    await open("stop=line&program=shell");
    await only_([["question", 0], ["reach", 1], ["reach", 2]]);
    await wait(400);
    said("8 at 36 columns the line names the whole host", await whole(".w-pane:nth-of-type(2) .n-line span", "Reach api.example.com"), (await page.locator(":is(.n-line, .n-asked-head)").nth(1).innerText().catch(() => "no line")).replaceAll("\n", " "));
    const low = page.locator(".w-pane").nth(2);
    const says = (await low.innerText()).replaceAll("\n", " ").slice(0, 60);
    said("8 a pane 140 px high says the question and the time", /Reach api\.example\.com/.test(says) && /\d+ s left/.test(says), says);
    await open("stop=line&program=shell", { width: 1024, height: 768 });
    await only_([["question", 0], ["reach", 1], ["login", 2]]);
    await wait(500);
    const seen = await run(() => [...document.querySelectorAll(".w-pane")].map((one) => { const says = one.querySelector(".n-line-says"); return says ? `${says.textContent}${says.scrollWidth > says.clientWidth + 1 ? " CUT" : ""}` : `only: ${one.querySelector(".w-pane-head").innerText.replaceAll("\n", " ").slice(0, 24)}`; }));
    said("8 at 1024 px every pane that stands says what is asked, whole", seen.length > 0 && seen.every((one) => !/CUT|only/.test(one)), seen.join(" | "));
  },
  async 9() {
    await open("stop=line&program=diff");
    await only_([["reach", 0]]);
    await wait(300);
    await runOut((await ids())[0]);
    await wait(700);
    const pane = await run(() => [...document.querySelectorAll(".w-pane")].map((one) => [".w-pane-head", ".n-asked-head", ".n-line", ".n-bell", ".w-foot"].map((css) => one.querySelector(css)?.innerText ?? "").join(" "))[0]);
    said("9 a time that ran out leaves a word in the pane", /ran out/i.test(pane), pane.replaceAll("\n", " ").slice(0, 100));
    await only_([["reach", 0]]);
    await wait(300);
    await page.locator(".n-line, .w-pane-head").getByRole("button", { name: "Answer" }).first().click();
    await wait(300);
    await runOut((await ids())[0]);
    await wait(700);
    const card = await page.locator(".n-over").innerText().catch(() => "the card is gone");
    said("9 and in the pane's open card", /ran out/i.test(card), card.replaceAll("\n", " ").slice(0, 120));
    await open("stop=hand&waiting=0");
    await only_([["reach", "hidden"], ["run", "hidden"]]);
    await run(() => notices.put({ scope: "project" }));
    await wait(300);
    await runOut((await ids())[0]);
    await wait(900);
    const all = await list().innerText();
    said("9 and in the list, with nobody in it", /ran out/i.test(all), all.replaceAll("\n", " ").slice(0, 90));
  },
  async 10() {
    await open("stop=hand&waiting=0");
    await only_([["question", "hidden"], ["run", "front"]]);
    await run(() => notices.put({ scope: "project" }));
    await wait(300);
    await list().getByRole("button", { name: /^Write an answer/ }).click();
    await page.keyboard.type("Half to even, but only for");
    const pick = (name) => page.locator(".w-scopes").getByRole("button", { name }).first().click();
    await pick("In view");
    await wait(250);
    await pick("Project");
    await wait(300);
    const text = await page.locator(".n-reply textarea").inputValue({ timeout: 1000 }).catch(() => "no field");
    said("10 half an answer is there after another scope and back", text === "Half to even, but only for", text);
  },
  async 11() {
    /** The strongest line of an element's left edge against what is beside it, off the screen itself. */
    const edge = async (what) => {
      const box = await what.boundingBox();
      const shot = await page.screenshot({ clip: { x: Math.round(box.x) - 6, y: Math.round(box.y + box.height / 2), width: 12, height: 1 } });
      return run(async (data) => {
        const image = new Image(); image.src = `data:image/png;base64,${data}`; await image.decode();
        const c = document.createElement("canvas"); c.width = image.width; c.height = 1; const at = c.getContext("2d"); at.drawImage(image, 0, 0);
        const f = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
        const all = [...Array(image.width).keys()].map((x) => { const [r, g, b] = at.getImageData(x, 0, 1, 1).data; return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); });
        const beside = all[0];
        return Math.max(...all.slice(4).map((one) => (Math.max(one, beside) + 0.05) / (Math.min(one, beside) + 0.05)));
      }, shot.toString("base64"));
    };
    for (const theme of ["dark-high-contrast", "light-high-contrast"]) {
      await open(`stop=line&program=diff&theme=${theme}`);
      await only_([["question", 0]]);
      await wait(500);
      const line = await edge(page.locator(":is(.n-line, .n-asked-head)").first());
      await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click();
      await wait(400);
      const card = await edge(page.locator(".n-over"));
      await open(`stop=hand&waiting=5&theme=${theme}`);
      const inList = await edge(page.locator(".n-asks > .n-ask").first());
      said(`11 ${theme}: the line, the pane's card and a card in the list have an edge of 3 to 1`, line >= 3 && card >= 3 && inList >= 3, `${line.toFixed(2)}, ${card.toFixed(2)}, ${inList.toFixed(2)}`);
    }
  },
};
try {
  for (const [name, part] of Object.entries(parts)) {
    if (only.length && !only.includes(name)) continue;
    try { await part(); } catch (error) { said(`${name} could not be pressed`, false, String(error).split("\n").slice(0, 2).join(" ")); }
    if (page.troubles.length) said("no errors on the page", false, page.troubles[0]);
  }
} finally { await browser.close().catch(() => undefined); }
console.log(bad ? `${bad} bad` : "all good");
process.exitCode = bad ? 1 : 0;
