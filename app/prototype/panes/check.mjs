// PROTOTYPE (#10909), throwaway. Presses of the panes, in one browser and under a minute: `node prototype/panes/check.mjs`.
import { open, start } from "./look.mjs";
const browser = await start();
const { page, errors } = await open(browser, { query: "?bar=off&see=ended" });
let bad = 0;
const says = (what, right, more = "") => { if (!right) bad += 1; console.log((right ? "ok   " : "FAIL ") + what + (right ? "" : " " + more)); };
const see = async (to, wait = 500) => { await page.mouse.move(2, 2); await page.evaluate((one) => window.panes.see[one](), to); await page.waitForTimeout(wait); };
const text = (css) => page.locator(css).first().innerText().catch(() => "");
const at = () => page.evaluate(() => { const on = document.activeElement; return `${on?.className?.toString().slice(0, 40)}|${on?.getAttribute("aria-label")}`; });
const resting = () => page.evaluate(() => Object.keys(window.panes.my().rest).length);

// A place drawn under 1.5 s ago takes no yes, from the pointer and from a key.
await see("hibernated", 50); await see("ended", 100);
await page.getByRole("button", { name: "Resume", exact: true }).click();
says("Resume 0.3 s after it came does nothing", (await text(".p-line b")) === "This chat ended", await text(".p-line b"));
says("and says why", /just come here/.test(await text(".n-told")), await text(".n-told"));
await see("hibernated", 50); await see("ended", 100);
await page.evaluate(() => document.querySelector(".p-line-acts button").focus()); await page.keyboard.press("Enter");
says("Enter does nothing either", (await text(".p-line b")) === "This chat ended");
await page.waitForTimeout(1500);
await page.getByRole("button", { name: "Resume", exact: true }).press("Enter");
await page.waitForTimeout(400);
says("after 1.5 s it resumes", /Starting this chat again/.test(await text(".p-line b")), await text(".p-line b"));
says("the keyboard stays in that pane", /p-kept/.test(await at()), await at());
await page.waitForTimeout(2600);
says("and then the chat lives, with the keyboard in it", (await resting()) === 0 && /Terminal|xterm/.test(await at()), await at());

// Moved under the pointer, it takes no press either.
await see("beside-ended", 1800);
await page.evaluate(() => { document.querySelector(".p-kept").style.flex = "0 0 80px"; });
await page.getByRole("button", { name: "Clear pane" }).click();
says("Clear pane does nothing right after it moved", (await page.locator(".p-line").count()) === 1);
await page.waitForTimeout(1600);
await page.getByRole("button", { name: "Clear pane" }).click();
await page.waitForTimeout(500);
says("Clear pane closes the pane and nothing else", (await page.locator(".p-line").count()) === 0 && (await page.locator(".w-pane").count()) === 1);

// Typing wakes, and is kept.
await see("hibernated", 1700);
await page.locator(".p-kept").focus();
await page.keyboard.type("go on");
await page.waitForTimeout(300);
says("typing wakes a hibernated chat and is kept", /Waking/.test(await text(".p-line")) && /go on/.test(await text(".p-line")), await text(".p-line"));
await page.waitForTimeout(2400);

// Nothing lies over text: the line begins where the kept screen ends, in each case and at both widths.
for (const [width, wide] of [[1366, "beside-"], [1530, ""]]) {
  await page.setViewportSize({ width, height: 900 });
  let wrong = 0, room = 0;
  for (const how of ["restoring", "not-back", "link", "link-long", "ended", "failed", "hibernated", "host-idle", "host-turn", "gone", "key", "moving"]) {
    await see(wide + how, 120);
    const found = await page.evaluate(() => {
      const kept = document.querySelector(".p-kept").getBoundingClientRect(), line = document.querySelector(".p-line").getBoundingClientRect(), pane = document.querySelector(".p-pane").getBoundingClientRect();
      return { over: line.top < kept.bottom, out: line.right > pane.right || line.bottom > pane.bottom + 1, wide: Math.round(pane.width) };
    });
    room = found.wide;
    if (found.over || found.out) { wrong += 1; console.log("  ", how, JSON.stringify(found)); }
  }
  says(`twelve cases in a pane ${room} px wide: no line lies over text or leaves its pane`, wrong === 0);
}
await page.setViewportSize({ width: 1440, height: 900 });

