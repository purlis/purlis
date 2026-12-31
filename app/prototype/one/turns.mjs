// PROTOTYPE (#10909), throwaway: never merged. ONE STATE OF A CHAT (199): after every answer of every kind the row, the tab, what Stop counts and
// the pane's last line say the same. A planted fault (a stopped chat "goes on" once its ask is gone) must be found.
// `node one/turns.mjs [theme] [width] [height]`
const [theme = "dark", w = "1440", h = "900"] = process.argv.slice(2);
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const { browser, page: first, errors } = await open({ query: `?theme=${theme}`, width: Number(w), height: Number(h) });
const KINDS = ["permission", "ci2", "merge", "reach", "question", "keep", "login", "run", "tag", "release", "dispatch", "secret", "stopped"];
const HOWS = ["yes", "no", "over", "elsewhere"];
let bad = 0;
const say = (...all) => { bad += 1; console.log("BAD", ...all); };

const ready = async (page) => {
  const id = await page.evaluate(() => { const { get, set, open: go } = window.whole, s = get(), one = Object.values(s.chats).find((two) => two.project === s.project && two.state === "working" && two.from === undefined && !two.id.includes("new")); set({ stopped: null, view: "chats" }); go(one.id); return one.id; });
  await page.waitForTimeout(800);
  return id;
};
/** What each place says of it now. */
const read = (page, id) => page.evaluate((id_) => {
  const s = window.whole.get(), chat = s.chats[id_], row = document.querySelector(`[data-view="chats"] [data-row="${CSS.escape(id_)}"]`), tab = document.querySelector('.w-tabs [role=tab][aria-selected="true"]'), pane = document.querySelector(`[data-pane="${CSS.escape(id_)}"]`);
  const term = window.notices.terms.get(id_), lines = []; if (term) for (let at = 0; at < term.buffer.active.length; at += 1) { const line = term.buffer.active.getLine(at).translateToString(true).trim(); if (line && !/^[>❯]/.test(line)) lines.push(line); }
  const stop = document.querySelector(".w-stop-all")?.innerText ?? "Stop 0", card = pane?.querySelector(".w-rests")?.innerText ?? "";
  return { state: chat.state, doing: chat.doing, row: row?.querySelector("[data-state]")?.dataset.state ?? null, rowSays: row?.innerText.replaceAll("\n", " ") ?? "", tab: tab?.querySelector("[data-state]")?.dataset.state ?? null, stop: Number(/\d+/.exec(stop)?.[0] ?? 0), last: lines.at(-1) ?? "", rest: s.rest[id_] ?? null, card, said: window.notices.q().said, asks: s.asks.filter((one) => one.chat === id_).length };
}, id);

/** One ask of one kind, ended one way: what does not agree afterwards. */
async function one(page, id, kind, how) {
  const no = [], must = (says, is) => { if (!is) no.push(says); };
  await page.evaluate(([id_, kind_]) => { const { get, set } = window.whole, s = get(), { [id_]: _, ...rest } = s.rest; set({ rest, result: null, chats: { ...s.chats, [id_]: { ...s.chats[id_], state: "working", doing: "Thinking" } } }); const ask = window.notices.make(kind_, id_); window.turn = { ...ask, yes: ask.yes && { ...ask.yes, ms: 30, steps: undefined }, refuses: undefined, brief: undefined }; window.notices.add(window.turn); }, [id, kind]);
  await page.waitForTimeout(110);
  const asked = await read(page, id);
  must("while it asks, row and tab wear the hand", asked.state === "needs" && asked.tab === "needs" && (asked.row === null || asked.row === "needs"));
  await page.evaluate(([id_, how_]) => { const { yes, no: deny, finish, withdraw } = window.notices, ask = window.turn; if (how_ === "yes") { if (ask.yes) void yes(ask); else finish(ask.id, "Answered: yes"); } else if (how_ === "no") { if (ask.no) void deny(ask); else finish(ask.id, "Answered: no"); } else if (how_ === "over") finish(ask.id, "Ran out. The chat was told no", "over"); else withdraw([ask.id], "elsewhere"); void id_; }, [id, how]);
  await page.waitForFunction((id_) => !window.notices.q().asks.some((ask) => ask.chat === id_), id);
  await page.waitForTimeout(kind === "stopped" && how === "yes" ? 2700 : 170);
  const now = await read(page, id), stopped = kind === "stopped", back = stopped && how === "yes";
  must(`row and tab agree (${now.row}, ${now.tab}, ${now.state})`, (({ is }) => now.tab === is && (now.row === null || now.row === is))({ is: now.state === "idle" && /^Back, waits/.test(now.doing) ? "needs" : now.state }));
  must(`Stop counts it as it is (${asked.stop} then ${now.stop})`, now.stop === asked.stop + (now.state === "working" ? 1 : 0));
  if (back) {
    must("it is back and waits", now.state === "idle" && now.rest === null && /Back, waits for you/.test(now.doing));
    must("it is said, and not that it goes on", /is back and waits for your word/.test(now.said) && !/goes on/.test(now.said));
    must("the pane does not say that it works", !/Working…/.test(now.last));
  } else if (stopped) {
    must("it stays stopped", now.state === "failed" && now.rest === "host-turn" && /Stopped/.test(now.doing));
    must("the pane says that it stopped", /session host stopped/.test(now.card));
  } else {
    must("it goes on", now.state === "working");
    must("the pane's last line says so", how !== "yes" && how !== "no" ? true : /Working…/.test(now.last));
  }
  return { no, now };
}
const id = await ready(first);
if (await first.evaluate((id_) => !document.querySelector(`[data-view="chats"] [data-row="${CSS.escape(id_)}"]`), id)) console.log("note: its row is not in sight here, so only the tab is compared");
let n = 0;
for (const kind of KINDS) for (const how of HOWS) { const { no, now } = await one(first, id, kind, how); n += 1; if (no.length) say(kind, how, "|", no.join("; "), "|", bad < 5 ? JSON.stringify(now).slice(0, 500) : ""); }
console.log(`${n} answers looked at`);

