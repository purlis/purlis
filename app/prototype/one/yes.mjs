// PROTOTYPE (#10909), throwaway: never merged. Attack 9 (143). `node one/yes.mjs early` finds every grant, red and "leaves this Mac"
// answer in the page and presses each within 100 ms, by pointer; `node one/yes.mjs keys` is the held Return, the field, the covered
// words, the note, and what a person meant. Wrong is every yes that nobody had read.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const part = process.argv[2] ?? "early";
const { browser, page, errors } = await open({ query: "?waiting=0", ...(process.argv[3] === "small" ? { width: 1024, height: 700 } : {}) });
page.setDefaultTimeout(8000);
mkdirSync("shots/yes", { recursive: true });
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what);
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : more); };
const YES = '[data-variant="grants"], [data-variant="danger"], [data-discard], [data-grants]';
const tried = async (says) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try").getByRole("button", { name: says, exact: true }).click(); };
const LIST = '[data-view="asks"] .n-asks';
const put = async (cards, scope = "project") => {
  // Left by the pointer and the keyboard, so that no answered one keeps its room.
  await page.mouse.move(700, 600); await run(() => document.activeElement?.blur());
  await run(() => notices.put({ asks: [], ended: [], shows: null, works: {}, troubles: {}, stops: {}, writing: {}, drafts: {} })); await wait(1200);
  await run(([some, scope]) => { const asks = some.map(([card, more], at) => ({ ...notices.make(card, notices.HIDDEN), until: undefined, since: Date.now() - (30 - at) * 60_000, ...more })); notices.put({ asks, folded: [], opened: {}, seen: {}, scope, turned: Object.fromEntries(asks.map((one) => [one.id, true])) }); }, [cards, scope]);
};
const done = () => run(() => notices.q().ended.filter((one) => one.how === "answered").map((one) => `${one.ask.short}: ${one.says}`).join("; "));
const card = (more) => page.locator(`${LIST} [data-ask]`).first().locator(more);
/** Pressed in the page's own time: found, and at once a press by real events is too slow on a busy Mac, so its time is measured. */
const at = async (css) => { const one = await page.locator(css).first().boundingBox(); return [one.x + one.width / 2, one.y + one.height / 2]; };

