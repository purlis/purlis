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
  const rests = document.querySelector(".w-pane[data-front] .w-rests"), grid = document.querySelector(".w-pane[data-front] .xterm-screen");
  return { says: rests?.innerText.replaceAll("\n", " ") ?? "", box: rests?.hasAttribute("data-box"), warn: !!rests?.querySelector(":scope > svg"), top: rests && Math.round(rests.getBoundingClientRect().top - grid.getBoundingClientRect().top), screen: getComputedStyle(grid).visibility === "visible", head: document.querySelector(".w-pane[data-front] .w-second")?.innerText ?? "", foot: !!document.querySelector(".w-pane .w-foot") };
});
await wait(800);
const first = await term();
// What it says, its one step, whether its last screen stays, whether it warns.
const DAYS = [
  ["Coming back", /Coming back.*kept/, null, false, false], ["Ended", /ended.*kept/, "Resume", true, false], ["Asleep", /Hibernated.*kept/, "Wake", true, false],
  ["Its machine is gone", /has not answered.*runner/, "Try again", false, false], ["Its last turn was lost", /lost.*kept/, "Go on", true, true], ["Its runner's key changed", /key.*Nothing was sent/, "Compare the keys", false, true],
];
for (const [how, says, way, screen, warn] of DAYS) {
  await press(how); await wait(200);
  const at = await place(), size = await term();
  is(how + ": what happened and what became of the work, at the prompt's place, and no foot", says.test(at.says) && !at.foot, JSON.stringify(at));
  is(how + ": the terminal keeps its size, " + (screen ? "its last screen stays" : "it has no last screen, so the line stands at the top"), size === first && at.screen === screen && (screen ? at.top > 100 : at.top < 12), size + ", " + at.top + " px down");
  is(how + ": " + (way ? "a box with one step" : "plain words, purlis goes on by itself") + (warn ? ", with the warning's sign" : ""), at.box === (way !== null) && at.warn === warn);
  await page.screenshot({ path: shots + "r8-" + how.replaceAll(/[' ]+/g, "-").toLowerCase() + ".png" });
  if (way === "Compare the keys") {
    await page.locator(".w-rests").getByRole("button", { name: way }).click(); await wait(600);
    is(how + ": its step opens the pool's page, and trusts nothing", /runner|Pool/.test(await page.locator(".sf-page").innerText()) && await page.locator(".w-rests").count() === 1);
    await page.keyboard.press("Meta+,"); await wait(400);
  } else if (way) {
    await page.locator(".w-rests").getByRole("button", { name: way }).click(); await wait(500);
    is(how + ": " + way + " ends it, and the keyboard is in the terminal", !(await page.locator(".w-rests").count()) && await page.evaluate(() => !!document.activeElement.closest(".n-term")));
  } else { await wait(4300); is(how + ": it ends by itself", !(await page.locator(".w-rests").count())); }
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
is("dropped: it stands beside, and its tab is gone", (await page.locator(".w-pane").count()) === 2 && (await page.locator(".w-tab").allInnerTexts()).filter((one) => one === name).length === 0);
is("no error", errors.length === 0, errors.join(" | ").slice(0, 300));
await browser.close();
console.log(`${bad} not as it should be`);
process.exit(bad ? 1 : 0);