// The last screen stands where the terminal had it.
await see("to-move", 700);
const lived = await page.evaluate(() => { const on = document.querySelector(".xterm-screen").getBoundingClientRect(); return { x: on.x, y: on.y }; });
await see("ended", 500);
const kept = await page.evaluate(() => { const on = document.querySelector(".p-kept pre").getBoundingClientRect(); return { x: on.x, y: on.y }; });
says("no word moves as a chat comes to rest", Math.abs(lived.x - kept.x) <= 0.5 && Math.abs(lived.y - kept.y) <= 0.5, JSON.stringify([lived, kept]));

// A file that is not saved.
await see("file", 700);
says("the tab and the head say it is not saved", (await page.locator(".p-dot").count()) === 1 && /Not saved/.test(await text(".p-fact")));
await page.locator('.w-tab[data-on] [role="tab"]').focus();
await page.keyboard.press("Delete"); await page.waitForTimeout(400);
says("closing it asks", (await page.getByRole("alertdialog").count()) === 1, await at());
await page.getByRole("button", { name: "Keep editing" }).click(); await page.waitForTimeout(300);
await page.keyboard.press("Meta+s"); await page.waitForTimeout(200);
says("Save says so where the fact stood", /Saved keep.ts/.test(await text(".p-fact")), await text(".p-fact"));
await page.locator('.w-tab[data-on] [role="tab"]').focus();
await page.keyboard.press("Delete"); await page.waitForTimeout(300);
says("saved, it closes at once", (await page.getByRole("alertdialog").count()) === 0 && !/keep.ts/.test(await text(".w-tab[data-on]")));

// Undo without a foot.
await see("mixed", 500);
await page.locator('[data-kind="shell"] .w-pane-head').click(); await page.waitForTimeout(200);
await page.locator('[data-kind="shell"]').getByRole("button", { name: "Close the pane" }).click(); await page.waitForTimeout(500);
await page.locator('[data-kind="file"] .w-pane-head').click(); await page.waitForTimeout(200);
says("Undo stands in the head of the thing in front", /Closed web-shop/.test(await text(".w-pane[data-front] .p-fact")), await text(".w-pane[data-front] .w-pane-head"));
await page.screenshot({ path: new URL("../shots/panes-undo.png", import.meta.url).pathname });
await page.getByRole("button", { name: "Undo" }).click(); await page.waitForTimeout(400);
says("and brings the pane back", (await page.locator('[data-kind="shell"]').count()) === 1);

// F6: left column, editor, right column; into the editor on the pane's own controls.
for (const what of ["ended", "file", "vault-open", "shell", "empty"]) {
  await see(what, 600);
  await page.locator(".w-view button").first().focus();
  const went = [];
  for (let n = 0; n < 6; n += 1) { await page.keyboard.press("F6"); await page.waitForTimeout(80); went.push(await page.evaluate(() => document.activeElement?.closest(".w-pane-head") ? "head" : document.activeElement?.closest(".w-side")?.dataset.side ?? "?")); }
  says(`F6 reaches the head of ${what}`, went.includes("head") && went.includes("right") && went.includes("left"), went.join(" "));
}
// Focus is seen on the kept screen and on its line.
await see("ended", 400);
await page.locator(".p-kept").focus(); await page.keyboard.press("Tab"); await page.waitForTimeout(150);
says("Tab goes from the last screen to Resume", /Resume/.test(await page.evaluate(() => document.activeElement.textContent)));
await page.screenshot({ path: new URL("../shots/panes-focus.png", import.meta.url).pathname });

// A broken pane: its neighbour lives on.
await see("beside-broke", 1700);
await page.getByRole("button", { name: "Show it again" }).click(); await page.waitForTimeout(500);
says("Show it again draws the pane", (await page.locator(".p-line").count()) === 0 && (await page.locator(".w-pane").count()) === 2);
// Eight come back; the third does not start.
await see("back", 8800);
says("seven of eight are back, and one says why not", (await resting()) === 1 && /did not start/.test(await text(".p-line b")), `${await resting()} ${await text(".p-line b")}`);

if (errors.length) { bad += 1; console.log([...new Set(errors)].join("\n")); }
console.log(bad === 0 ? "PASS" : `FAIL ${bad}`);
await browser.close();
