// PROTOTYPE (#10909), throwaway: never merged. Every edge that can be dragged, with real pointer events (121):
// `node one/edges.mjs`, `DIST=… ` for another build. What is taken is whatever lies under the pointer, never a named element.
import { open } from "./look.mjs";
let bad = 0;
const check = (says, ok, saw = "") => { if (!ok) bad++; console.log(`${ok ? "ok " : "BAD"} ${says} (${saw})`); };
const sizes = process.argv[2] ? [process.argv[2].split("x").map(Number)] : [[1440, 900], [1024, 900]];
for (const [w, h] of sizes) {
  const { browser, page, errors } = await open({ query: "?bar=off&theme=dark", width: w, height: h });
  const wait = (ms) => page.waitForTimeout(ms);
  const box = (css) => page.evaluate((one) => { const el = document.querySelector(one); if (!el) return null; const at = el.getBoundingClientRect(); return { x: at.x, y: at.y, w: at.width, h: at.height, end: at.right }; }, css);
  const under = (x, y) => page.evaluate(([a, b]) => { const el = document.elementFromPoint(a, b); return { cursor: getComputedStyle(el).cursor, what: `${el.tagName.toLowerCase()}.${String(el.className?.baseVal ?? el.className).slice(0, 40)}` }; }, [x, y]);
  const drag = async (x, y, dx, dy, onWay) => { await page.mouse.move(x, y); await page.mouse.down(); for (let at = 1; at <= 12; at++) await page.mouse.move(x + (dx * at) / 12, y + (dy * at) / 12); if (onWay) await onWay(); await page.mouse.up(); await wait(80); };
  const icons = () => page.evaluate(() => [...document.querySelectorAll('.w-end[data-part="low"] .w-view-icon')].map((one) => Math.round(one.getBoundingClientRect().top * 10)).join());
  for (const side of ["left", "right"]) {
    if (!(await box(`.w-side[data-side="${side}"]`))) await page.locator(side === "left" ? `[data-view-icon="chats"] button` : `[data-view-icon="updates"] button`).first().click();
    await wait(300);
    const shelf = `.w-side[data-side="${side}"] .w-shelf`;
    if (!(await box(shelf))) { check(`${w} ${side}: there is a lower part`, false, "none"); continue; }
    await page.evaluate((one) => window.whole.set((s) => ({ byHand: { ...s.byHand, [one]: true } })), side); await wait(150);
    const long = await page.evaluate((one) => { const list = document.querySelector(`.w-side[data-side="${one}"] .w-view .w-scroll, .w-side[data-side="${one}"] .w-view [data-more]`); return list ? list.scrollHeight - list.clientHeight : 0; }, side);
    const was = await box(shelf), stood = await icons();
    // All 9 px, at both ends and in the middle of the column.
    const no = [];
    for (const share of [0.04, 0.5, 0.96]) for (const off of [-4, -2, 0, 2, 4]) { const at = await under(was.x + was.w * share, was.y + 0.5 + off); if (at.cursor !== "row-resize") no.push(`${share}/${off} ${at.what}`); }
    check(`${w} ${side}: the line is taken over 9 px, over the whole width`, no.length === 0, no.slice(0, 5).join("; ") || `list goes on ${long} px`);
    const mid = was.x + was.w / 2;
    let way = 0;
    await drag(mid, was.y + 0.5, 0, -120, async () => { way = (await box(shelf)).y; });
    const up = await box(shelf);
    check(`${w} ${side}: 120 px up, at once and to the pixel`, Math.abs(way - (was.y - 120)) < 2 && Math.abs(up.y - way) < 1, `${was.y} to ${way}`);
    await drag(mid, up.y + 0.5, 0, 120);
    check(`${w} ${side}: 120 px down`, Math.abs((await box(shelf)).y - was.y) < 2, `${up.y} to ${(await box(shelf)).y}`);
    // Past the end and back: it stays under the pointer.
    const y = (await box(shelf)).y + 0.5;
    await page.mouse.move(mid, y); await page.mouse.down(); await page.mouse.move(mid, 90, { steps: 6 });
    const most = await box(shelf), col = await box(`.w-side[data-side="${side}"]`);
    check(`${w} ${side}: at the most the upper part keeps three rows`, most.y - col.y >= 148, `${most.y - col.y} px`);
    await page.mouse.move(mid, y - 60, { steps: 6 });
    check(`${w} ${side}: past the end and back, it is under the pointer`, Math.abs((await box(shelf)).y + 0.5 - (y - 60)) < 2, `${(await box(shelf)).y}, pointer ${y - 60}`);
    await page.mouse.move(mid, col.y + col.h - 6, { steps: 6 }); await wait(60);
    check(`${w} ${side}: pulled down, it folds to its title`, (await box(shelf)).h < 42, `${(await box(shelf)).h} px`);
    await page.mouse.move(mid, y - 30, { steps: 6 }); await wait(60);
    check(`${w} ${side}: up again in the same pull, it opens`, Math.abs((await box(shelf)).y + 0.5 - (y - 30)) < 2, `${(await box(shelf)).y}`);
    await page.mouse.move(mid, col.y + col.h - 6, { steps: 6 }); await page.mouse.up(); await wait(100);
    const line = await box(shelf);
    await drag(mid, line.y + 0.5, 0, -200);
    check(`${w} ${side}: folded, a pull up opens it`, Math.abs((await box(shelf)).y - (line.y - 200)) < 3, `${line.y} to ${(await box(shelf)).y}`);
    check(`${w} ${side}: through all that no icon moved`, (await icons()) === stood, await icons());
    await page.mouse.dblclick(mid, (await box(shelf)).y + 0.5); await wait(100);
    check(`${w} ${side}: two presses give the first height back`, Math.abs((await box(shelf)).y - was.y) < 2, `${(await box(shelf)).y}, first ${was.y}`);
    // The keyboard.
    const edge = page.locator(`.w-side[data-side="${side}"] [role="separator"][aria-orientation="horizontal"]`);
    if (await edge.count()) {
      await edge.focus();
      const height = async () => (await box(shelf)).h;
      const a = await height(); await page.keyboard.press("ArrowUp"); await wait(60); const b = await height(); await page.keyboard.press("Shift+ArrowUp"); await wait(60); const c = await height();
      check(`${w} ${side}: an arrow is 12 px, with Shift 48`, Math.abs(b - a - 12) < 1 && Math.abs(c - b - 48) < 1, `${a}, ${b}, ${c}`);
      await page.keyboard.press("Home"); await wait(60); const least = await height(); await page.keyboard.press("End"); await wait(60); const top = await height();
      check(`${w} ${side}: Home and End`, least < a && top > c, `${least}, ${top}`);
      await page.keyboard.press("Enter"); await wait(80); const shut = await height(); await page.keyboard.press("Enter"); await wait(80);
      check(`${w} ${side}: Enter folds and opens`, shut < 42 && Math.abs((await height()) - top) < 1, `${shut}, ${await height()}`);
      check(`${w} ${side}: it has a value`, await edge.evaluate((el) => ["aria-valuenow", "aria-valuemin", "aria-valuemax"].every((one) => el.hasAttribute(one))), await edge.getAttribute("aria-valuenow"));
      const kept = await height();
      const [first, second] = await page.evaluate(() => { const s = window.whole.get(); const all = [...new Set(Object.values(s.chats).filter((one) => one.project === s.project).map((one) => one.ws))]; const now = s.ws[s.project] ?? all[0]; return [now, all.find((one) => one !== now)]; });
      const go = (ws) => page.evaluate((to) => window.whole.set((s) => ({ ws: { ...s.ws, [s.project]: to } })), ws);
      await go(second); await wait(250); const there = await height(); await go(first); await wait(250);
      check(`${w} ${side}: every workspace of a project has its height`, Math.abs((await height()) - kept) < 1 && Math.abs(there - kept) < 1, `${kept}, there ${there}, back ${await height()}`);
      await page.keyboard.press("Escape");
      await edge.dblclick({ force: true }).catch(() => undefined);
    }
    // The column's own edge.
    const now = await box(`.w-side[data-side="${side}"]`), sign = side === "left" ? 1 : -1;
    let found = null;
    for (let off = -10; off <= 10 && found === null; off++) { const x = (side === "left" ? now.end : now.x) + off; if ((await under(x, 300)).cursor === "col-resize") found = x; }
    check(`${w} ${side}: the column's edge shows its cursor`, found !== null, String(found));
    if (found !== null) { await drag(found + 3, 300, -30 * sign, 0); const then = await box(`.w-side[data-side="${side}"]`); const least = Math.max(0, now.w - 30); check(`${w} ${side}: the column's edge follows`, Math.abs(then.w - least) < 2 || then.w === 260, `${now.w} to ${then.w}`); }
  }
  // Between panes.
  const lines = await page.evaluate(() => [...document.querySelectorAll('.w-handle[data-at="panes"]')].map((el) => { const at = el.getBoundingClientRect(); return { x: at.x + at.width / 2, y: at.y + at.height / 2, dir: el.dataset.dir, tall: at.height, wide: at.width }; }).filter((one) => one.tall > 0 && one.wide > 0));
  for (const [at] of lines.entries()) {
    const read = () => page.evaluate((n) => { const el = [...document.querySelectorAll('.w-handle[data-at="panes"]')][n], one = el.getBoundingClientRect(); return { x: one.x + one.width / 2, y: one.y + one.height / 2, dir: el.dataset.dir }; }, at);
    const a = await read(), row = a.dir === "row", cursors = [];
    // Beside where two lines cross, and past the card that floats in a pane.
    const px = row ? a.x : a.x + 60, py = row ? a.y + 60 : a.y;
    for (const off of [-4, 0, 4]) cursors.push((await under(px + (row ? off : 0), py + (row ? 0 : off))).cursor);
    check(`${w}: pane line ${at + 1} (${a.dir}) shows its cursor over 9 px`, cursors.every((one) => one === (row ? "col-resize" : "row-resize")), cursors.join());
    await drag(px, py, row ? -40 : 0, row ? 0 : -40);
    const b = await read();
    check(`${w}: pane line ${at + 1} follows`, Math.abs((row ? a.x - b.x : a.y - b.y) - 40) < 3, `${row ? a.x : a.y} to ${row ? b.x : b.y}`);
  }
  check(`${w}: no error on the page`, errors.length === 0, errors.join().slice(0, 200));
  await browser.close();
}
console.log(bad === 0 ? "PASS" : `${bad} BAD`);
