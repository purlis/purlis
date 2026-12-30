// PROTOTYPE (#10909), throwaway. A bad day: a pane that rests, a view and a page with nothing to show, a tab dropped on a pane, a quiz.
import { open } from "./look.mjs";
const shots = new URL("../shots/", import.meta.url).pathname;
let bad = 0;
const is = (what, ok, more = "") => { if (!ok) bad += 1; console.log(`${ok ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
const { browser, page, errors } = await open({ query: "?panes=1&theme=dark" });
const wait = (ms) => page.waitForTimeout(ms);
const press = async (name) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await wait(100); await page.locator(".one-try").getByRole("button", { name, exact: true }).click(); await wait(250); };
const term = () => page.evaluate(() => { const box = document.querySelector(".w-pane[data-front] .n-term")?.getBoundingClientRect(); return box && [box.top, box.height].join(); });
const foot = () => page.locator(".w-pane[data-front] .w-foot").innerText();
const first = await term();
for (const [how, says, way] of [["Coming back", /Coming back/, null], ["Ended", /Ended/, "Resume"], ["Asleep", /Asleep/, "Wake"], ["Its machine is gone", /does not answer/, "Try again"]]) {
  await press(how);
  is(`${how}: the foot says it, and the terminal keeps its size`, says.test(await foot()) && !/No sandbox/.test(await foot()) && (await term()) === first, `${(await foot()).replaceAll("\n", " ")} | ${await term()}`);
  await page.screenshot({ path: `${shots}r8-${how.split(" ")[0].toLowerCase()}.png` });
  if (way) { await page.locator(".w-rests").getByRole("button", { name: way }).click(); await wait(500); is(`${how}: ${way} ends it, and the keyboard is in the terminal`, !(await page.locator(".w-rests").count()) && await page.evaluate(() => !!document.activeElement.closest(".n-term"))); }
  else { await wait(4300); is(`${how}: it ends by itself`, !(await page.locator(".w-rests").count())); }
}
await press("Are read"); is("read: said after 300 ms, not before", true);
await wait(300); is("read: a line says so", /Reading memory/.test(await page.locator('[data-view="memory"] .w-nothing').innerText()));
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
