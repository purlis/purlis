// PROTOTYPE (#10909), throwaway: never merged. What the tabs have to hold, in each of the three ways:
//   node prototype/whole/tabchecks.mjs [join,inside,head]
import { launch, openWindow, show } from "../shoot.mjs";

const browser = await launch("chromium");
let page;
let bad = 0;
const check = (says, held, more = "") => { if (!held) bad += 1; console.log(`  ${held ? "ok  " : "NO  "} ${says}${more ? ` (${more})` : ""}`); };
const look = async (query) => { if (page) await show(page, query); else page = await openWindow(browser, query); await page.mouse.move(600, 500); await page.waitForTimeout(150); };
/** Where every tab stands, and the frame, to half a pixel. */
const places = () => page.evaluate(() => Object.fromEntries([...document.querySelectorAll(".w-tab"), document.querySelector(".w-panes")].map((one) => { const r = one.getBoundingClientRect(); return [one.dataset.tab ?? "frame", [r.left, r.top, r.width, r.height].map((n) => Math.round(n * 2) / 2).join(",")]; })));
const order = () => page.evaluate(() => [...document.querySelectorAll(".w-tab")].map((one) => one.dataset.tab).join(" "));

try {
  for (const tabs of (process.argv[2] ?? "join,inside,head").split(",")) {
    console.log(` ${tabs}`);
    await look({ v: "m", tabs, panes: "1" });

    const at = await places();
    const moved = [];
    for (let i = 0; i < await page.locator(".w-tab").count(); i += 1) {
      await page.locator('.w-tab [role="tab"]').nth(i).click();
      await page.waitForTimeout(80);
      const now = await places();
      for (const key of Object.keys(at)) if (at[key] !== now[key]) moved.push(`${key}: ${at[key]} to ${now[key]}`);
    }
    check("nothing moves when a tab is chosen", moved.length === 0, moved.slice(0, 2).join("; "));

    const twice = [];
    for (const panes of ["1", "2", "4"]) {
      await look({ v: "m", tabs, panes });
      twice.push(...await page.evaluate(() => {
        // The window's own words, not what a chat wrote in its terminal, and not the list, which is the third of three.
        const said = [...document.querySelectorAll(".w-tab-name, .w-pane-name")].filter((one) => one.getBoundingClientRect().width > 0);
        return said.flatMap((a, i) => said.slice(i + 1).filter((b) => {
          const p = a.getBoundingClientRect(), q = b.getBoundingClientRect();
          return a.textContent === b.textContent && Math.max(q.left - p.right, p.left - q.right, q.top - p.bottom, p.top - q.bottom, 0) < 60;
        }).map((b) => b.textContent));
      }));
    }
    check("no name twice within 60 px, with one, two and four panes", twice.length === 0, twice.join("; "));

    for (const theme of ["dark", "light", "dark-high-contrast"]) for (const panes of ["1", "2"]) {
      await look({ v: "m", tabs, panes, theme });
      // In a split the other pane too: the tab joins the frame, whichever pane is in front.
      if (panes === "2") await page.locator(".w-pane").nth(1).click({ position: { x: 100, y: 300 } });
      const same = await page.evaluate(() => {
        const css = (on, pseudo) => getComputedStyle(document.querySelector(on), pseudo);
        const row = document.querySelector('.w-window [data-part="root"][data-selected] > [role="gridcell"]');
        const line = (text) => text.match(/(rgba?|color|oklch|oklab)\([^)]*\)/)?.[0];
        return {
          row: [line(getComputedStyle(row, "::before").boxShadow), getComputedStyle(row, "::before").backgroundColor],
          tab: [css(".w-tab[data-on]", "::before").borderTopColor, css(".w-tab[data-on]", "::before").backgroundColor],
          frame: [line(css(".w-panes", "::after").boxShadow), css(".w-pane[data-front]").backgroundColor],
          others: [...document.querySelectorAll(".w-pane")].map((one) => getComputedStyle(one).backgroundColor).join(),
        };
      });
      // B has no line round its tab, so only its ground is asked.
      const from = tabs === "inside" ? 1 : 0;
      const all = [same.row, same.tab, same.frame].map((one) => one.slice(from).join(" "));
      check(`row, tab and frame: one line and one ground, ${theme}, ${panes}`, new Set(all).size === 1 && new Set(same.others.split(/,(?=rgb)/)).size === 1, new Set(all).size === 1 ? all[0] : JSON.stringify(same));
    }
    await look({ v: "m", tabs, panes: "2" });
    await page.locator(".w-pane:not([data-front]) .w-pane-head").hover();
    await page.locator(".w-tab:not([data-on])").first().hover();
    const crosses = await page.evaluate(() => [...document.querySelectorAll('.w-pane:not([data-front]) [aria-label="Close the pane"], .w-tab:not([data-on]) .w-tab-close')].filter((one) => one.getBoundingClientRect().width > 0).length);
    check("no cross under a pointer that passes", crosses === 0, String(crosses));

    await look({ v: "m", tabs, panes: "1" });
    const small = await page.evaluate(() => [...document.querySelectorAll(".w-strip button, .w-strip [role=tab]")].map((one) => [one.getAttribute("aria-label"), one.getBoundingClientRect()]).filter(([, r]) => r.width > 0 && Math.min(r.width, r.height) < 24).map(([says]) => says));
    check("everything pressed in the strip is at least 24 px", small.length === 0, small.join(", "));

    const before = (await order()).split(" ");
    await page.locator('.w-tab[data-on] [role="tab"]').focus();
    await page.keyboard.press("Alt+ArrowRight");
    await page.waitForTimeout(150);
    check("⌥ and an arrow move the tab", (await order()) !== before.join(" ") && (await order()).split(" ").sort().join() === [...before].sort().join());
    check("and the keyboard stays on it", await page.evaluate(() => document.activeElement?.closest(".w-tab")?.dataset.on === "true"));
    await page.keyboard.press("Alt+ArrowLeft");
    await page.waitForTimeout(150);
    check("and back", (await order()) === before.join(" "), `${before.join(" ")} / ${await order()}`);

    const front = await page.evaluate(() => document.querySelector(".w-tab[data-on]").dataset.tab);
    const box = await page.locator(".w-tab[data-on]").boundingBox();
    await page.mouse.move(box.x + 40, box.y + 14);
    await page.mouse.down();
    await page.mouse.move(box.x + 80, box.y + 14, { steps: 3 });
    await page.mouse.move(box.x + 40 + box.width, box.y + 14, { steps: 5 });
    await page.keyboard.press("Escape");
    await page.mouse.up();
    await page.waitForTimeout(100);
    check("Escape lets a dragged tab go where it was", (await order()) === before.join(" "));
    await page.locator('.w-tab[data-on] [role="tab"]').focus();
    await page.keyboard.press("Delete");
    await page.waitForTimeout(200);
    check("Delete closes it, and another is open", !(await order()).split(" ").includes(front) && await page.locator(".w-tab[data-on]").count() === 1);

    await look({ v: "m", tabs, many: "20" });
    const more = page.locator('[aria-label$="more tabs, one needs you"], [aria-label$="more tabs"]').first();
    await more.click();
    const last = page.locator('[role="menuitem"]').last();
    const name = await last.textContent();
    await last.click();
    await page.waitForTimeout(200);
    check("with 20 tabs, one from the menu comes into view", (await page.locator(".w-tab[data-on] [role=tab]").getAttribute("aria-label")).includes(name.trim()), name);
    const hands = await page.evaluate(() => { const s = window.whole.get(); const has = (tree) => tree.kind === "chat" ? s.chats[tree.id].state === "needs" : has(tree.a) || has(tree.b); const front = s.chats[document.querySelector(".w-tab[data-on]") ? s.tabs.find((one) => one.id === document.querySelector(".w-tab[data-on]").dataset.tab).focus : ""]; const mine = s.tabs.filter((one) => one.project === front.project && one.ws === front.ws); const shown = [...document.querySelectorAll(".w-tab")].map((one) => one.dataset.tab); return { shown: shown.length, hands: mine.filter((one) => has(one.tree)).length, out: mine.filter((one) => has(one.tree) && shown.includes(one.id)).length }; });
    check("with 20 tabs, those with a hand stay out while they fit", hands.out >= Math.min(hands.hands, hands.shown - 1), JSON.stringify(hands));
    if (page.troubles.length) check("no trouble in the page", false, page.troubles.splice(0).join(" ").slice(0, 300));
  }
} finally {
  await browser.close().catch(() => undefined);
}
console.log(bad ? `${bad} did not hold` : "all held");
process.exitCode = bad ? 1 : 0;
