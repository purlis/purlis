// PROTOTYPE (#10907), throwaway: never merged. The nine rules of the second score, and the small
// things after them, pressed as a person would: real clicks, real keys, a real wheel.
//   node prototype/notices/mend.mjs [1 … 9 small more]              this build
//   DIST=<the second round's dist> node prototype/notices/mend.mjs  the round before, which fails each
import { launch, serve } from "../shoot.mjs";

const only = process.argv.slice(2);
let bad = 0;
const said = (what, good, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more === "" ? "" : `: ${String(more).replaceAll("\n", " ").slice(0, 220)}`}`); };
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
  // What reaches any terminal.
  await run(() => { window.typed = ""; const heard = new Set(); setInterval(() => { for (const one of notices.terms.values()) if (!heard.has(one)) { heard.add(one); one.onData((data) => { window.typed += data; }); } }, 50); });
  await wait(400);
};
/** These asks and no others, by [card, chat], each open; `more` goes to the first. */
const only_ = async (list, more = {}) => {
  await page.mouse.move(1, 1);
  await wait(200);
  await run(([all, first]) => {
    const asks = all.map(([card, chat], at) => ({ ...notices.make(card, chat === "front" ? notices.frontOf(notices.get()) : chat === "hidden" ? notices.HIDDEN : notices.LINED[chat]), ...(at === 0 ? first : {}), since: Date.now() - (9 - at) * 60_000 }));
    notices.put({ asks, folded: [], ended: [], works: {}, troubles: {}, shows: null, scope: "project", turned: Object.fromEntries(asks.map((one) => [one.id, true])) });
  }, [list, more]);
  await wait(250);
};
const ids = () => run(() => notices.q().asks.map((one) => one.id));
const card = (id) => page.locator(`.n-asks [data-ask="${id}"]`);
/** Opens its changes or its brief, from its first answer; once they were read, from its details. */
const OPENS = /^(View changes|Read the brief)/;
const view = async (id) => {
  const one = card(id).getByRole("button", { name: OPENS });
  if (!(await one.count())) { await card(id).getByRole("button", { name: "Details" }).click(); await wait(150); }
  await one.first().click();
};
const middle = async (what) => { const box = await what.boundingBox({ timeout: 3000 }); return [box.x + box.width / 2, box.y + box.height / 2]; };
const list = () => page.locator('[aria-label="Attention"] .n-asks').first();
const inTerm = () => run(() => !!document.activeElement.closest(".n-term"));
const on = () => run(() => { const at = document.activeElement; return at === document.body ? "NOTHING" : `${at.tagName} "${(at.getAttribute("aria-label") ?? at.textContent).slice(0, 50)}"`; });
const tops = (but) => run((not) => [...document.querySelectorAll(".n-asks [data-ask]")].filter((one) => one.dataset.ask !== not).map((one) => Math.round(one.getBoundingClientRect().top)).join(), but);
const runOut = (id) => run((which) => notices.put((s) => ({ asks: s.asks.map((one) => (one.id === which ? { ...one, until: Date.now() - 1 } : one)) })), id);
/** As if every file had been read. */
const read = (id) => run((which) => { const ask = notices.q().asks.find((one) => one.id === which); notices.put({ opened: { [which]: { at: "14:02", lines: 1 } }, seen: { [which]: (ask.files ?? []).map((one) => one.path) } }); }, id);
const off = (what) => what.evaluate((one) => one.disabled || one.getAttribute("aria-disabled") === "true", undefined, { timeout: 2000 });

/** A push that has run so many seconds, with Stop in sight. */
const running = async (s, where) => {
  await only_([["slow", "hidden"]]);
  const [id] = await ids();
  await read(id);
  await wait(100);
  if (where === "changes") { await view(id); await wait(1300); }
  const box = where === "changes" ? page.locator(".n-view > footer") : card(id);
  await box.getByRole("button", { name: "Push", exact: true }).click();
  // The keyboard goes back to the terminal over 160 ms; a person meets Stop ten seconds later.
  await wait(300);
  await run(([which, by]) => notices.put((all) => ({ works: { [which]: { ...all.works[which], since: all.works[which].since - by * 1000 } } })), [id, s]);
  const stop = box.getByRole("button", { name: "Stop", exact: true });
  await stop.waitFor({ timeout: 4000 });
  return { id, box, stop };
};
const stopTwice = async (where, by) => {
  await open("stop=hand&waiting=0");
  const wrong = [];
  for (const gap of [100, 300, 500, 900, 1300, 1700]) {
    const { stop } = await running(10, where);
    const first = await run(() => Object.values(notices.q().works)[0].since);
    const at = await middle(stop);
    if (by === "click") { await page.mouse.move(...at, { steps: 3 }); await page.mouse.click(...at); await wait(gap); await page.mouse.click(...at); }
    else { await stop.focus(); await page.keyboard.press("Enter"); await wait(gap); await page.keyboard.press("Enter"); }
    await wait(350);
    const now = await run((was) => { const all = notices.q(); return all.asks.length === 0 ? "the ask is gone" : Object.values(all.works).some((one) => one.act === "yes") ? (Object.values(all.works)[0].since === was ? "Stop did not stop it" : "the push runs again") : ""; }, first);
    if (now) wrong.push(`${gap} ms: ${now}`);
    await run(() => notices.put({ shows: null, asks: [], ended: [] }));
  }
  said(`1 Stop twice by ${by}, in the ${where}: nothing starts`, wrong.length === 0, wrong.join(", "));
};
const twice = async (kinds) => {
  await open("stop=hand&waiting=0");
  for (const kind of kinds) {
    const wrong = [];
    for (const gap of [150, 600, 1200]) {
      await only_([[kind, "hidden"], ["question", "hidden"], ["permission", "hidden"]]);
      const mine = (await ids()).find((one) => one.startsWith(kind));
      await card(mine).locator("[data-no], [data-choices] button").first().focus();
      await page.keyboard.press("Enter");
      await wait(gap);
      await page.keyboard.press("Enter");
      // An answer shows itself at work for a second at least.
      await wait(1500);
      const left = (await ids()).length;
      const itself = await run(() => document.activeElement.matches("[data-ask]"));
      if (left !== 2 || !itself) wrong.push(`${gap} ms: ${3 - left} answered, the keyboard on ${await on()}`);
    }
    said(`2 Enter twice on a ${kind} ends one ask, and the keyboard is on the next one itself`, wrong.length === 0, wrong.join("; "));
  }
};
const typed = () => run(() => window.typed);
/** One ask left, its first answer with the keyboard on it, from the terminal. */
const last = async (kind = "question") => {
  await only_([[kind, "front"]]);
  await page.locator(".w-pane[data-front] .n-term").click({ position: { x: 60, y: 200 } });
  await page.keyboard.type("x");
  await page.keyboard.press("Meta+Shift+I");
  await wait(300);
  await card((await ids())[0]).locator("[data-no], [data-choices] button").first().focus();
  await run(() => { window.typed = ""; });
};
const without = (id, how) => run(([which, why]) => {
  const s = notices.get(), chat = notices.q().asks.find((one) => one.id === which).chat;
  // What `stopTree` of the window does, word for word.
  if (why === "stopped") return notices.set({ chats: { ...s.chats, [chat]: { ...s.chats[chat], state: "idle", doing: "Stopped by you" } }, asks: s.asks.filter((one) => one.id !== which) });
  if (notices.withdraw) return notices.withdraw([which], why);
  notices.put((all) => ({ asks: all.asks.filter((one) => one.id !== which) }));
}, [id, how]);
const withdrawn = async (where) => {
  for (const [way, how] of [["answered elsewhere", "elsewhere"], ["its chat ended", "ended"], ["its workspace closed", "closed"], ["Stop everything under it", "stopped"]]) {
    await open(where === "list" ? "stop=hand&waiting=0" : "stop=line&program=diff");
    const chat = where === "list" ? "hidden" : 0;
    await only_([["reach", chat], ["reach", chat], ["login", chat]]);
    if (where === "pane") { await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click(); await wait(400); }
    const [first] = await ids();
    const at = await middle(card(first).locator("[data-yes]"));
    await page.mouse.move(at[0] - 4, at[1], { steps: 3 });
    await page.mouse.move(...at, { steps: 2 });
    await wait(200);
    const was = await tops(first);
    await without(first, how);
    await wait(500);
    const now = await tops();
    const room = await page.locator(`[data-ghost="${first}"]`).innerText({ timeout: 500 }).catch(() => "no room");
    const under = await run(([x, y]) => document.elementFromPoint(x, y)?.closest("button")?.textContent ?? "", at);
    await page.mouse.click(...at);
    await wait(500);
    const left = (await ids()).length;
    said(`5 ${where}, ${way}: nothing moves, its room says why, a click answers nothing`, was === now && !under && left === 2 && /answered|ended|stopped|closed/i.test(room), `${was} / ${now}, under the pointer "${under}", ${left} of 2 left, "${room}"`);
  }
};

const parts = {
  "1a": () => stopTwice("card", "click"),
  "1b": () => stopTwice("card", "Enter"),
  "1c": () => stopTwice("changes", "click"),
  "1d": () => stopTwice("changes", "Enter"),
  async "1e"() {
    await open("stop=hand&waiting=0");
    const { stop, box } = await running(10, "card");
    await stop.click();
    await wait(300);
    const push = box.getByRole("button", { name: "Push", exact: true });
    said("1 Push is off while the forge is read", await off(push).catch(() => true));
    await wait(2200);
    const text = (await box.innerText()).replaceAll("\n", " ");
    said("1 then the card says what the branch has now, and Push is back", /fix-login (is|has|still)/.test(text) && !(await off(push)), text.slice(-130));
    await run(() => notices.put({ asks: [], ended: [] }));
    const late = await running(15, "card");
    await late.stop.click();
    await wait(2400);
    const end = await list().innerText();
    said("1 stopped once it was sent: it says so, and offers no Push", (await ids()).length === 0 && /sent before/i.test(end), end);
  },
  "2a": () => twice(["question", "permission", "reach", "run", "login"]),
  "2b": () => twice(["merge", "dispatch", "policy", "stopped", "ci2"]),
  async 3() {
    await open("stop=hand&waiting=0");
    for (const gap of [150, 700]) {
      await only_([["dispatch", "hidden"]]);
      await card((await ids())[0]).getByRole("button", { name: "Read the brief" }).focus();
      await page.keyboard.press("Enter");
      await wait(gap);
      await page.keyboard.press("Enter");
      await wait(1500);
      said(`3 Enter twice on Read the brief, ${gap} ms apart, starts nothing`, (await ids()).length === 1);
    }
    await only_([["dispatch", "hidden"]]);
    const [id] = await ids();
    await card(id).getByRole("button", { name: "Read the brief" }).focus();
    await page.keyboard.press("Enter");
    await wait(900);
    const view = page.locator(".n-view");
    const there = (await view.count()) === 1;
    said("3 the brief opens in the main area, with the focus on its text", there && (await run(() => !!document.activeElement.closest(".n-view-scroll"))), await on());
    const high = await card(id).evaluate((one) => one.offsetHeight);
    said("3 and its card stays small", high < 400, `${high} px`);
    if (!there) return said("3 Approve is off until the end was in view", false, "there is no view");
    const yes = view.locator("footer").getByRole("button", { name: "Approve", exact: true });
    said("3 Approve is off until the end was in view", await off(yes));
    const at = await page.locator(".n-view-scroll").boundingBox();
    await page.mouse.move(at.x + 200, at.y + 200);
    for (let n = 0; n < 20 && (await off(yes)); n++) { await page.mouse.wheel(0, 120); await wait(60); }
    said("3 and on after it", !(await off(yes)));
    await yes.click();
    await wait(2300);
    said("3 and it starts the task", (await ids()).length === 0);
  },
  async "4a"() {
    await open("stop=hand&waiting=0");
    await last("reach");
    await runOut((await ids())[0]);
    await wait(500);
    const word = await run(() => document.activeElement.textContent);
    said("4 after a time that ran out the keyboard is on the word that says so", !(await inTerm()) && /ran out/i.test(word), await on());
    await page.keyboard.press("Enter");
    await wait(150);
    said("4 and an Enter just after it reaches no terminal", (await typed()) === "", JSON.stringify(await typed()));
    for (const gap of [150, 450, 800]) {
      await last();
      await page.keyboard.press("Enter");
      await wait(gap);
      await page.keyboard.press("Enter");
      await wait(120);
      said(`4 after the last answer an Enter ${gap} ms later is dropped`, (await typed()) === "" && (await inTerm()), JSON.stringify(await typed()));
      const foot = await page.locator(".w-pane[data-front] .w-pane-head").innerText();
      if (gap === 450) said("4 and that is said", /Enter/.test(foot), foot);
    }
    await last();
    await page.keyboard.press("Enter");
    await wait(1300);
    await page.keyboard.press("Enter");
    await wait(120);
    said("4 one that comes 1.3 s later goes through", (await typed()) === "\r", JSON.stringify(await typed()));
  },
  async "4b"() {
    await open("stop=hand&waiting=0");
    for (const by of ["Enter", "a click"]) for (const kind of ["question", "login"]) {
      await last(kind);
      const first = card((await ids())[0]).locator("[data-choices] button, [data-yes]").first();
      if (by === "Enter") { await first.focus(); await page.keyboard.press("Enter"); } else await first.click();
      await page.keyboard.press("y");
      await page.keyboard.press("Enter");
      await wait(1200);
      said(`4 a ${kind} answered by ${by}, then "y, Enter" at once: both reach the terminal, in order`, (await typed()) === "y\r", JSON.stringify(await typed()));
    }
    await last();
    await page.keyboard.press("Enter");
    await wait(100);
    await page.keyboard.press("Enter");
    await page.keyboard.type("ls");
    await page.keyboard.press("Enter");
    await wait(150);
    said("4 a dropped Enter, then \"ls, Enter\": those three arrive", (await typed()) === "ls\r", JSON.stringify(await typed()));
  },
  "5a": () => withdrawn("list"),
  "5b": () => withdrawn("pane"),
  async 6() {
    for (const gap of [300, 700]) {
      await open("stop=hand&waiting=30");
      await run(() => notices.put({ scope: "project" }));
      await wait(300);
      const box = await list().boundingBox();
      await page.mouse.move(box.x + 100, box.y + 200, { steps: 3 });
      await run(() => notices.add(notices.make("reach", notices.HIDDEN)));
      await wait(500);
      const foot = page.locator('[aria-label="Attention"] .n-below');
      const at = await middle(foot);
      await page.mouse.move(at[0], at[1], { steps: 8 });
      const says = (await foot.innerText()).replaceAll("\n", " ");
      await wait(gap);
      const later = (await foot.innerText()).replaceAll("\n", " ");
      const inSight = () => run(() => { const id = notices.q().asks.find((one) => one.id.startsWith("reach") && one.until - Date.now() < 70_000).id; const one = document.querySelector(`.n-asks [data-ask="${id}"]`)?.getBoundingClientRect(), view = document.querySelector(".n-asks").getBoundingClientRect(); return !!one && one.top >= view.top - 2 && one.bottom <= view.bottom + 2; });
      await page.mouse.click(...at);
      await wait(300);
      const once = await inSight();
      await page.mouse.click(...at);
      await wait(300);
      const plain = (text) => text.replace(/\d+ (s|min) left/, "").trim();
      said(`6 the foot said "${plain(says)}", and ${gap} ms later a press does that`, /Reach/.test(says) && plain(later) === plain(says) && once, `then "${plain(later)}", in sight: ${once}`);
      said("6 and a second press does not take it away", once && (await inSight()));
    }
  },
  async 7() {
    for (const many of [1, 2]) for (const how of ["click", "Enter"]) {
      await open("stop=line&program=diff");
      await only_(Array(many).fill(["reach", 0]));
      const answer = page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" });
      if (how === "click") await answer.click(); else { await answer.focus(); await page.keyboard.press("Enter"); }
      await wait(500);
      await runOut((await ids())[0]);
      await wait(700);
      const word = await run(() => document.activeElement.closest(".n-over") && document.activeElement.textContent);
      said(`7 a card opened by ${how} and not touched, ${many} in it, runs out: the keyboard is on the word`, /ran out/i.test(word ?? ""), await on());
    }
  },
  async 8() {
    await open("stop=hand&waiting=0");
    for (const gap of [60, 150, 250, 400]) {
      await only_([["reach", "hidden"], ["reach", "hidden"], ["login", "hidden"]]);
      const [a, b] = await ids();
      const one = await middle(card(a).locator("[data-no]")), two = await middle(card(b).locator("[data-no]"));
      await page.mouse.click(...one);
      await wait(gap);
      await page.mouse.click(...two);
      await wait(600);
      said(`8 two different asks answered ${gap} ms apart: both count`, (await ids()).length === 1, `${(await ids()).length} left of 3`);
    }
    // The same place twice, where the second press would mean something else: it is dropped, and said.
    await only_([["risky", "hidden"]]);
    const at = await middle(card((await ids())[0]).locator("[data-yes]"));
    await page.mouse.click(...at);
    await wait(200);
    await page.mouse.click(...at);
    await wait(150);
    const word = await page.locator(".n-told").innerText({ timeout: 500 }).catch(() => "");
    said("8 a press that is dropped is said", (await ids()).length === 1 && word !== "", word || "no word");
  },
  async 9() {
    await open("stop=hand&waiting=0");
    for (const kind of ["ci2", "ci6", "merge", "dispatch"]) {
      await only_([[kind, "hidden"], ["question", "hidden"], ["permission", "hidden"]]);
      const id = (await ids()).find((one) => one.startsWith(kind));
      const go = async () => { await view(id); await wait(1500); };
      // A merge has them in its details: opening those is a press of its own.
      if (!(await card(id).getByRole("button", { name: OPENS }).count())) { await card(id).getByRole("button", { name: "Details" }).click(); await wait(200); }
      const seen = [await tops(id)];
      await go();
      seen.push(await tops(id));
      const area = await page.locator(".n-view-scroll").boundingBox({ timeout: 800 }).catch(() => null);
      if (area) {
        await page.keyboard.press("Escape");
        await wait(300);
        seen.push(await tops(id));
        if (await card(id).getByRole("button", { name: OPENS }).count()) await go();
        await page.mouse.move(area.x + 200, area.y + 200);
        for (let n = 0; n < 22; n++) { await page.mouse.wheel(0, 150); await wait(25); }
        await wait(150);
        await page.keyboard.press("Escape");
        await wait(300);
        seen.push(await tops(id));
        if (kind !== "merge") said(`9 and the ${kind} was read: its yes is on`, !(await off(card(id).getByRole("button", { name: /^(Push|Approve)$/ }))));
      }
      said(`9 a ${kind} opened, closed, read and closed: no other ask moves`, area !== null && new Set(seen).size === 1, seen.join(" / "));
    }
  },
  async small() {
    await open("stop=asks&card=ci2");
    const bench = page.locator(".n-asks article.n-ask");
    await run(() => { const ask = notices.q().asks[0]; notices.put((s) => ({ forge: { ...s.forge, moved: "other" }, opened: { [ask.id]: { at: "14:02", lines: 1 } }, seen: { [ask.id]: ask.files.map((one) => one.path) } })); });
    said("small: the title says how many files go in all", /7 files/.test(await bench.locator("h3").innerText()), await bench.locator("h3").innerText());
    said("small: a warning has a mark of its own", (await bench.locator("[data-state=stuck]").count()) === 0);
    await bench.getByRole("button", { name: "Push", exact: true }).click();
    await wait(1500);
    // It stands where Push was pressed, which takes no press until the pointer has left it.
    await page.mouse.move(1, 1);
    await bench.getByRole("button", { name: "View changes" }).click();
    await wait(700);
    const push = page.locator(".n-view > footer").getByRole("button", { name: "Push", exact: true });
    said("small: the lines that are new are marked, and Push waits for them", (await page.locator(".n-lines [data-fresh]").count()) === 1 && (await off(push)), await page.locator(".n-view > footer").innerText());
    await wait(2600);
    said("small: and comes once they have been in view for 2 s", !(await off(push)));
    await open("stop=line&program=diff");
    await only_([["question", 0], ["question", 0], ["login", 0]]);
    const low = await page.locator(":is(.n-line, .n-asked-head) [aria-label^=Fold]").boundingBox();
    await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click();
    await wait(2000);
    const top = await page.locator(".n-over").getByRole("button", { name: "Close", exact: true }).boundingBox();
    // Where both × are.
    const x = [(Math.max(low.x, top.x) + Math.min(low.x + low.width, top.x + top.width)) / 2, (Math.max(low.y, top.y) + Math.min(low.y + low.height, top.y + top.height)) / 2];
    for (const gap of [150, 200]) { await page.mouse.click(...x); await wait(gap); }
    said("small: × on a pane's card twice folds one ask at most", (await run(() => notices.q().folded.length)) <= 1 && (await page.locator(":is(.n-line, .n-asked-head)").count()) === 1, await run(() => `${notices.q().folded.length} of 3 folded`));
    await open("stop=hand&waiting=0");
    await only_([["permission", "hidden"], ["question", "hidden"]]);
    const [id] = await ids();
    await card(id).getByRole("button", { name: /^(Other|Always)…$/ }).click();
    await wait(200);
    await page.getByRole("menuitem", { name: /^Always allow in this project/ }).click();
    await wait(500);
    const ghost = await run((which) => { const one = document.querySelector(`[data-ghost="${which}"]`); if (!one) return "no room"; const at = one.getBoundingClientRect(), word = one.querySelector("b").getBoundingClientRect(); return `${Math.round(word.top - at.top)} px from the top, line ${getComputedStyle(one).borderBlockStartWidth}`; }, id);
    said("small: the word of an answered ask is at the top of its room, under a hairline", /^([0-9]|1[0-2]) px/.test(ghost) && !/line 0px/.test(ghost), ghost);
    const undo = page.getByRole("button", { name: "Undo" }).first();
    const has = await undo.isVisible().catch(() => false);
    said("small: Always allow has an Undo", has);
    if (has) { await undo.click(); await wait(200); said("small: and it takes the rule back", /asks again/i.test(await page.locator(".w-window").innerText())); }
    await open("stop=hand&waiting=0", { width: 1024, height: 768 });
    await only_([["reach", "hidden"]]);
    const broken = await run(() => { const code = document.querySelector(".n-asks h3"); const rows = []; const walk = document.createTreeWalker(code, NodeFilter.SHOW_TEXT); let top = null; for (let n = walk.nextNode(); n; n = walk.nextNode()) for (let i = 0; i < n.length; i++) { const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + 1); const y = Math.round(r.getBoundingClientRect().top); if (y !== top) { rows.push(""); top = y; } rows[rows.length - 1] += n.data[i]; } return rows; });
    said("small: at 1024 px a host breaks at its dots only", broken.slice(0, -1).every((one) => /[. ]$/.test(one)), broken.join(" / "));
  },
  /** What the mending itself could have broken. */
  async more() {
    await open("stop=line&program=diff");
    // The last ask of a pane's card, by a click, then Enter: the terminal does not get it.
    await page.locator(".w-pane[data-front] .n-term").click({ position: { x: 60, y: 200 } });
    await page.keyboard.type("x");
    await only_([["reach", 0]]);
    await page.locator(":is(.n-line, .n-asked-head)").getByRole("button", { name: "Answer" }).click();
    await wait(400);
    await run(() => { window.typed = ""; window.times = []; for (const kind of ["pointerdown", "keydown"]) addEventListener(kind, (event) => window.times.push(event.timeStamp), { capture: true, once: true }); });
    await page.locator(".n-over [data-no]").click();
    await wait(300);
    await page.keyboard.press("Enter");
    await wait(150);
    said("more: a pane's last ask answered by a click, an Enter 300 ms later is dropped", (await typed()) === "" && (await inTerm()), `${JSON.stringify(await typed())} ${await on()}, really ${await run(() => Math.round(window.times[1] - window.times[0]))} ms later`);
    await page.keyboard.type("ok");
    await page.keyboard.press("Enter");
    await wait(100);
    said("more: and what is typed next arrives whole", (await typed()) === "ok\r", JSON.stringify(await typed()));
    // Stop in a pane's card, pressed twice.
    for (const gap of [150, 1200]) {
      // The card closes a moment after the pointer left it. An ask that comes before is shown in it.
      await run(() => notices.put({ asks: [], ended: [] }));
      await page.mouse.move(1, 1);
      await page.locator(".n-over").waitFor({ state: "detached", timeout: 5000 });
      await only_([["slow", 0]]);
      const [id] = await ids();
      await read(id);
      await page.locator("[data-pane] [data-opens]").first().click();
      await wait(400);
      const box = page.locator(".n-over");
      await box.getByRole("button", { name: "Push", exact: true }).click();
      await wait(80);
      await run((which) => notices.put((all) => ({ works: { [which]: { ...all.works[which], since: all.works[which].since - 10_000 } } })), id);
      const at = await middle(box.getByRole("button", { name: "Stop", exact: true }));
      await page.mouse.move(...at, { steps: 3 });
      await page.mouse.click(...at);
      await wait(gap);
      await page.mouse.click(...at);
      await wait(1500);
      const text = await box.innerText();
      said(`more: Stop twice in a pane's card, ${gap} ms apart: nothing starts, and it says what the branch has`, (await run(() => Object.keys(notices.q().works).length)) === 0 && (await ids()).length === 1 && /still has/.test(text), text.slice(-90));
      await page.keyboard.press("Escape");
    }
    await open("stop=hand&waiting=0&halt=lost");
    const { stop, box } = await running(10, "card");
    await stop.click();
    await wait(1700);
    const push = box.getByRole("button", { name: "Push", exact: true });
    said("more: the forge does not answer after a Stop: Push stays off, and it says so", (await off(push)) && /may have been sent/.test(await box.innerText()), (await box.locator(".n-stopped").innerText()));
    await page.keyboard.press("Tab");
    await box.getByRole("button", { name: "Ask the forge again" }).click();
    await wait(1700);
    said("more: asked again, it says what is there and Push is back", !(await off(push)) && /still has/.test(await box.innerText()), (await box.locator(".n-stopped").innerText()));
    await open("stop=hand&waiting=0");
    // "Always allow" in the menu, clicked twice with another ask under it.
    for (const gap of [120, 600, 1300]) {
      await only_([["permission", "hidden"], ["permission", "hidden"], ["question", "hidden"]]);
      await card((await ids())[0]).getByRole("button", { name: /^(Other|Always)…$/ }).click();
      await wait(250);
      const item = page.getByRole("menuitem", { name: /^Always allow in this project/ });
      const says = await item.innerText();
      const at = await middle(item);
      await page.mouse.move(...at, { steps: 3 });
      await page.mouse.click(...at);
      await wait(gap);
      await page.mouse.click(...at);
      await wait(400);
      said(`more: a menu's answer clicked twice, ${gap} ms apart, answers what it named and no more`, /and 1 waiting now/.test(says) && (await ids()).length === 1 && (await ids())[0].startsWith("question"), `"${says}", left: ${await ids()}`);
    }
    // From its first frame the menu stands still: its rows do not move under a quick press.
    await only_([["permission", "hidden"], ["permission", "hidden"], ["question", "hidden"]]);
    await run(() => { window.stood = new Set(); const until = performance.now() + 1500; const look = () => { const rows = [...document.querySelectorAll('[aria-label="Other answers"] [role=menuitem]')].map((one) => { const at = one.getBoundingClientRect(); return `${Math.round(at.top / 4)} ${Math.round(at.height)} ${Math.round(at.width)}`; }).join(" | "); if (rows) window.stood.add(rows); if (performance.now() < until) requestAnimationFrame(look); }; look(); });
    await card((await ids())[0]).getByRole("button", { name: /^(Other|Always)…$/ }).click();
    await wait(1500);
    const stood = await run(() => [...window.stood]);
    said("more: the menu keeps its width and the height of its rows from its first frame on", stood.length > 0 && new Set(stood.map((one) => one.replace(/(^|\| )\d+ /g, "$1"))).size === 1, stood.join("  /  "));
    await page.keyboard.press("Escape");
    // The question asked once more, its own yes pressed twice.
    await only_([["risky", "hidden"], ["risky", "hidden"]]);
    const [id] = await ids();
    await card(id).locator("[data-yes]").click();
    await page.mouse.move(1, 1);
    await wait(200);
    const yes = await middle(card(id).locator(".n-once button").first());
    await page.mouse.click(...yes);
    await wait(500);
    await page.mouse.click(...yes);
    await wait(400);
    said("more: the second yes pressed twice answers one ask", (await ids()).length === 1, `${(await ids()).length} left of 2`);
    // It is withdrawn while its changes are read.
    for (const how of ["elsewhere", "ran out"]) {
      await only_([["ci2", "hidden"], ["question", "hidden"]]);
      const one = (await ids()).find((two) => two.startsWith("ci2"));
      await card(one).getByRole("button", { name: "View changes" }).click();
      await wait(900);
      await run(() => { window.typed = ""; });
      if (how === "ran out") await runOut(one); else await without(one, how);
      await wait(700);
      const now = await on();
      await page.keyboard.press("Enter");
      await wait(150);
      said(`more: over while its changes are read (${how}): the keyboard is on the word, Enter goes nowhere`, /Push 7 files/.test(now) && (await typed()) === "" && (await ids()).length === 1, now);
    }
    // Half an answer in one ask, and another is withdrawn above it.
    await only_([["reach", "hidden"], ["question", "hidden"]]);
    const [above, mine] = await ids();
    await card(mine).getByRole("button", { name: /^Write an answer/ }).click();
    await page.keyboard.type("Half to ev");
    await without(above, "elsewhere");
    await page.keyboard.type("en, always");
    await wait(300);
    said("more: writing goes on while another ask is withdrawn", (await page.locator(".n-reply textarea").inputValue()) === "Half to even, always", await page.locator(".n-reply textarea").inputValue());
  },
};
try {
  for (const [name, part] of Object.entries(parts)) {
    if (only.length && !only.some((one) => name === one || (/^\d$/.test(one) && name.startsWith(one)))) continue;
    const from = Date.now();
    try { await part(); } catch (error) { said(`${name} could not be pressed to its end`, false, String(error).split("\n").slice(0, 2).join(" ")); }
    if (page.troubles.length) said("no errors on the page", false, page.troubles[0]);
    console.log(`     ${name}: ${Math.round((Date.now() - from) / 1000)} s`);
  }
} finally { await browser.close().catch(() => undefined); }
console.log(bad ? `${bad} bad` : "all good");
process.exitCode = bad ? 1 : 0;
