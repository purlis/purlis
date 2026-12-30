// PROTOTYPE (#10909), throwaway: never merged. The maintainer's nine points (126), measured and photographed near. `node one/nine.mjs [dark|light|dark-high-contrast]`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const OUT = new URL("../shots/nine/", import.meta.url).pathname; mkdirSync(OUT, { recursive: true });
let bad = 0;
const check = (says, ok, saw = "") => { if (!ok) bad++; console.log(`${ok ? "ok " : "BAD"} ${says}${saw === "" ? "" : ` (${String(saw).slice(0, 420)})`}`); };
for (const theme of process.argv[2] ? [process.argv[2]] : ["dark", "light", "dark-high-contrast"]) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, scale: 2 });
  page.setDefaultTimeout(15_000);
  const run = (what, ...more) => page.evaluate(what, ...more), wait = (ms) => page.waitForTimeout(ms);
  const near = (name, x, y, width, height) => page.screenshot({ path: `${OUT}${name}-${theme}.png`, clip: { x, y, width, height } });
  await page.mouse.move(700, 500);
  // 1
  const lines = await run(() => [...document.querySelectorAll(".w-low-edge")].length);
  check(`${theme} 1: no line in the rail`, lines === 0, lines); await near("1-line", 0, 540, 320, 110);
  // 3
  await run(() => { const s = window.whole.get(); window.whole.open(Object.values(s.chats).find((one) => one.name === "Fix the rounding on split invoices" && one.project === 0).id); }); await wait(500);
  const strip = await run(() => { const at = (css) => { const b = document.querySelector(css)?.getBoundingClientRect(); return b && { x: b.left, end: b.right, h: b.height, mid: b.top + b.height / 2 }; }; return { tab: at(".w-tab[data-on]"), words: at(".w-tab[data-on] .w-tab-words"), last: (() => { const b = [...document.querySelectorAll(".w-tab")].at(-1).getBoundingClientRect(); return { end: b.right }; })(), more: at(".w-strip .w-rest-tabs button"), plus: at('.w-strip > [aria-label="New chat in a tab"]'), acts: at(".w-pane-buttons button"), close: at(".w-pane-buttons button:last-of-type") }; });
  check(`${theme} 3: more, + and the acts are 28 high on the tab's own middle`, [strip.more, strip.plus, strip.acts].every((one) => one && one.h === 28 && Math.abs(one.mid - strip.words.mid) < 0.6), JSON.stringify(strip));
  check(`${theme} 3: 8 px from the tab to more, and to +`, Math.abs(strip.more.x - strip.last.end - 8) < 0.6 && Math.abs(strip.plus.x - strip.more.end - 8) < 0.6, `${strip.more.x - strip.last.end}, ${strip.plus.x - strip.more.end}`);
  await near("3-strip", 290, 36, 830, 64);
  // 2
  const two = await run(async () => {
    const tabs = () => [...document.querySelectorAll('.w-tab [role="tab"]')], on = () => document.querySelector(".w-tab[data-on]");
    const other = tabs().find((one) => one.getAttribute("aria-selected") !== "true"); const term = () => document.querySelector(".w-pane[data-front] .xterm-screen")?.getBoundingClientRect();
    other.click(); const at = []; const from = performance.now(); let blank = 1; const wide = new Set();
    while (performance.now() - from < 260) { await new Promise((go) => requestAnimationFrame(go)); const pane = document.querySelector(".w-panes > *"); const o = Number(getComputedStyle(pane).opacity); blank = Math.min(blank, o); const t = term(); if (t) wide.add(`${Math.round(t.width)}x${Math.round(t.height)}`); at.push([Math.round(performance.now() - from), getComputedStyle(on(), "::before").left, o.toFixed(2)]); }
    return { frames: at, blank, wide: [...wide], open: on().contains(other), keys: document.activeElement.closest(".n-term") !== null };
  });
  check(`${theme} 2: the shape goes, the pane comes in, no blank frame, no other size`, two.open && two.blank >= 0.2 && two.wide.length <= 1 && two.frames.some(([, left]) => Math.abs(parseFloat(left)) > 5), JSON.stringify([two.blank, two.wide, two.frames.filter((_, n) => n % 3 === 0).slice(0, 6)]));
  // A second press while it goes, and a key at once.
  const quick = await run(async () => { const tabs = [...document.querySelectorAll('.w-tab [role="tab"]')]; tabs[0].click(); await new Promise((go) => setTimeout(go, 40)); tabs[1].click(); await new Promise((go) => setTimeout(go, 400)); return tabs[1].getAttribute("aria-selected"); });
  check(`${theme} 2: a second press on the way is not lost`, quick === "true");
  // 4
  const parts = await run(() => { const line = document.querySelector(".w-scopes").getBoundingClientRect(); const all = [...document.querySelectorAll(".w-seg")].map((one) => one.getBoundingClientRect()); const cut = [...document.querySelectorAll(".w-seg > span")].some((one) => one.scrollWidth > one.clientWidth); return { line: line.width, wide: all.map((one) => Math.round(one.width * 10) / 10), left: all[0].left - line.left, right: line.right - all.at(-1).right, cut }; });
  check(`${theme} 4: three equal parts over the column`, new Set(parts.wide).size === 1 && !parts.cut && Math.abs(parts.left - parts.right) < 1, JSON.stringify(parts)); await near("4-parts", 1110, 40, 292, 72);
  // 5
  await page.mouse.move(28, 66); await wait(400);
  check(`${theme} 5: hover opens nothing, and says the name`, await run(() => !document.querySelector(".w-project-panel") && !document.querySelector(".w-project-group[data-open]") && document.querySelector(".w-project-says")?.textContent === "lantern"));
  const first = () => run(() => document.querySelector('.w-view-icon').getBoundingClientRect().top);
  const before = await first();
  const seen = run(async () => { const on = document.querySelector(".w-project-now"), one = document.querySelector(".w-view-icon"); await new Promise((go) => on.addEventListener("click", go, { once: true })); const from = performance.now(), at = []; while (performance.now() - from < 400) { await new Promise((go) => requestAnimationFrame(go)); at.push([Math.round(performance.now() - from), Math.round(one.getBoundingClientRect().top)]); } return at; });
  await wait(50); await page.mouse.down(); await page.mouse.up(); const way = await seen, after = way.at(-1)[1];
  check(`${theme} 5: a press opens it downwards, the icons below glide`, before < after && way.some(([, y]) => y > before + 4 && y < after - 4), `${before} ${JSON.stringify(way.slice(0, 12))}`);
  await page.mouse.move(700, 500); await wait(100); await near("5-group", 0, 36, 200, 420);
  const many = await run(() => { const all = [...document.querySelectorAll(".w-project-group button")]; return { n: all.length, says: all.map((one) => one.getAttribute("aria-label")), fits: all.every((one) => { const b = one.getBoundingClientRect(), g = one.parentElement.getBoundingClientRect(); return b.left >= g.left && b.right <= g.right; }) }; });
  check(`${theme} 5: its projects`, many.fits, JSON.stringify(many));
  await page.keyboard.press("Escape"); await wait(300); check(`${theme} 5: Escape closes it`, (await first()) === before);
  await page.locator(".w-project-now").first().click(); await wait(300); await page.mouse.click(700, 500); await wait(300); check(`${theme} 5: a press outside closes it`, (await first()) === before);
  if (await page.locator(".w-project-now").count() === 1) { await page.locator(".w-project-now").click(); await wait(250); const to = page.locator(".w-project-group button").nth(1); const name = (await to.getAttribute("aria-label")).split(",")[0]; await to.click(); await wait(400); check(`${theme} 5: a press goes there and closes it`, (await run(() => document.querySelector(".w-project").textContent)) === name && (await first()) === before, name); await run(() => window.whole.set({ project: 0 })); await wait(300); }
  // 6
  const deep = await run(() => { const s = window.whole.get(); const up = (id, n = 0) => (s.chats[id]?.from ? up(s.chats[id].from, n + 1) : n); const one = Object.values(s.chats).filter((one) => one.project === 0 && one.ws === "checkout-flow" && one.state !== "ended").sort((a, b) => up(b.id) - up(a.id))[0]; window.whole.set({ ws: { ...s.ws, 0: one.ws } }); window.whole.open(one.id); return one.id; }); await wait(700);
  const rows = await run(() => [...document.querySelectorAll('.w-view [role="row"]')].filter((row) => !row.closest(".n-asks") && row.getBoundingClientRect().height > 0).map((row) => {
    const cell = row.querySelector('[role="gridcell"]'), label = row.querySelector('[data-part="label"]'); if (!cell || !label) return null;
    const plate = getComputedStyle(cell, "::before"), own = row.getBoundingClientRect(), top = own.top + parseFloat(plate.top), h = parseFloat(plate.height), left = own.left + parseFloat(plate.left), wide = parseFloat(plate.width);
    const lines = [...label.querySelectorAll(".calm-line-1, .calm-line-2")].filter((one) => one.offsetHeight > 0), box = (lines.length ? lines : [label]).map((one) => one.getBoundingClientRect()), mark = row.querySelector(".calm-mark, [data-part='lead']")?.getBoundingClientRect();
    return { of: row.closest(".w-view").dataset.view, two: lines.length > 1, sel: row.getAttribute("aria-current") === "true", rowH: row.getBoundingClientRect().height, h, up: Math.round((box[0].top - top) * 10) / 10, down: Math.round((top + h - box.at(-1).bottom) * 10) / 10, side: mark ? Math.round((mark.left - left) * 10) / 10 : null, name: label.innerText.slice(0, 18).replace("\n", "/"), right: Math.round((left + wide - box[0].right) * 10) / 10 };
  }).filter(Boolean));
  const kinds = new Map(rows.map((one) => [`${one.of} ${one.two ? "two lines" : "one"}${one.sel ? " chosen" : ""}`, one]));
  for (const [kind, one] of kinds) check(`${theme} 6: ${kind}`, (!one.two || (one.up >= 6 && one.down >= 6)) && one.up >= 2 && one.down >= 2 && (one.side === null || one.side >= 2), JSON.stringify(one));
  await run((id) => document.querySelector(`[data-row="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "center" }), deep); await near("6-row", 48, 40, 246, 520);
  // 7
  const grey = await run(() => { const c = document.createElement("canvas").getContext("2d", { willReadFrequently: true }); const rgb = (v) => { c.clearRect(0, 0, 1, 1); c.fillStyle = v; c.fillRect(0, 0, 1, 1); return [...c.getImageData(0, 0, 1, 1).data].slice(0, 3); }; const lum = (v) => { const [r, g, b] = v.map((one) => one / 255).map((one) => (one <= 0.04045 ? one / 12.92 : ((one + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; }; const probe = document.createElement("i"); document.querySelector("[data-calm]").append(probe); const get = (v) => { probe.style.color = `var(${v})`; return rgb(getComputedStyle(probe).color); }; const line = get("--calm-line"), ground = get("--window-background"), was = get("--tree-guide"), name = get("--text-primary"); probe.remove(); const to = (a, b) => ((Math.max(lum(a), lum(b)) + 0.05) / (Math.min(lum(a), lum(b)) + 0.05)).toFixed(2); return { line: line.join(), was: was.join(), ground: ground.join(), lineOnGround: to(line, ground), wasOnGround: to(was, ground), nameOnGround: to(name, ground) }; });
  console.log(`     ${theme} 7: ${JSON.stringify(grey)}`);
  await page.setViewportSize({ width: 1024, height: 700 }); await wait(500); await page.screenshot({ path: `${OUT}all-1024-${theme}.png` });
  await page.locator(".w-project-now").click(); await wait(400);
  const low = await run(() => { const g = document.querySelector(".w-project-group").getBoundingClientRect(), all = [...document.querySelectorAll(".w-joined .w-view-icon")].map((one) => one.getBoundingClientRect()); return { group: [g.top, g.bottom], icons: all.map((one) => Math.round(one.top)), over: all.some((one, at) => at > 0 && one.top < all[at - 1].bottom - 1) || all[0].top < g.bottom - 1 }; });
  check(`${theme} 5: at 1024 by 700 nothing lies on another`, !low.over, JSON.stringify(low)); await page.screenshot({ path: `${OUT}group-1024-${theme}.png` });
  check(`${theme}: no error`, errors.length === 0, errors.join());
  await browser.close();
}
console.log(bad ? `${bad} not as it should be` : "PASS"); process.exitCode = bad ? 1 : 0;
