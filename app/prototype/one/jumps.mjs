// PROTOTYPE (#10909), throwaway: never merged. "Nothing jumps" (180): checks 1, 2, 4 and 5 of attack 22, each with a planted fault that
// has to turn it red. `node one/jumps.mjs [width]`
import { open } from "./look.mjs";
const width = Number(process.argv[2] ?? 1440), height = width < 1200 ? 700 : 900;
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more).slice(0, 600)); };
const { browser, page, errors } = await open({ query: "?bar=off&waiting=0", width, height, scale: 1 });
page.setDefaultTimeout(5000);
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what), key = (one) => page.keyboard.press(one);
const chats = '[data-view="chats"] [data-row]';
if (!(await page.locator(chats).count())) { await page.getByRole("button", { name: /^Chats/ }).first().click(); await wait(400); }
const plant = (css) => run((css) => { document.querySelector("#plant")?.remove(); if (css) { const one = document.createElement("style"); one.id = "plant"; one.textContent = css; document.head.append(one); } }, css);

// ---- 1: what stands elsewhere, before and after a press, at rest
const boxes = () => run(() => Object.fromEntries([...document.querySelectorAll('.w-view[data-view="chats"] [data-row], .w-title button, .w-views button, .w-view > .w-head, .w-status > *')].filter((one) => one.getBoundingClientRect().width > 0 && one.checkVisibility()).map((one, at) => { const r = one.getBoundingClientRect(); return [`${one.dataset.row ?? one.getAttribute("aria-label")?.replace(/, .*/, "") ?? at}`, [r.left, r.top, r.width, r.height].map(Math.round)]; })));
const moved = (a, b) => Object.keys(a).filter((one) => b[one] && a[one].some((x, at) => Math.abs(x - b[one][at]) > 1)).map((one) => `${one}: ${a[one]} to ${b[one]}`);
const rows = () => run((css) => [...document.querySelectorAll(css)].filter((one) => { const r = one.getBoundingClientRect(), on = document.elementFromPoint(r.left + 60, r.top + r.height / 2); return on && one.contains(on) && !/^finished/.test(one.dataset.row); }).map((one) => one.dataset.row), chats);
const choose = async (id, low = false) => { const at = await page.locator(`${chats.replace("]", "]")}[data-row="${id}"]`).first().boundingBox(); await page.mouse.click(at.x + 70, at.y + (low ? at.height - 6 : at.height / 2)); };
const across = async () => { const out = []; for (const id of (await rows()).slice(0, 12)) { const was = await boxes(); await choose(id); await wait(450); out.push(...moved(was, await boxes()).map((one) => `${id}: ${one}`)); } return out; };
const still = await across(); check("1 choosing a chat moves nothing in Chats, the title bar or the rails", still.length === 0, still);
const panes = []; for (const at of [0, 1, 2, 0]) { const pane = page.locator(".w-pane").nth(at); if (!(await pane.count())) continue; const was = await boxes(); const r = await pane.boundingBox(); await page.mouse.click(r.x + r.width / 2, r.y + r.height - 30); await wait(350); panes.push(...moved(was, await boxes())); } check("1 nor does a press on a pane", panes.length === 0, panes);
await plant('[data-view="chats"] [data-row][aria-current="true"] { min-block-size: 64px !important; }'); check("1 planted: a chosen row that grows is seen", (await across()).length > 0);

// ---- 2: one spot pressed twice, 300 ms apart
const top = (await rows())[0]; const twice = async () => { const out = []; for (const id of (await rows()).slice(1, 9)) { if (id === top) continue; await choose(top); await wait(450); const at = await page.locator(`${chats}[data-row="${id}"]`).first().boundingBox(); const spot = [at.x + 70, at.y + at.height - 5]; const front = () => run(() => document.querySelector('[data-view="chats"] [data-row][aria-current="true"]')?.dataset.row);
  const under = () => run(([x, y]) => document.elementFromPoint(x, y)?.closest("[data-row]")?.dataset.row, spot), had = await under(); await page.mouse.click(...spot); await wait(300); const one = await front(), now = await under(); if (had !== now) out.push(`under the pointer ${had}, then ${now}`); await page.mouse.click(...spot); await wait(300); const two = await front(); if (one !== two) out.push(`${one}, then ${two}`); } return out; };
const second = await run(() => 0) || await (async () => { await plant(`[data-view="chats"] [data-row="${top}"][aria-current="true"] { min-block-size: 110px !important; block-size: 110px !important; }`); return twice(); })(); check("2 planted: a second press that opens another chat is seen", second.length > 0);
await plant(""); await wait(300); const same = await twice(); check("2 a second press on one spot opens the same chat", same.length === 0, same);

