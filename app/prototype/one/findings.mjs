// PROTOTYPE (#10909), throwaway: never merged. What the maintainer named themselves, each with a check: hover texts, one sign one
// meaning, the hand's clock, heads of a split, Notices closed, Finished, signs in the colour of their words, heights of the
// project, Settings at a large text, names of chats, twin asks. `DIST=… LOOK=… node one/findings.mjs [theme]`.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", OUT = `${process.env.OUT ?? process.env.TMPDIR ?? "/tmp"}/`;
let bad = 0;
const ok = (is, says, saw = "") => { if (!is) bad++; console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(saw)?.slice(0, 500)); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900 });
page.setDefaultTimeout(10_000);
const run = (what, ...more) => page.evaluate(what, ...more), wait = (ms) => page.waitForTimeout(ms);

// 13. Names of chats.
const names = await run(() => { const all = [...document.querySelectorAll('[data-view="chats"] [data-part="root"] :is(.calm-line-1, [data-part="label"])')].filter((e) => !e.querySelector(".calm-line-1")); return { all: all.length, cut: all.filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.textContent.slice(0, 50)), side: document.querySelector(".w-side").getBoundingClientRect().width, work: document.querySelector(".w-work").getBoundingClientRect().width }; });
console.log(`    at 1440: ${names.cut.length} of ${names.all} names cut, side ${names.side}, work ${names.work}`);
ok(names.work >= 780, "13 the pane keeps 100 columns of code", names);
await page.setViewportSize({ width: 1720, height: 900 }); await wait(400);
const wide = await run(() => ({ side: document.querySelector(".w-side").getBoundingClientRect().width, work: document.querySelector(".w-work").getBoundingClientRect().width }));
ok(wide.side >= 320 && wide.work >= 780, "13 at 1720 the side column is wider", wide);
await page.setViewportSize({ width: 1440, height: 900 }); await wait(400);
const inSight = () => run(() => { const s = window.whole.get(), id = document.querySelector(".w-pane[data-front]").dataset.pane, row = document.querySelector(`[data-view="chats"] [data-row="${id}"]`)?.getBoundingClientRect(), bar = document.querySelector('[data-view="chats"] > .n-below')?.getBoundingClientRect(), box = document.querySelector('[data-view="chats"] .w-scroll').getBoundingClientRect(); return { id, name: s.chats[id].name, top: row?.top, end: row?.bottom, from: box.top, to: bar && bar.height > 0 ? bar.top : box.bottom }; });
const hidden = [];
for (const id of await run(() => { const s = window.whole.get(); return s.order.filter((one) => s.chats[one]?.project === 0 && s.chats[one].ws === s.chats[document.querySelector(".w-pane[data-front]").dataset.pane].ws).slice(0, 14); })) {
  await run((id) => window.whole.open(id), id); await wait(180); const at = await inSight();
  if (at.top === undefined || at.top < at.from - 1 || at.end > at.to + 1) hidden.push(at);
}
ok(hidden.length === 0, "13 the chosen chat stands wholly in sight", hidden);

// 9, 10. Finished, and signs in the colour of their words.
const signs = await run(() => {
  const at = (e) => e?.getBoundingClientRect(), rows = [...document.querySelectorAll('[data-view="chats"] [data-part="root"]')], done = rows.find((one) => /^Finished/.test(one.textContent.trim())), name = (one) => at(one?.querySelector(".calm-line-1, [data-part=label]"))?.left;
  const other = rows.find((one) => one !== done && one.getAttribute("aria-level") === "1" && one.querySelector('[data-part="lead"]'));
  return { is: Boolean(done), icon: at(done?.querySelector('[data-part="lead"] svg'))?.width, off: name(done) - name(other) };
});
if (signs.is) ok(signs.icon === 16 && Math.abs(signs.off) < 1, "9 Finished stands in line with the names, its sign has 16 px", signs); else console.log("    Finished is not in sight here");
const colours = () => run(() => [...document.querySelectorAll('[data-view] :is(.w-icon, .n-row-mark, .n-kind, [data-files] [data-part="lead"])')].filter((e) => e.checkVisibility()).map((e) => { const svg = e.matches("svg") ? e : e.querySelector(":scope > svg"), row = e.closest('.n-q, .w-row, [data-part="root"]'), words = row?.querySelector("h3, .w-first, .calm-line-1, [data-part=label]"); return svg && words && !svg.closest(".calm-shape") ? [getComputedStyle(svg).color, getComputedStyle(words).color, words.textContent.slice(0, 30)] : null; }).filter((one) => one && one[0] !== one[1]));
ok((await colours()).length === 0, "10 a sign has the colour of its words, in Asks", await colours());
await run(() => window.whole.set((s) => ({ left: { ...s.left, top: "explorer" }, right: { ...s.right, top: "notices" } }))); await wait(400);
ok((await colours()).length === 0, "10 and in Explorer and Notices", await colours());