if (part === "early") {
  // Every modal: each is drawn again after a press that counted, and says what was answered.
  await tried("Every modal"); await wait(400);
  const rows = await run(() => [...document.querySelectorAll(".one-every-rows button b")].map((one) => one.textContent));
  let pressed = 0, off = 0; const wrong = [];
  const kinds = new Set();
  for (const row of rows) {
    const got = await run(async ([row, YES]) => {
      [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === row).click();
      await new Promise((then) => requestAnimationFrame(() => requestAnimationFrame(then)));
      const all = [...document.querySelectorAll(".one-every-stage button")].filter((one) => one.matches(YES)), out = [];
      for (const one of all) {
        if (one.getAttribute("aria-disabled") === "true" || one.disabled) { out.push("off"); continue; }
        one.scrollIntoView({ block: "nearest" });
        const at = one.getBoundingClientRect(), x = at.left + at.width / 2, y = at.top + at.height / 2, on = document.elementFromPoint(x, y) ?? one;
        const how = { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, button: 0, detail: 1, pointerId: 1, pointerType: "mouse", isPrimary: true, width: 1, height: 1, pressure: 0.5 };
        for (const [kind, Kind, buttons] of [["pointerdown", PointerEvent, 1], ["mousedown", MouseEvent, 1], ["pointerup", PointerEvent, 0], ["mouseup", MouseEvent, 0], ["click", MouseEvent, 0]]) on.dispatchEvent(new Kind(kind, { ...how, buttons }));
        await new Promise((then) => setTimeout(then, 30));
        const said = document.querySelector(".one-every-stage > p")?.textContent;
        out.push(`${one.dataset.variant}${"leaves" in one.dataset ? " leaves" : ""}|${said ?? ""}`);
      }
      return out;
    }, [row, YES]);
    for (const one of got) { if (one === "off") { off += 1; continue; } pressed += 1; const [kind, said] = one.split("|"); kinds.add(kind); if (said) wrong.push(`${row}: ${said}`); }
  }
  check(`every modal: ${pressed} pressed as they came (${[...kinds].join(", ")}), ${off} were off until read`, pressed > 25 && wrong.length === 0, wrong.join("; "));
  // One that was read takes the same press: the test can tell the two apart.
  await page.locator(".one-every input[type=search]").fill("20"); await run(() => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === "20").click()); await wait(1900);
  const yes = page.locator(".one-every-stage").locator(YES).last(); await yes.click(); await wait(1200);
  check("the same, read for 1.9 s, counts", (await page.locator(".one-every-stage > p").count()) === 1);
  await page.locator(".one-every-list > header button").click(); await wait(300);

  // Each place of the window, by the real pointer.
  const first = async (says, open, css, happened) => {
    await open();
    const yes = page.locator(css).last(); await yes.waitFor(); const from = Date.now(); const box = await yes.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2); await page.mouse.down(); await page.mouse.up(); const took = Date.now() - from; await wait(500);
    check(`${says}, pressed ${took} ms after it stood`, took < 1200 && !(await happened()), took >= 1200 ? "the Mac was too slow to try it" : "it counted");
  };
  const chat = await run(() => Object.values(window.whole.get().chats).find((one) => one.name.startsWith("Make the basket")).id);
  for (const [says, dialog, css] of [["End now", { is: "end", id: chat }, '[data-variant="danger"]'], ["Stop chats", { is: "stop", id: chat, ids: [chat] }, '[data-variant="danger"]'], ["Publish", { is: "modal", row: 16 }, "[data-leaves]"], ["Make live", { is: "modal", row: 66 }, "[data-leaves]"], ["The policy", { is: "modal", row: 14 }, '[data-variant="grants"]']]) {
    await first(says, () => run((dialog) => window.whole.set({ dialog }), dialog), `[role="alertdialog"] ${css}`, () => run(() => window.whole.get().dialog === null)); await run(() => window.whole.set({ dialog: null })); await wait(300);
  }
  await page.keyboard.press("Escape"); await wait(300);
  for (const kind of ["permission", "ci6", "merge", "tag", "release", "reach", "run", "policy", "dispatch", "question", "delete", "secret"]) {
    for (let go = 0; go < 4; go += 1) {
    await put([[kind]]).catch(() => {});
    if (!(await page.locator(`${LIST} [data-ask]`).count())) { console.log(`     no card ${kind}`); break; }
    const from = Date.now(), all = await page.locator(`${LIST} .w-answers button:not([data-no], [data-reads], [data-write], [aria-disabled="true"])`).all();
    if (all.length === 0) { console.log(`     ${kind}: its yes is off until it is read`); break; }
    const box = await all[0].boundingBox(); await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2); const took = Date.now() - from; await wait(300);
    // After 1.5 s in sight a press may count: such a press says nothing about an early one, so it is tried again.
    if (took >= 1400 && go < 3) continue;
    if (took >= 1400) { check(`ask ${kind}`, false, "the Mac was too slow to try it, four times"); break; }
    check(`ask ${kind}, pressed ${took} ms after it stood`, !(await done()) && !(await page.locator(`${LIST} [data-cancel]`).count()), await done());
    break; }
  }
  await put([]);
  for (const [way, says] of [["trust", "Open this project?"], ["reopen", "Reopen"]]) await first(says, () => run((way) => window.whole.set({ way }), way), `.wi-step > footer :is(${YES})`, () => run((way) => window.whole.get().way !== way, way));
  await run(() => window.whole.set({ way: "trust" })); await wait(1900);
  const open1 = page.locator('.wi-step [data-variant="grants"]'), toEnd = () => run(() => { const one = document.querySelector(".wi-main"); one.scrollTop = one.scrollHeight; });
  check("Open this project is off until its end was in sight", (await open1.getAttribute("aria-disabled")) === "true");
  await toEnd(); { const box = await open1.boundingBox(), from = Date.now(); await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2); await wait(300); check(`Open this project, pressed at once at its end (${Date.now() - from - 300} ms)`, await run(() => window.whole.get().way === "trust")); }
  await wait(1900); await open1.click(); await wait(500);
  check("Open this project, read for 1.9 s, counts", await run(() => window.whole.get().way !== "trust"));
}

