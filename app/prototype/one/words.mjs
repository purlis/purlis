// PROTOTYPE (#10909), throwaway: never merged. Nothing that is typed to a chat is lost, in any state, and who wrote last gets the
// "to read" (160 M1, M2), with real keys. `node one/words.mjs [theme]`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const [theme = "dark"] = process.argv.slice(2);
const { browser, page, errors } = await open({ query: `?theme=${theme}&bar=off&waiting=0`, width: 1440, height: 900, scale: 2 });
page.setDefaultTimeout(8000);
mkdirSync("shots/words", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : more); };
const run = (what, more) => page.evaluate(what, more), wait = (ms) => page.waitForTimeout(ms);
const until = async (what, ms = 9000) => { for (const at = Date.now(); Date.now() - at < ms; await wait(120)) if (await what()) return true; return false; };
const chat = (id) => run((id) => { const s = window.whole.get(); return { ...s.chats[id], wrote: s.wrote[id]?.says, words: s.words[id], rest: s.rest[id], past: s.past.filter((one) => one.chat === id).length }; }, id);
const pane = (id) => page.locator(`[data-pane="${id}"]`).first();
const screen = async (id) => (await pane(id).innerText()).replace(/\s+/g, " ") + (await run((id) => (document.querySelector(`[data-pane="${id}"] .xterm-rows`)?.textContent ?? "").replace(/\s+/g, " "), id));
const shot = (name) => page.screenshot({ path: `shots/words/${name}-${theme}.png` });
const into = async (id) => { await run((id) => window.whole.open(id), id); await wait(500); await pane(id).locator(".xterm-helper-textarea").focus(); };
const find = (kind) => run((kind) => { const s = window.whole.get(), ws = s.ws[s.project]; const mine = s.order.map((id) => s.chats[id]).filter((one) => one.project === s.project && one.ws === ws); return (kind === "task" ? mine.find((one) => one.from !== undefined && ["ended", "idle"].includes(one.state)) : mine.filter((one) => one.from === undefined && one.state === "ended")[kind])?.id; }, kind);

const done = "0:15", GONE = "0:29";
await run((id) => window.whole.set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state: "ended", doing: "Finished 4 min ago", news: true } } })), done);
await into(done);
check("a finished chat has its prompt and no card over it", (await pane(done).locator(".w-prompt .w-rests").count()) === 0 && (await chat(done)).state === "ended");
await page.keyboard.type("Shorten its name too"); await page.keyboard.press("Enter"); await wait(300);
check("it takes words at once, and works", (await chat(done)).wrote === "Shorten its name too" && (await chat(done)).state === "working", JSON.stringify(await chat(done)));
check("they stand in its terminal", /Shorten its name too/.test(await screen(done)));
check("it answers, and is to read again", await until(async () => (await chat(done)).news && (await chat(done)).state === "ended"));
await shot("finished");

const task = await find("task");
const other = await run((not) => { const s = window.whole.get(); return s.order.find((id) => s.chats[id].project === s.project && s.chats[id].ws === s.ws[s.project] && !not.includes(id) && s.chats[id].from === undefined); }, [task, done]);
await into(task); await page.keyboard.type("Look at the callers as well"); await page.keyboard.press("Enter"); await wait(200);
await run((id) => window.whole.open(id), other);
check("a task the person wrote to comes back to read", await until(async () => (await chat(task)).news), JSON.stringify(await chat(task)));
check("and has its line in Log", (await chat(task)).past === 1);
await wait(300);
const light = await run((id) => {
  const of = (row) => { const name = row?.querySelector(".w-name, [data-part='label'], .calm-name") ?? row; const pen = document.createElement("canvas").getContext("2d"); pen.fillStyle = getComputedStyle(name).color; pen.fillRect(0, 0, 1, 1); const [r, g, b] = pen.getImageData(0, 0, 1, 1).data; return { light: r + g + b, weight: Number(getComputedStyle(name).fontWeight) }; };
  const s = window.whole.get(), row = (id) => document.querySelector(`[data-row="${CSS.escape(id)}"]`);
  const idle = s.order.find((id) => s.chats[id].state === "idle" && !s.chats[id].news && row(id));
  return { it: row(id) && of(row(id)), idle: idle && of(row(idle)) };
}, task);
check("its row is never paler than an idle one", !light.it || !light.idle || (theme === "dark" ? light.it.light >= light.idle.light : light.it.light <= light.idle.light), JSON.stringify(light));
check("its row can be seen", Boolean(light.it));
await shot("task");

// Its program is gone, for every reason there is.
const gone = GONE;
for (const how of ["ended", "failed", "host-idle", "host-turn", "not-back", "gone"]) {
  await run(([id, how]) => window.whole.set((s) => ({ rest: { ...s.rest, [id]: how }, words: {}, chats: { ...s.chats, [id]: { ...s.chats[id], state: how === "ended" ? "ended" : "failed" } } })), [gone, how]);
  await into(gone);
  await page.keyboard.type(`Go on with ${how}`); await wait(200);
  const field = pane(gone).locator(".w-rests-reply textarea");
  check(`${how}: typing opens a field on the card with every letter`, (await field.count()) === 1 && (await field.inputValue()) === `Go on with ${how}`, (await field.count()) ? await field.inputValue() : await screen(gone));
  if (how === "ended") { await shot("ended"); check("its button says Resume and send", (await pane(gone).getByRole("button", { name: "Resume and send" }).count()) === 1); }
  await page.keyboard.press("Enter");
  const went = how === "gone" ? () => run((says) => Object.values(window.whole.get().wrote).some((one) => one.says === says), `Go on with ${how}`) : async () => (await chat(gone)).wrote === `Go on with ${how}`;
  check(`${how}: Return brings it back and sends them`, await until(went), JSON.stringify(await chat(gone)));
  await wait(200);
}
for (const how of ["restoring", "slow", "resuming", "waking", "link", "link-long", "key", "moving", "hibernated"]) {
  await run(([id, how]) => window.whole.set((s) => ({ rest: { ...s.rest, [id]: how }, words: {}, chats: { ...s.chats, [id]: { ...s.chats[id], state: "working" } } })), [gone, how]);
  await into(gone); await wait(400);
  await page.keyboard.type("Kept here"); await wait(300);
  check(`${how}: what is typed is in sight`, /Kept here/.test(`${await screen(gone)} ${await pane(gone).locator("textarea").evaluateAll((all) => all.map((one) => one.value).join(" "))}`), await screen(gone));
}
check("no error in the console", errors.length === 0, errors.join(" | ").slice(0, 700));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