// 7. Notices: closed at first, none opens by itself.
const notices = () => run(() => ({ open: document.querySelectorAll('[data-view="notices"] article.w-ask:not(:has([role="radiogroup"]))').length, rows: document.querySelectorAll('[data-view="notices"] .w-row').length }));
let n = await notices(); ok(n.open === 0 && n.rows > 0, "7 every notice is closed at first", n);
await page.locator('[data-view="notices"] .w-row').first().click(); await wait(200); n = await notices(); ok(n.open === 1, "7 a press opens it", n);
await page.locator('[data-view="notices"] article [data-no]').first().click(); await wait(200); n = await notices(); ok(n.open === 0, "7 and none opens after it went", n);

// 3. One sign, one meaning.
const bells = await run(() => [...document.querySelectorAll("svg.lucide-bell")].filter((e) => e.checkVisibility() && !e.closest('[data-view-icon="notices"], [data-view="notices"]')).map((e) => e.closest("button")?.ariaLabel));
ok(bells.length === 0, "3 the bell stands for Notices only", bells);
// 5. The hand is the sign of asks, on the rail too, open or not (the steward on build 186; before, it gave way to a tray while open).
const hand = () => run(() => document.querySelector('[data-view-icon="asks"] svg.lucide-hand') !== null);
ok(await hand(), "5 a hand while Asks is not open"); await run(() => window.whole.set((s) => ({ right: { ...s.right, top: "asks" } }))); await wait(300); ok(await hand(), "5 and the same sign while it is");

// 6. A split: square, name, what it does, menu, close.
await run(() => { const s = window.whole.get(), other = s.order.find((one) => s.chats[one].state === "working" && one !== document.querySelector(".w-pane[data-front]").dataset.pane && s.chats[one].project === 0); window.whole.open(s.order[0]); window.other = other; }); await wait(300);
await page.locator('.w-pane-buttons [aria-label^="More for"]').first().click(); await wait(300);
const menu = await run(() => [...document.querySelectorAll('[role="menuitem"]')].map((e) => e.textContent.trim()));
ok(menu.some((one) => /Split to the right/.test(one)) && menu.some((one) => /Split below/.test(one)), "6 the splits stand in the menu", menu);
await page.getByRole("menuitem", { name: "Split to the right" }).click(); await wait(300);
const newOne = page.getByRole("menuitem", { name: "New chat" }); if (await newOne.count()) { await newOne.first().click(); await wait(600); }
const heads = await run(() => [...document.querySelectorAll(".w-pane")].map((e) => ({ all: [...e.querySelectorAll(".w-pane-head button")].filter((b) => b.checkVisibility()).map((b) => b.ariaLabel ?? b.textContent) })));
ok(heads.length === 2 && heads.every((one) => !one.all.some((two) => /Split|to know|Interrupt/.test(two))), "6 no split, no bell in a head", heads);
const levels = await run(() => [...document.querySelectorAll(".w-ring span")].map((e) => parseInt(e.textContent)));
ok(levels.every((one) => one >= 70), "6 the level shows from 70 %", levels);

// 11. The lower part's height is the project's.
await run(() => window.whole.set((s) => ({ lowAt: { ...s.lowAt, [`${s.project}/right`]: 0.5 } }))); await wait(300);
const low = () => run(() => Math.round(document.querySelector('[aria-label="Attention"] .w-shelf')?.getBoundingClientRect().height ?? -1));
const here = await low(); await page.locator(".w-ws", { hasText: "search-rewrite" }).first().click(); await wait(500); const there = await low();
ok(here > 0 && here === there, "11 the lower part has its height in every workspace", [here, there]);
await page.locator(".w-ws", { hasText: "checkout-flow" }).first().click(); await wait(400);

// 14. Two asks with one title.
await run(() => { const s = window.whole.get(), two = s.order.filter((one) => s.chats[one].project === 0 && !one.startsWith("page:")).slice(0, 2); for (const one of window.notices.q().asks) window.notices.withdraw([one.id], "elsewhere"); window.pair = two.map((one) => { const ask = window.notices.make("question", one); window.notices.add(ask); return [ask.id, s.chats[one].name]; }); }); await wait(700);
const twins = await run(() => window.pair.map(([id, name]) => { const e = document.querySelector(`[data-view="asks"] [data-ask="${id}"]`); return [`${e?.querySelector(".n-asker-name")?.textContent ?? ""} ${e?.querySelector("h3, .w-first")?.textContent}`.trim(), name]; })); // Open, the name stands on its own line.
ok(twins.every(([says, name]) => says?.startsWith(name)) && twins[0][0] !== twins[1][0], "14 the chat's name comes first where two are called the same", twins);