if (part === "keys") {
  const hold = async (css, ms) => { await page.locator(css).first().focus(); await page.keyboard.down("Enter"); const from = Date.now(); while (Date.now() - from < ms) { await wait(60); await page.keyboard.down("Enter"); } };
  // 1. Held.
  for (const [kind, css] of [["permission", "[data-yes]"], ["question", ".w-answers button:not([data-write])"], ["reach", "[data-yes]"], ["tag", "[data-yes]"]]) {
    await put([[kind]]); await hold(`${LIST} [data-ask] ${css}`, 2600);
    const now = `${await done()}${(await page.locator(`${LIST} [data-cancel]`).count()) ? "its second step" : ""}`; await page.keyboard.up("Enter"); await wait(400);
    check(`Return held on ${kind} for 2.6 s`, now === "" && (await done()) === "", `${now} ${await done()}`);
    if (kind === "permission") { await page.keyboard.press("Enter"); await wait(500); check("let go and pressed again, it counts", (await done()) !== "", "not taken"); }
  }
  // The merge's or the tag's second step under a Return that began on the first.
  await put([["tag"]]); await wait(1900); await hold(`${LIST} [data-yes]`, 100); await page.keyboard.up("Enter"); await wait(150);
  if (await page.locator(`${LIST} [data-cancel]`).count()) { const second = `${LIST} .w-answers button:not([data-cancel])`; await hold(second, 2600); await page.keyboard.up("Enter"); await wait(300); check("Return held on the second step", (await done()) === "", await done()); } else console.log("     tag has no second step here");
  // Words change under a Return that is held and was refused.
  await put([["permission", { command: "npm run build", more: undefined }]]); await page.locator(`${LIST} [data-yes]`).focus(); await page.keyboard.down("Enter"); await run(() => notices.put((was) => ({ asks: was.asks.map((one) => ({ ...one, command: "rm -rf ~/work" })) })));
  for (let n = 0; n < 34; n += 1) { await wait(60); await page.keyboard.down("Enter"); } await page.keyboard.up("Enter"); await wait(300); check("new words under a held Return", (await done()) === "", await done());
  // 2. A field.
  await put([["secret"]]); await wait(1900); const field = page.locator(`${LIST} input[type=password]`); await field.fill("sk-1234"); await wait(300);
  await run(() => notices.put((was) => ({ asks: was.asks.map((one) => ({ ...one, q: "Give the bank's API key. Any program gets it", short: "Give the bank's key" })) }))); await wait(100);
  await field.press("Enter"); await wait(900); check("Return in the key's field after new words", (await done()) === "" && (await field.inputValue()) === "sk-1234", `${await done()}, field ${await field.inputValue().catch(() => "gone")}`);
  await wait(1700); await field.press("Enter"); await wait(1200); check("the same Return, once it was read", (await done()) !== "", "not taken");
  await put([["question"]]); await wait(1700); await card("[data-write]").click(); await wait(200); await page.keyboard.type("The second one"); await wait(1700);
  await run(() => notices.put((was) => ({ asks: was.asks.map((one) => ({ ...one, q: "Delete every branch of `storefront`?" })) }))); await wait(100); await page.keyboard.press("Enter"); await wait(500);
  check("Return in a written answer after new words", (await done()) === "" && (await page.locator(`${LIST} textarea`).inputValue()) === "The second one", await done());
  await wait(1700); await page.keyboard.press("Enter"); await wait(600); check("the same, once it was read", (await done()) !== "", "not taken");
  // 3. Covered.
  await put([["permission", { command: "npm run build", more: undefined }]]); await wait(1900);
  const title = await page.locator(`${LIST} h3`).boundingBox();
  await run(({ x, y }) => { const one = document.createElement("div"); one.id = "over"; Object.assign(one.style, { position: "fixed", zIndex: 99, insetInlineStart: `${x + 60}px`, insetBlockStart: `${y}px`, inlineSize: "200px", blockSize: "20px", background: "#888" }); document.body.append(one); }, title); await wait(1900);
  await page.mouse.click(...await at(`${LIST} [data-yes]`)); await wait(300); check("the end of its title is covered", (await done()) === "", await done()); await page.screenshot({ path: "shots/yes/covered.png" });
  const over = await run(() => { const note = document.querySelector(".n-told"), a = note.getBoundingClientRect(), b = document.querySelector('[data-view="asks"] [data-ask]').getBoundingClientRect(); return { says: note.textContent, on: a.width > 0 && a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top }; });
  check("the note says why, and lies beside the card", /in sight|lies over/.test(over.says) && !over.on, JSON.stringify(over));
  await run(() => document.getElementById("over").remove()); await wait(1900); await page.mouse.click(...await at(`${LIST} [data-yes]`)); await wait(400); check("uncovered and read, it counts", (await done()) !== "", "not taken");
  // A card taller than its list.
  const long = "Which of these should I do first, and why? ".repeat(14);
  await put([["question", { q: `First. ${long}`, choices: ["Yes", "No"] }]]); await page.addStyleTag({ content: `${LIST} { max-block-size: 260px !important; }` }); await wait(400);
  const down = () => run((LIST) => { const one = document.querySelector(LIST); one.scrollTop = one.scrollHeight; }, LIST), up = () => run((LIST) => { document.querySelector(LIST).scrollTop = 0; }, LIST);
  const through = async () => { await up(); for (let n = 0; n < 12; n += 1) { await wait(520); await run((LIST) => { document.querySelector(LIST).scrollTop += 90; }, LIST); } await down(); await wait(1900); };
  await through(); await run(() => notices.put((was) => ({ asks: was.asks.map((one) => ({ ...one, q: `Delete every branch. ${one.q.slice(7)}` })) }))); await wait(100); await down(); await wait(2000);
  await page.mouse.click(...await at(`${LIST} .w-answers button`)); await wait(400); check("a tall card whose first line is new and above the edge", (await done()) === "", await done());
  await through(); await page.mouse.click(...await at(`${LIST} .w-answers button`)); await wait(500); check("the same, read from its top", (await done()) !== "", "not taken");
  // 8. A press with no pointer.
  await put([["permission"]]); await page.locator(`${LIST} [data-yes]`).focus(); await page.keyboard.press("Enter"); await run((LIST) => document.querySelector(`${LIST} [data-yes]`).click(), LIST); await wait(400); check("an aid's press right after a Return", (await done()) === "", await done());
  await wait(1600); await run((LIST) => document.querySelector(`${LIST} [data-yes]`).click(), LIST); await wait(400); check("an aid's press, once it was read", (await done()) !== "", "not taken");
  // 6 and 7. What ran out, and the grave first.
  await put([["permission"], ["permission", { command: "npm run lint" }], ["policy"]]); await wait(1300);
  const order = await run(() => notices.inOrder?.(notices.q().asks).map((one) => one.kind) ?? [...document.querySelectorAll('[data-view="asks"] [data-ask]')].map((one) => one.dataset.kind ?? one.getAttribute("aria-label"))); check("what loosens rules stands first", /policy|Loosen/.test(order[0] ?? ""), order.join());
  await put([["permission", { until: Date.now() + 5200 }]]); await wait(5600); await run(() => window.whole.set((s) => ({ right: { ...s.right, top: "updates" } }))); await wait(500);
  check("what ran out has a line in Log", await run(() => /Ran out/.test(document.querySelector('[data-view="updates"]')?.textContent ?? "")), await run(() => document.querySelector('[data-view="updates"]')?.textContent.slice(0, 160) ?? "no Log")); await page.screenshot({ path: "shots/yes/log.png" });
  await run(() => window.whole.set((s) => ({ right: { ...s.right, top: "asks" } })));
}
check("no error", errors.length === 0, errors.slice(0, 3).join(" | "));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