// By hand: Tab reaches Resume first, Dismiss has an Undo that brings the ask back and counts it as nobody at work.
{
  const before = await read(first, id);
  await first.evaluate((id_) => { const s = window.whole.get(); window.whole.set({ chats: { ...s.chats, [id_]: { ...s.chats[id_], state: "working" } } }); window.turn = window.notices.make("stopped", id_); window.notices.add(window.turn); }, id);
  await first.waitForTimeout(300);
  await first.evaluate(() => { const { put } = window.notices; put({ turned: { [window.turn.id]: true } }); window.whole.set({ side: "asks" }); });
  await first.keyboard.press("Meta+Shift+I").catch(() => {}); await first.waitForTimeout(600);
  const card = first.locator(`[data-kind=stopped][data-ask="${await first.evaluate(() => window.turn.id)}"]`).first();
  if (await card.count() === 0) say("the stopped card did not show");
  else {
    await card.evaluate((el) => el.focus()); await first.keyboard.press("Tab"); await first.waitForTimeout(80);
    const on = await first.evaluate(() => document.activeElement?.innerText); if (on !== "Resume") say("Tab reaches Resume first, not", on);
    await first.waitForTimeout(1900); await card.getByRole("button", { name: "Dismiss" }).click(); await first.waitForTimeout(400);
    const gone = await read(first, id); if (gone.state !== "failed" || gone.asks !== 0) say("Dismiss keeps it stopped", gone.state, gone.asks);
    const undo = first.getByRole("button", { name: "Undo" }).first(); if (await undo.count() === 0) say("Dismiss has an Undo");
    else { await undo.click(); await first.waitForTimeout(300); const back = await read(first, id); if (back.asks !== 1 || back.state !== "needs") say("Undo brings the ask back", back.asks, back.state); if (back.stop !== gone.stop) say("an ask of a stopped chat is not at work", gone.stop, back.stop); }
  }
  void before;
}
// The same words twice, a second ask in another project, and one that runs out within a minute.
{
  const got = await first.evaluate(async () => {
    const { make, add, q } = window.notices, s = window.whole.get(), far = Object.values(s.chats).filter((one) => one.project === 1), out = [], wait = (ms) => new Promise((end) => setTimeout(end, ms));
    const icon = () => document.querySelector(".w-project-now .w-elsewhere")?.innerText.trim() ?? "";
    const heard = []; const live = [...document.querySelectorAll("p[role=status].sr-only")]; new MutationObserver(() => { const says = live.map((one) => one.textContent).join(""); if (says) heard.push(says); }).observe(live[0], { childList: true, characterData: true, subtree: true });
    window.notices.put({ asks: [] }); await wait(100);
    for (let at = 0; at < 2; at += 1) { add(make("question", far[0].id, 1)); await wait(1000); out.push(icon()); }
    const mine = Object.values(s.chats).filter((one) => one.project === s.project).slice(0, 3); heard.push("--");
    for (const [at, one] of mine.entries()) add({ ...make("permission", one.id), ...(at === 1 ? { until: Date.now() + 60_000 } : {}) }); await wait(1000);
    return { out, heard, said: q().said };
  });
  if (got.out[1] !== "2") say("a second ask elsewhere is a number at its icon", JSON.stringify(got.out));
  if (got.heard.slice(0, got.heard.indexOf("--")).filter((one) => /^Needs you/.test(one)).length < 2) say("the same words are said twice", JSON.stringify(got.heard));
  if (!/^3 more need you, one within (59|60) seconds/.test(got.said)) say("the one that runs out is named", got.said);
}
await first.screenshot({ path: `shots/turns-${theme}-${w}.png` });
// End names what is open.
{
  const says = await first.evaluate(async (id_) => { const { make, add, put } = window.notices, ask = make("keep", id_); put({ asks: [] }); add(ask); put({ drafts: { [ask.id]: "Until it is paid" } }); window.whole.ask({ is: "end", id: id_ }); await new Promise((end) => setTimeout(end, 300)); return document.querySelector('[role="alertdialog"]')?.innerText ?? ""; }, id);
  if (!/It asks: How long is a basket kept\?.*Your answer is not sent\./s.test(says)) say("End names the ask and the answer", says);
  await first.screenshot({ path: `shots/turns-end-${theme}-${w}.png` });
}
// The planted fault.
{
  const page = await first.context().newPage(); await page.setViewportSize({ width: Number(w), height: Number(h) });
  const at = new URL(first.url()); at.searchParams.set("plant", "goeson"); await page.goto(at.href); await page.waitForFunction(() => window.whole); await page.waitForTimeout(1200);
  const { no } = await one(page, await ready(page), "stopped", "no");
  if (no.length === 0) say("the planted fault was not found"); else console.log("ok  planted and found |", no.join("; "));
}
if (errors.length) say("errors", errors.slice(0, 2).join(" | "));
console.log(bad ? `FAIL ${bad}` : "PASS");
await browser.close();