// 2. A hover text covers no button, and takes no pointer. The first of every kind in the heads and columns.
const covers = [];
for (const one of await page.locator('.w-pane-head button, .w-tabs button, .w-head button, .w-bar button, .w-status button').all()) {
  if (!(await one.isVisible())) continue;
  await page.mouse.move(720, 600); await one.hover({ force: true }).catch(() => undefined); await wait(520);
  const over = await run(() => { const tip = [...document.querySelectorAll('[data-scope="tooltip"][data-part="root"]')].find((e) => e.checkVisibility()); if (!tip) return null; const t = tip.getBoundingClientRect(); const hit = [...document.querySelectorAll("button, [role=tab]")].filter((b) => b.checkVisibility() && !tip.contains(b)).filter((b) => { const r = b.getBoundingClientRect(); return Math.min(r.right, t.right) - Math.max(r.left, t.left) > 2 && Math.min(r.bottom, t.bottom) - Math.max(r.top, t.top) > 2; }).map((b) => b.ariaLabel ?? b.textContent.slice(0, 30)); return { says: tip.textContent.slice(0, 40), takes: getComputedStyle(tip).pointerEvents !== "none", hit }; });
  if (over && (over.takes || over.hit.length)) covers.push(over);
}
ok(covers.length === 0, "2 a hover text covers no button and takes no pointer", covers);
await page.screenshot({ path: `${OUT}findings-${theme}.png` });

// 1. No line between the front tab and its pane, whatever has the keyboard.
await page.mouse.move(720, 600); const lines = [];
for (const css of [".w-pane[data-front] .n-term textarea", '.w-tab[data-on] [role="tab"]', ".w-pane[data-front]"]) {
  await page.locator(css).first().focus().catch(() => undefined); await wait(150);
  const at = await run(() => { const t = document.querySelector(".w-tab[data-on]").getBoundingClientRect(); return { x: Math.round(t.left + 40), y: Math.round(t.bottom - 5), width: 8, height: 12 }; });
  const png = (await page.screenshot({ clip: at })).toString("base64");
  const rows = await run(async ([png, w, h]) => { const img = new Image(); img.src = `data:image/png;base64,${png}`; await img.decode(); const c = document.createElement("canvas"); c.width = w; c.height = h; const g = c.getContext("2d"); g.drawImage(img, 0, 0, w, h); return Array.from({ length: h }, (_, y) => [...g.getImageData(4, y, 1, 1).data].slice(0, 3)); }, [png, at.width, at.height]);
  const jump = Math.max(...rows.slice(1).map((one, y) => Math.max(...one.map((c, i) => Math.abs(c - rows[y][i])))));
  if (jump > 4) lines.push([css, jump, rows]);
}
ok(lines.length === 0, "1 no line between the front tab and its pane", lines);
await browser.close();

// 4. The hand's clock, turned: 5, 10, 20 and 40 minutes after the oldest ask, then each hour.
{
  const { browser, page, errors: more } = await open({ query: `?bar=off&theme=${theme}&waiting=0`, width: 1024, height: 700 });
  await page.evaluate(() => {
    const own = Date.now.bind(Date); window.turned = 0; Date.now = () => own() + window.turned;
    const s = window.whole.get(); for (const one of window.notices.q().asks) window.notices.withdraw([one.id], "elsewhere");
    window.notices.add(window.notices.make("question", s.order[0]));
  });
  await page.waitForTimeout(1700); await page.evaluate(() => window.notices.remind());
  const hops = () => page.evaluate(() => window.notices.q().hops), at = [];
  let had = await hops();
  for (const m of [4, 6, 9, 11, 19, 21, 39, 41, 99, 101, 161]) { await page.evaluate((m) => { window.turned = m * 60_000; }, m); await page.evaluate(() => window.notices.remind()); const now = await hops(); if (now > had) at.push(`${m}:${now - had}`); had = now; }
  ok(at.join() === "6:1,11:1,21:1,41:1,101:1,161:1", "4 the hand hops again at 5, 10, 20 and 40 minutes, then each hour", at);
  errors.push(...more); await browser.close();
}
ok(errors.length === 0, "no error on the page", errors);
console.log(bad ? `${bad} not as it should be` : "PASS");
