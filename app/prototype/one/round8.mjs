// PROTOTYPE (#10909), throwaway. A bad day: a pane that rests, a view and a page with nothing to show, a tab dropped on a pane, a quiz.
import { open } from "./look.mjs";
const shots = new URL("../shots/", import.meta.url).pathname;
let bad = 0;
const is = (what, ok, more = "") => { if (!ok) bad += 1; console.log(`${ok ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
const { browser, page, errors } = await open({ query: "?panes=1&theme=dark" });
const wait = (ms) => page.waitForTimeout(ms);
const press = async (name) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await wait(100); await page.locator(".one-try").getByRole("button", { name, exact: true }).click(); await wait(500); };
const term = () => page.evaluate(() => { const box = document.querySelector(".w-pane[data-front] .n-term")?.getBoundingClientRect(); return box && [box.top, box.height].join(); });
const place = () => page.evaluate(() => {
  const pane = document.querySelector(".w-pane[data-front]"), rests = pane.querySelector(".w-rests"), grid = pane.querySelector(".xterm-screen"), box = pane.querySelector(".n-term-box").getBoundingClientRect();
  const id = pane.dataset.pane, term = window.notices.terms.get(id), at = rests?.getBoundingClientRect(), g = grid.getBoundingClientRect();
  // The last row of words above the line, and whether the line lies on it.
  const cover = pane.querySelector(".w-prompt")?.getBoundingClientRect(), high = g.height / term.rows, now = term.buffer.active;
  let last = -1;
  const cursor = now.baseY + now.cursorY - now.viewportY;
  for (let row = 0; row < cursor; row += 1) { const words = now.getLine(now.viewportY + row)?.translateToString(true) ?? ""; if (/^\s*─{8,}/.test(words)) break; if (words.trim()) last = row; }
  return { says: rests?.innerText.replaceAll("\n", " ") ?? "", box: rests?.hasAttribute("data-box"), warn: !!rests?.querySelector("b > .calm-shape"), top: at && Math.round(at.top - box.top), inside: at && at.bottom <= box.bottom + 1 && at.right <= box.right + 1, left: at && Math.round(rests.querySelector("b").getBoundingClientRect().left - g.left),
    screen: getComputedStyle(grid.closest(".xterm")).opacity === "1", clear: !cover || g.top + (last + 1) * high <= cover.top + 1, prompt: g.top + cursor * high < cover.top - 1, edge: rests && rests.getBoundingClientRect().left >= cover.left, head: (pane.querySelector(".w-second") ?? document.querySelector(".w-tab[data-on] .w-tab-fact"))?.innerText ?? "", foot: !!pane.querySelector(".w-foot") };
});
const front = () => page.evaluate(() => document.querySelector(".w-pane[data-front]").dataset.pane);
await wait(800);
const first = await term();
// What it says, its first step, whether the app has a last screen, whether it warns.
const DAYS = [
  ["Came back, no screen", /Starting this chat again.*Nothing was lost/, null, false, false], ["Came back, slow", /Still starting.*slower/, "Start it again", false, false], ["Did not come back", /did not start.*kept/, "Try again", false, false],
  ["Connecting again", /link to build-box is down.*goes on there/, null, true, false], ["Still connecting", /6 minutes.*goes on there/, "Try now", true, false], ["Ended, screen kept", /ended.*kept/, "Resume", true, false],
  ["Ended without a report", /without a report.*kept/, "Reopen", true, false], ["Hibernated", /hibernated.*kept/, "Wake", true, false], ["Waking", /Waking.*same conversation/, null, true, false],
  ["Host gone, was idle", /stopped.*nothing was lost/, "Resume", true, false], ["Host gone, mid-turn", /stopped.*is lost.*kept/, "Resume", true, true], ["Runner gone", /removed.*pushed is safe.*back to this Mac/, "Start a new chat", false, true],
  ["Key changed", /another key.*Nothing was sent/, "Open Pools settings", true, true], ["Moving", /Moving.*goes on there/, null, true, false], ["Pane broke", /could not draw.*goes on/, "Show it again", false, false],
];
let quick = 0;
for (const [how, says, way, screen, warn] of DAYS) {
  await press(how); await page.locator(".w-pane[data-front] .w-rests").waitFor({ timeout: 3000 }); await wait(80);
  const at = await place(), size = await term();
  is(`${how}: what happened and what became of the work`, says.test(at.says) && !at.foot && at.head.length > 0, `${at.says} | head: ${at.head}`);
  is(`${how}: the terminal keeps its size, ${screen ? "its last words stay clear above and no dead prompt stands" : "no last screen, so it stands top left"}`, size === first && at.screen === screen && at.inside && at.edge && Math.abs(at.left) <= 2 && (screen ? at.clear && !at.prompt && at.top > 20 : at.top < 16), JSON.stringify({ size, top: at.top, left: at.left, inside: at.inside, edge: at.edge, clear: at.clear, prompt: at.prompt }));
  is(`${how}: ${way ? "a box with its step" : "plain words, purlis goes on by itself"}${warn ? ", with the warning's sign" : ""}`, at.box === (way !== null) && at.warn === warn);
  await page.screenshot({ path: `${shots}r8-${how.replaceAll(/[', ]+/g, "-").toLowerCase()}.png` });
  if (way) {
    const id = await front(), button = page.locator(".w-pane[data-front] .w-rests").getByRole("button", { name: way });
    if (quick < 3) { quick += 1; await page.evaluate((id) => { const { rest } = window.whole.get(); window.whole.set({ rest: {} }); requestAnimationFrame(() => requestAnimationFrame(() => window.whole.set({ rest }))); void id; }, id); await button.waitFor(); await button.click(); await wait(100); is(`${how}: a press within 1.5 s is not counted`, await button.count() === 1 && await page.evaluate(([id, way]) => { const now = window.whole.get(); return document.querySelector(".w-pane[data-front]").dataset.pane === id && document.querySelector(".w-rests").innerText.includes(way); }, [id, way])); }
    await wait(1600);
    if (way === "Open Pools settings") {
      await button.click(); await wait(600);
      is(`${how}: its step opens the pool's page, and trusts nothing`, /runner|Pool/.test(await page.locator(".sf-page").innerText()) && await page.locator(".w-rests").count() === 1);
      await page.keyboard.press("Meta+,"); await wait(400);
    } else if (way === "Try now") { await button.click(); await wait(300); is(`${how}: it says that it tries`, /Trying/.test(await page.locator(".w-rests").innerText())); await wait(1500); }
    else if (way === "Start a new chat") { await button.click(); await wait(500); is(`${how}: a new chat stands in front`, await front() !== id); await page.keyboard.press("Meta+w"); await wait(400); await page.evaluate((id) => { const s = window.whole.get(); window.whole.set({ rest: {}, chats: { ...s.chats, [id]: { ...s.chats[id], state: "idle", doing: "Idle" } } }); }, id); await wait(200); }
    else {
      await button.focus(); await page.keyboard.press("Enter"); await wait(2700);
      is(`${how}: ${way} by Enter ends it, and the keyboard is in the terminal`, !(await page.locator(".w-rests").count()) && await page.evaluate(() => !!document.activeElement.closest(".n-term")));
    }
  }
}
// Typing on a hibernated chat wakes it, and is kept; Tab goes from the last screen to the answer.
await press("Hibernated"); await page.locator(".w-pane[data-front] .n-term textarea").focus();
await page.keyboard.press("Tab"); is("Tab goes from the last screen to the answer", await page.evaluate(() => document.activeElement.innerText === "Wake"), await page.evaluate(() => document.activeElement.innerText.slice(0, 40)));
await page.locator(".w-pane[data-front] .n-term textarea").focus(); await page.keyboard.type("go on"); await wait(200);
is("typing wakes it, and says that it is kept", /Waking[\s\S]*Kept until it wakes: .?go on/.test(await page.locator(".w-rests").innerText()), await page.locator(".w-rests").innerText());
await wait(2600); is("what was typed stands in its prompt", await page.evaluate(() => { const t = window.notices.terms.get(document.querySelector(".w-pane[data-front]").dataset.pane).buffer.active; return [...Array(t.length).keys()].some((row) => /go on/.test(t.getLine(row).translateToString())); }));
// The split, the window, second lines, the move.
for (const what of ["The split broke", "The window broke"]) {
  await press(what); await page.screenshot({ path: `${shots}r8-${what.split(" ")[1]}-broke.png` });
  is(`${what}: one line, one step`, await page.locator(".w-broke button").count() === 1 && /go on/.test(await page.locator(".w-broke").innerText()));
  await wait(1600); await page.locator(".w-broke button").click(); await wait(600); is(`${what}: shown again`, await page.locator(".w-pane").count() >= 1 && !(await page.locator(".w-broke").count()));
}
await press("Moves at its next pause"); is("a chat that moves later goes on, and its head has Cancel move", await page.locator(".w-pane[data-front] .w-pane-head, .w-one-act").getByRole("button", { name: "Cancel move" }).count() === 1 && !(await page.locator(".w-rests").count()));
await page.getByRole("button", { name: "Cancel move" }).click(); await wait(200);
await press("Second lines in Chats, or not"); await page.screenshot({ path: `${shots}r8-second.png` });
is("second lines: four rows of 52 px, their first words not moved", await page.evaluate(() => { const all = [...document.querySelectorAll('[data-view="chats"] [data-two]')]; return all.length >= 3 && all.every((one) => one.getBoundingClientRect().height === 52); }));
await press("Second lines in Chats, or not");
await press("Eight come back after a launch"); await page.locator(".w-rests").nth(2).waitFor({ timeout: 2000 }).catch(() => {}); await page.screenshot({ path: `${shots}r8-eight.png` });
is("eight at once: quiet lines, no box, no sign", await page.evaluate(() => { const all = [...document.querySelectorAll(".w-rests")]; return all.length === 3 && all.every((one) => !one.hasAttribute("data-box") && !one.querySelector(".calm-shape")); }), String(await page.locator(".w-rests").count()));
is("eight at once: no chat stands in two tabs", await page.evaluate(() => { const ids = [], walk = (one) => one.kind === "chat" ? ids.push(one.id) : (walk(one.a), walk(one.b)); const s = window.whole.get(); s.tabs.filter((one) => one.project === s.project).forEach((one) => walk(one.tree)); return new Set(ids).size === ids.length; }));
await wait(9500); await page.screenshot({ path: `${shots}r8-eight-over.png` });
is("eight at once: all are back but the one that did not start", await page.evaluate(() => Object.values(window.whole.get().rest).join() === "not-back"), await page.evaluate(() => JSON.stringify(window.whole.get().rest)));
await page.evaluate(() => { const s = window.whole.get(), id = Object.keys(s.rest)[0]; window.whole.set({ rest: {}, chats: { ...s.chats, [id]: { ...s.chats[id], state: "idle", doing: "Idle" } } }); });
{ // One pane again for what follows.
  await page.evaluate(() => { const s = window.whole.get(); window.whole.set({ tabs: s.tabs.map((one) => one.tree.kind === "chat" ? one : { ...one, tree: { kind: "chat", id: one.focus } }) }); }); await wait(300);
}
// The line itself says how long after the start it was drawn: a script's own clock is too slow for 300 ms.
await press("Are read");
{ const after = Number(await page.locator('[data-view="memory"] .w-nothing').getAttribute("data-after")); is("read: said after 300 ms, not before", after >= 300 && after < 1500, `${after} ms`); }
is("read: a line says so", /Reading memory/.test(await page.locator('[data-view="memory"] .w-nothing').innerText()));
await press("Are read for 10 s"); await wait(1300); is("read for 10 s: it says it is slow, with a way on", /slower than usual/.test(await page.locator('[data-view="memory"] .w-nothing').innerText()) && await page.locator('[data-view="memory"] .w-nothing button').count() === 1);
for (const how of ["Are empty", "Failed"]) { await press(how); await page.screenshot({ path: `${shots}r8-${how.split(" ").at(-1).toLowerCase()}.png` }); is(`${how}: one line and one button in both views, of one shape`, await page.evaluate(() => { const all = [...document.querySelectorAll('[data-view="memory"] .w-nothing, [data-view="repos"] .w-nothing')]; return all.length === 2 && all.every((one) => one.querySelectorAll("button").length === 1); })); }
await press("As usual");
await press("A task asks three questions"); await wait(1200); await page.screenshot({ path: `${shots}r8-quiz.png` });
is("a quiz: one line in the pane says the first and how many more", /sign-out[\s\S]*\+2/.test(await page.locator(".w-pane[data-front] :is(.n-line, .n-asked-head)").innerText().catch(() => "")), await page.locator(".w-pane[data-front] :is(.n-line, .n-asked-head)").innerText().catch(() => "no line"));
// A tab dragged over a pane.
const tab = page.locator('.w-tab:not([data-on]):not([data-split])').last(), pane = page.locator(".w-pane[data-front]");
const name = await tab.innerText();
const at = await tab.boundingBox(), to = await pane.boundingBox();
await page.mouse.move(at.x + 40, at.y + 16); await page.mouse.down(); await page.mouse.move(at.x + 60, at.y + 60, { steps: 4 }); await page.mouse.move(to.x + to.width * 0.7, to.y + 200, { steps: 6 }); await wait(150);
is("a tab over a pane: the pane says where it would open", /right/.test(await page.locator(".w-drop").innerText()));
await page.screenshot({ path: `${shots}r8-drop.png` });
await page.mouse.up(); await wait(400);
is("dropped: it stands beside, and its tab is gone", (await page.locator(".w-pane").count()) === 2 && (await page.locator(".w-tab").allInnerTexts()).filter((one) => one === name).length === 0, `${await page.locator(".w-pane").count()} panes, dropped ${name.replaceAll("\n", " ")}, tabs ${(await page.locator(".w-tab").allInnerTexts()).join(" / ").replaceAll("\n", " ")}`);
is("no error", errors.length === 0, errors.join(" | ").slice(0, 300));
await browser.close();
console.log(`${bad} not as it should be`);
process.exit(bad ? 1 : 0);