// ---- 4 and 5: every frame between a press and rest
const record = () => run(() => {
  const ink = () => { let n = 0; const by = {}; const walk = document.createTreeWalker(document.querySelector(".w-window") ?? document.body, NodeFilter.SHOW_TEXT); for (let one = walk.nextNode(); one; one = walk.nextNode()) { const el = one.parentElement, says = one.nodeValue.trim().length; if (!says || el.closest(".sr-only") || !el.checkVisibility({ visibilityProperty: true })) continue; const r = el.getBoundingClientRect(); if (r.width < 2 || r.bottom < 0 || r.top > innerHeight) continue; const on = document.elementFromPoint(r.left + Math.min(r.width / 2, 20), r.top + r.height / 2); if (!on || !(el.contains(on) || on.contains(el)) ) continue; const cover = document.querySelector(".sf-settings"); if (cover && !cover.contains(el) && el.closest(".n-stage, .w-side, .w-body")) continue; let see = 1; for (let at = el; at; at = at.parentElement) see *= Number(getComputedStyle(at).opacity); n += says * see; const part = el.closest('[data-view], .n-term, .w-strip, .w-pane, .w-title')?.className.split(' ')[0] + (el.closest('[data-view]')?.dataset.view ?? ''); by[part] = Math.round((by[part] ?? 0) + says * see); } (window.__by ??= []).push(by); return Math.round(n); };
  const look = () => ({ empty: [...document.querySelectorAll(".n-term")].filter((one) => { const r = one.getBoundingClientRect(); return r.width > 40 && r.height > 40 && !one.querySelector(".xterm-rows")?.textContent.trim(); }).length, ink: ink() });
  window.__by = []; const all = [look()]; let on = true;
  const step = () => { if (on) requestAnimationFrame(() => { const to = new MessageChannel(); to.port1.onmessage = () => { all.push(look()); step(); }; to.port2.postMessage(0); }); };
  step(); window.__frames = () => { on = false; return all; };
});
const watch = async (act) => { await wait(400); await record(); await act(); await wait(700); const all = await run(() => window.__frames()); const low = Math.min(all[0].ink, all.at(-1).ink), least = Math.min(...all.map((one) => one.ink)); const by = await run(() => window.__by), worst = all.findIndex((one) => one.ink === least), end = by.at(-1); const less = Object.keys(end).filter((one) => (by[worst][one] ?? 0) < Math.min(end[one], by[0][one] ?? Infinity) * 0.9).map((one) => `${one} ${by[0][one]}, ${by[worst][one] ?? 0}, ${end[one]}`); return { less, frames: all.length, empty: all.filter((one) => one.empty > 0).length, dip: Math.round((1 - least / low) * 100), inks: all.slice(0, 14).map((one) => one.ink).join(" ") }; };
const switches = [["another workspace", () => key("Meta+2")], ["back", () => key("Meta+1")], ["a tab", () => page.locator(".w-tab:not([data-on]) [role=tab]").first().click()], ["a chat", async () => choose((await rows())[3])], ["another chat", async () => choose((await rows())[0])]];
for (const [name, act] of switches) { const got = await watch(act); check(`4 ${name}: no terminal is empty (${got.frames} frames)`, got.empty === 0, got); check(`5 ${name}: no hole in what can be read (${got.dip} %)`, got.dip <= 10, got); }
const settings = () => page.getByRole("button", { name: /^Settings/ }).first().click();
let got = await watch(settings); check(`5 Settings comes with its words (${got.dip} %, ${got.frames} frames)`, got.dip <= 10, got); got = await watch(() => key("Escape")); check(`5 and goes without a hole (${got.dip} %)`, got.dip <= 10, got);
await plant(".sf-settings > * > * { animation: sf-in 600ms ease-out !important; }"); got = await watch(settings); check("5 planted: words that fade in are seen", got.dip > 10, got); await plant(""); await key("Escape"); await wait(400);
await run(() => { window.__late = true; }); const late = []; for (const [, act] of switches) late.push((await watch(act)).empty); check("4 planted: a terminal drawn a frame late is seen", late.some((one) => one > 0), late); await run(() => { window.__late = false; });

// ---- An ask in a workspace behind takes none out of the title bar
await key("Meta+2"); await wait(500); const names = () => run(() => [...document.querySelectorAll(".w-ws")].map((one) => `${one.textContent} ${Math.round(one.getBoundingClientRect().left)}`)); const had = await names();
await run(() => { const s = window.whole.get(); for (const ws of ["checkout-flow", "mobile-onboarding", s.ws[s.project]]) { const chat = Object.values(s.chats).find((one) => one.project === s.project && one.ws === ws); if (chat) window.notices.add(window.notices.make("permission", chat.id)); } }); await wait(700);
check("4 asks take no workspace out of the title bar and move none", JSON.stringify(had) === JSON.stringify(await names()), { had, now: await names() });
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
