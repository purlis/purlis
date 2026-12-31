// PROTOTYPE (#10909), throwaway: never merged. 170: each ask's way to its changes shows what it asks for: the same place, branch
// and number of files. And Stop: it asks, and then nothing in its scope turns or waits.
import { open } from "./look.mjs";
const { browser, page, errors } = await open({ query: "?waiting=0" }); page.setDefaultTimeout(6000);
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what);
let bad = 0; const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : more); };
for (const kind of ["small", "owners", "ci2", "ci6", "merge", "tag", "release", "dispatch", "save"]) {
  await run(() => { window.notices.put({ asks: [], ended: [], shows: null, works: {}, troubles: {}, stops: {} }); }); await wait(200);
  const has = await run((kind) => { try { const one = { ...window.notices.make(kind, window.notices.HIDDEN), until: undefined }; window.notices.put({ asks: [one], turned: { [one.id]: true }, scope: "project" }); return { short: one.short, where: one.where, n: (one.files?.length ?? 0) + (one.others?.length ?? 0) }; } catch { return null; } }, kind);
  await page.mouse.move(700, 850);
  if (!has) { console.log("     no", kind); continue; }
  await wait(1900);
  const view = page.locator('[data-view="asks"] [data-ask]').getByRole("button", { name: /^(View|Read)/ }).first();
  if (!(await view.count())) { console.log("    ", kind, "has no way to changes:", has.short); continue; }
  console.log("     presses", await view.innerText()); await view.click(); await wait(1200);
  const got = await run(() => { const one = document.querySelector(".n-view"); return one ? { on: "n-view", says: one.innerText.slice(0, 260).replace(/\n+/g, " | "), files: one.querySelectorAll("[data-file]").length } : { on: document.querySelector(".w-pane[data-front]")?.ariaLabel, says: document.querySelector(".w-pane[data-front]")?.innerText.slice(0, 200) }; });
  check(`${kind} (${has.short}, ${has.n} files)`, (got.on !== "n-view" && has.n === 1 && await page.locator('[data-view="asks"] [data-ask]').first().evaluate((one) => /[−+]\d|minutes|@acme/.test(one.innerText))) || got.on === "n-view" && (has.n === 0 || got.files === has.n || got.says.includes(`${has.n} files`)), JSON.stringify(got));
}
await run(() => window.notices.put({ asks: [], shows: null })); await wait(500);
await page.getByRole("button", { name: /^Stop \d+ chats? in/ }).click(); await wait(1000);
check("Stop asks", await page.getByRole("dialog").count() === 1, "it stopped at once");
if (await page.getByRole("dialog").count()) { await wait(1200); await page.getByRole("dialog").getByRole("button", { name: /^Stop \d+ chats/ }).click(); await wait(1500); }
const left = await run(() => { const s = window.whole.get(), ws = s.chats["0:1"].ws; return Object.values(s.chats).filter((one) => one.project === 0 && one.ws === ws && ["working", "waiting"].includes(one.state)).map((one) => `${one.name}: ${one.state}, ${one.doing}`); });
check("after it nothing here works or waits", left.length === 0, left.join("; "));
check("no tab says it waits", !(await page.locator(".w-tab").allInnerTexts()).some((one) => /Waiting on|Thinking/.test(one)));
await page.getByRole("button", { name: /Let chats start/ }).first().click(); await wait(600);
check("letting chats start sets none of them to work", await run(() => { const s = window.whole.get(), ws = s.chats["0:1"].ws; return s.stopped === null && !Object.values(s.chats).some((one) => one.project === 0 && one.ws === ws && ["working", "waiting"].includes(one.state)); }));
check("no error", errors.length === 0, errors.join("; "));
console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
