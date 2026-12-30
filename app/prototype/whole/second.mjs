// PROTOTYPE (#10905), throwaway: never merged. Tries what only the second round (D) has, by
// pointer and by keyboard, and measures the panes at three widths.
//   node prototype/whole/second.mjs [part of a step's name …]     `mending` runs what the score asked for
//   DIST=<another build> node prototype/whole/second.mjs mending    the same on round two, where each must fail
import { PNG } from "pngjs";
import { launch, openWindow, show } from "../shoot.mjs";

const wanted = process.argv.slice(2);
/** The version it runs on: the mix, or `V=d` for round two. */
const V = process.env.V ?? "m";
const browser = await launch("chromium");
let page;
let wrong = 0;
const check = (says, ok, more = "") => { if (!ok) wrong += 1; console.log(`${ok ? "  ok  " : "  NO  "} ${says}${ok && !more ? "" : ` (${more})`}`); };
const settle = (ms = 150) => page.waitForTimeout(ms);
const count = (css) => page.locator(css).count();
const boxOf = (css) => page.locator(css).first().boundingBox();
const at = async (css, by = [0.5, 0.5]) => { const r = await boxOf(css); return [r.x + r.width * by[0], r.y + r.height * by[1]]; };
const point = async (x, y) => { await page.mouse.move(x - 2, y - 1); await page.mouse.move(x, y); };
const tips = () => page.evaluate(() => [...document.querySelectorAll('[data-scope="tooltip"][data-part="root"]')].map((one) => one.innerText.split("\n")[0]));
const focus = () => page.evaluate(() => { const on = document.activeElement; return `${on?.getAttribute("role") ?? on?.tagName} ${on?.getAttribute("aria-label") ?? on?.textContent?.slice(0, 40)}`; });
const panes = () => page.evaluate(() => [...document.querySelectorAll(".w-pane")].map((one) => { const r = one.getBoundingClientRect(); const pre = one.querySelector("pre").getBoundingClientRect(); const probe = document.createElement("span"); probe.textContent = "0".repeat(100); probe.style.cssText = "font:13px var(--font-mono);position:absolute;visibility:hidden"; document.body.append(probe); const ch = probe.getBoundingClientRect().width / 100; probe.remove(); return { front: one.hasAttribute("data-front"), columns: Math.floor(pre.width / ch), rows: Math.round(one.querySelector(".w-term").clientHeight / 17), x: Math.round(r.x), width: Math.round(r.width) }; }));

const store = (read, ...more) => page.evaluate(read, ...more);
const command = async (words) => { await page.keyboard.press("Meta+k"); await settle(); await page.keyboard.type(words); await settle(80); const first = await page.locator('.w-palette [role="option"]').first().innerText().catch(() => ""); await page.keyboard.press("Enter"); await settle(450); return first; };
/** A press in the page's own words: `false` when what it needs is not there, so a round without it fails its check and goes on. */
const press = async (css) => { if ((await count(css)) === 0) return false; await page.locator(css).first().click({ timeout: 3000 }); await settle(200); return true; };
const FRONT = async () => `textbox Terminal of ${await store(() => { const s = window.whole.get(); const ws = s.ws[s.project]; const all = s.tabs.filter((one) => one.project === s.project && one.ws === ws); const tab = all.find((one) => one.id === s.front[`${s.project}/${ws}`]) ?? all[0]; return s.chats[tab.focus].name; })}`;
const mendings = {
  async "mending 1: stop everything"() {
    const hand = await boxOf(".w-hand");
    const stop = await boxOf('button:text-is("Stop everything"), button[aria-label="Stop everything"]');
    check("it is at the left end of the status bar", stop.x < 40 && stop.y > 860, `${Math.round(stop.x)}, ${Math.round(stop.y)}`);
    check("far from the hand", Math.hypot(hand.x - stop.x, hand.y - stop.y) > 800, `${Math.round(Math.hypot(hand.x - stop.x, hand.y - stop.y))} px`);
    const hit = [];
    for (const by of [4, 10, 16, 24, 40]) for (const [dx, dy] of [[-1, 0], [1, 0], [0, 1], [0, -1], [-1, 1], [1, 1]]) {
      const x = dx < 0 ? hand.x - by : dx > 0 ? hand.x + hand.width + by : hand.x + hand.width / 2;
      const y = dy < 0 ? hand.y - by : dy > 0 ? hand.y + hand.height + by : hand.y + hand.height / 2;
      if (x > 1438 || y < 1) continue;
      const on = await store(([x, y]) => document.elementFromPoint(x, y)?.closest("button")?.textContent || document.elementFromPoint(x, y)?.closest("button")?.getAttribute("aria-label") || "", [x, y]);
      if (/stop everything/i.test(on)) hit.push(`${by} px`);
    }
    check("no press up to 40 px off the hand reaches it", hit.length === 0, hit.join());
    const working = () => store(() => Object.values(window.whole.get().chats).filter((one) => one.state === "working").length);
    const was = await working();
    await page.mouse.click(stop.x + stop.width / 2, stop.y + stop.height / 2);
    await settle(250);
    check("one press, and no question", (await working()) === 0 && (await count('[role="dialog"], [role="alertdialog"]')) === 0);
    const says = (await page.locator(".w-status").innerText()).replace(/\s+/g, " ");
    check("it says so, with the way back", says.includes("Stopped · Start again") && says.includes(`${was} chats are stopped`), says);
    await press('.w-stop-all');
    check("one press starts them all again", (await working()) === was, `${await working()} of ${was}`);
    await page.locator('button:text-is("Stop everything"), button[aria-label="Stop everything"]').first().focus();
    await page.keyboard.press("Enter");
    await settle(200);
    check("by keyboard, which stays on it", (await working()) === 0 && /Start again/.test(await focus()), await focus());
    await page.keyboard.press("Enter");
    await settle(200);
    check("and starts them again from there", (await working()) === was);
  },
  async "mending 2: the keyboard after an answer"() {
    await page.keyboard.press("Meta+Shift+i");
    await settle(400);
    const scopes = [];
    const lost = [];
    const said = [];
    for (let n = 0; n < 12; n += 1) {
      const now = await store(() => ({ scope: window.whole.get().scope, left: window.whole.get().asks.length, name: document.querySelector('[data-view="asks"] .w-ask .w-from')?.textContent ?? "The project" }));
      if (scopes.at(-1) !== now.scope) scopes.push(now.scope);
      if (!(await store(() => document.activeElement?.closest('[data-view="asks"] .w-ask') !== null))) { lost.push(`after ${n}: ${await focus()}`); break; }
      if (await store(() => document.activeElement.tagName === "INPUT")) await page.keyboard.type("Per device");
      const sure = (await focus()).includes("Allow…");
      await page.keyboard.press("Enter");
      await settle(500);
      if (sure) { await page.keyboard.press("Enter"); await settle(500); }
      if ((await focus()).includes("Save again")) await settle(1600);
      const told = await page.locator(".w-answered").innerText().catch(() => "");
      if (!told.includes(now.name.trim())) said.push(`${now.name}: ${told || "nothing"}`);
      if ((await store(() => window.whole.get().asks.length)) !== now.left - 1) lost.push(`${n} did not answer`);
    }
    check("twelve answers in a row, by Enter alone", lost.length === 0, lost.join("; "));
    check("from what is in view, to the workspace, to the project", scopes.join() === "chat,workspace,project", scopes.join());
    check("each result is said in Asks, with its chat's name", said.length === 0, said[0]);
    check("and not on another chat's pane", (await count(".w-result")) === 0);
    await show(page, { v: V });
    await page.keyboard.press("Meta+Shift+i");
    await settle(500);
    const left = () => store(() => window.whole.get().asks.length);
    const was = await left();
    await page.keyboard.press("Enter");
    await page.waitForTimeout(60);
    await page.keyboard.press("Enter");
    await settle(400);
    check("two fast presses answer one ask, not two", (await left()) === was - 1, `${was - (await left())}`);
    // Nothing left in this project: the others are named.
    await store(() => window.whole.set((s) => ({ scope: "project", openAsk: null, asks: [s.asks.find((one) => one.project === 0 && one.kind === "permission"), ...s.asks.filter((one) => one.project > 0)] })));
    await settle(200);
    await page.locator('[data-view="asks"] >> text=Deny').first().click();
    await settle(500);
    const panel = await page.locator('[data-view="asks"]').innerText();
    check("a project that ran out names the next one, and the keyboard is on it", !panel.includes("Nothing waits here") && /\d+ in /.test(panel) && (await store(() => document.activeElement.matches(".w-rest"))), panel.replace(/\s+/g, " ").slice(0, 120));
    await page.keyboard.press("Enter");
    await settle(500);
    check("and Enter opens its first ask", (await store(() => window.whole.get().project)) > 0 && (await store(() => document.activeElement.closest(".w-ask") !== null)), await focus());
    await show(page, { v: V });
    for (const [says, css] of [["Stop", '.w-pane[data-front] [aria-label="Stop"]'], ["Close the pane", '.w-pane[data-front] [aria-label="Close the pane"]']]) {
      await page.locator(css).focus();
      await page.keyboard.press("Enter");
      await settle(450);
      check(`after ${says} by keyboard, the pane in front has it`, (await focus()) === (await FRONT()), await focus());
    }
    await closeOther();
    await settle(450);
    check("after a press on another pane's Close too", (await focus()) === (await FRONT()), await focus());
    await page.locator('[role="tab"][aria-selected="true"]').focus();
    await page.keyboard.press("Delete");
    await settle(450);
    check("after a tab is closed", (await focus()) === (await FRONT()), await focus());
    await page.locator('[data-row]:has(.calm-shape[data-state="ended"])').first().hover();
    await page.locator('[data-row]:has(.calm-shape[data-state="ended"])').first().locator(".calm-more button").click();
    await settle(250);
    await page.locator('[role="menuitem"]:text-is("Close")').click();
    await settle(500);
    check("after Close in a row's menu", (await focus()) === (await FRONT()), await focus());
  },
  async "mending 3: a split hides nothing"() {
    for (const width of [1440, 1280, 1024]) {
      await page.setViewportSize({ width, height: width === 1024 ? 768 : 900 });
      await show(page, { v: V });
      const seen = () => page.locator(".w-pane").evaluateAll((all) => all.map((one) => one.getAttribute("aria-label").split(",")[0]));
      const was = await seen();
      await press('.w-pane[data-front] [aria-label="Split to the right"]') || await command("split to the right");
      await settle(400);
      let now = await seen();
      check(`${width}: every pane is still there`, was.every((one) => now.includes(one)), `${was.length} before, now ${now.join(", ")}`);
      const why = await page.locator(".w-refused").innerText().catch(() => "");
      check(`${width}: refused with the reason, and Split below offered, with the keyboard`, /Too narrow.+under \d+ columns/s.test(why) && (await focus()) === "BUTTON Split below", why.replace(/\s+/g, " ") || "no word of it");
      await page.keyboard.press("Enter");
      await settle(400);
      now = await seen();
      check(`${width}: Split below splits, and hides nothing`, now.length === was.length + 1 && was.every((one) => now.includes(one)), now.join(", "));
    }
    await page.setViewportSize({ width: 1440, height: 900 });
    await show(page, { v: V });
    await page.keyboard.press("Meta+k");
    await page.keyboard.type("split to the right");
    await page.keyboard.press("Enter");
    await settle(400);
    check("from ⌘K the same, and Escape leaves the keyboard in the pane", (await count(".w-refused")) === 1);
    await page.keyboard.press("Escape");
    await settle(400);
    check("Escape", (await count(".w-refused")) === 0 && (await focus()) === (await FRONT()), await focus());
    await page.locator('[role="tab"][aria-selected="false"]').first().click();
    await settle(200);
    await press('.w-pane[data-front] [aria-label="Split to the right"]');
    await settle(300);
    check("with room it splits as before", (await count(".w-pane")) === 2 && (await count(".w-refused")) === 0);
  },
  async "mending 4: a number beside a hand"() {
    await page.locator('[aria-label="More for Chats"]').click({ force: true });
    await settle(200);
    await page.locator('[role="menuitem"]:text-is("Fold everything")').click();
    await settle(300);
    const rows = await store(() => {
      const s = window.whole.get();
      const loud = (one) => ["needs", "stuck", "failed"].includes(one.state);
      const under = (id) => Object.values(s.chats).filter((one) => one.from === id).flatMap((one) => [one, ...under(one.id)]);
      return [...document.querySelectorAll('[data-view="chats"] [data-row][aria-expanded="false"]')].map((row) => ({
        id: row.dataset.row, hand: row.querySelector('[data-part="trail"] .calm-shape')?.dataset.state ?? null, n: Number(row.querySelector('[data-part="trail"]').textContent),
        waits: under(row.dataset.row).filter(loud).length, all: under(row.dataset.row).length,
      }));
    });
    const wrong_ = rows.filter((one) => one.id !== "finished" && (one.waits > 0 ? one.hand !== "needs" || one.n !== one.waits : one.hand !== null || one.n !== one.all));
    check("a hand counts what waits, a plain count is plain", rows.length > 2 && wrong_.length === 0, JSON.stringify(wrong_[0] ?? rows.length));
    const finished = rows.find((one) => one.id === "finished");
    check("Finished has a plain count", finished?.hand === null, JSON.stringify(finished));
  },
  async "mending 5: the filter covers nothing"() {
    await press('button[aria-label="Find a chat"]');
    await press('button:text-is("Needs you")');
    const covered = () => store(() => { const box = document.querySelector('[data-view="chats"] .w-scroll').getBoundingClientRect(); return [...document.querySelectorAll('[data-view="chats"] [data-row]')].filter((row) => { const r = row.getBoundingClientRect(); const y = r.y + r.height / 2; return y < box.bottom && !row.contains(document.elementFromPoint(r.x + r.width / 2, y)); }).length; });
    const n = await count('[data-view="chats"] [data-row]');
    check("every row it found can be seen", (await covered()) === 0, `${await covered()} of ${n} covered`);
    const first = await page.locator('[data-view="chats"] [data-row]').first();
    const name = (await first.innerText()).trim();
    const r = await first.boundingBox();
    await page.mouse.click(r.x + 60, r.y + r.height / 2);
    await settle(300);
    check("a press on the first opens the first", (await FRONT()).endsWith(name), `${name}: ${await FRONT()}`);
    check("and what was found stays, uncovered", (await covered()) === 0 && (await count('[data-view="chats"] [data-row]')) === n);
    await show(page, { v: V });
    await press('button[aria-label="Find a chat"]');
    const row = page.locator('[data-view="chats"] [data-row]').nth(4);
    const want = (await row.innerText()).split("\n")[0].trim();
    const at_ = await row.boundingBox();
    await page.mouse.click(at_.x + 60, at_.y + at_.height / 2);
    await settle(400);
    check("a press on a row while the search is open opens that row", (await FRONT()).endsWith(want), `${want}: ${await FRONT()}`);
  },
  async "mending 6: names"() {
    for (const [width, side, step] of [[1024, 154, 8], [1440, 240, 16], [1600, 280, 16], [1920, 280, 16]]) {
      await page.setViewportSize({ width, height: 900 });
      await show(page, { v: V });
      const got = await store(() => { const x = (one) => one.querySelector(".calm-mark").getBoundingClientRect().x; const rows = [...document.querySelectorAll('[data-view="chats"] [data-row]')]; const child = rows.findIndex((one) => one.getAttribute("aria-level") === "2"); return { side: document.querySelector('.w-side[data-side="left"]').getBoundingClientRect().width, step: x(rows[child]) - x(rows[child - 1]) }; });
      check(`${width}: a column of ${side}, ${step} a level`, got.side === side && got.step === step, `${got.side}, ${got.step}`);
    }
    await page.setViewportSize({ width: 1440, height: 900 });
    await show(page, { v: V });
    check("the no-sandbox shield is full, with no slash", (await store(() => getComputedStyle(document.querySelector(".calm-fact")).maskImage)).includes("evenodd"));
  },
  async "mending 7: what was lost"() {
    const was = await count(".w-pane");
    check("⌘K has Close this pane", (await command("close this pane")).startsWith("Close this pane") && (await count(".w-pane")) === was - 1);
    check("and the keyboard is in the pane in front", (await focus()) === (await FRONT()), await focus());
    await show(page, { v: V });
    const under = () => store(() => { const s = window.whole.get(); const all = (id) => [id, ...Object.values(s.chats).filter((one) => one.from === id).flatMap((one) => all(one.id))]; return all(Object.values(s.chats).find((one) => one.name.startsWith("Make the basket")).id).filter((id) => s.chats[id].state === "working").length; });
    const [before, offered] = [await under(), await command("everything under")];
    check("⌘K stops a chat with everything under it", before > 1 && offered.startsWith("Stop this chat and everything under it") && (await under()) === 0, `${before} worked, ${await under()} do; ${offered}`);
    await press(".w-result button");
    check("with Undo", (await under()) === before);
    if (V === "m") check("a split tab has the mark of each pane", await page.locator(".w-tab-panes .calm-mark").count() === 3, String(await page.locator(".w-tab-panes .calm-mark").count()));
    const tiles = await store(() => [...document.querySelectorAll(".w-tab [data-part='picture'] rect")].map((one) => [Number(one.getAttribute("width")), Number(one.getAttribute("height"))]));
    if (V !== "m") check("a split tab has its small picture, a tile for each pane", tiles.length === 3 && tiles.flat().every((one) => one > 2), JSON.stringify(tiles));
    check("and says it", (await page.locator('[role="tab"][aria-selected="true"]').getAttribute("aria-label")).includes("split, 3 panes"));
    await page.locator('[data-view="chats"] [data-row]').first().focus();
    await page.keyboard.press("Meta+j");
    await settle(250);
    const views = () => page.locator('[aria-label="Navigation"] .w-view').evaluateAll((all) => all.map((one) => one.dataset.view).join());
    const two = await views();
    await press('button[aria-label="Chats"]');
    // With icons at both ends, the upper part's own icon takes the column away, and brings it back as it was.
    check(V === "m" ? "a press on the upper view's icon hides the column" : "a press on the upper view's icon closes only the upper view", two === (V === "m" ? "chats" : "chats,repos") && (await views()) === (V === "m" ? "" : "repos"), `${two} became ${await views()}`);
    await press('button[aria-label="Chats"]');
    check("and brings it back above the other", (await views()) === (V === "m" ? "chats" : "chats,repos"), await views());
  },
  async "mending 8: letters hold still"() {
    const up = () => store(() => { const by = {}; for (const one of document.querySelectorAll(".calm-mark")) { const who = one.querySelector(".calm-who"); const kind = who.dataset.pair !== undefined ? "two at 16" : who.dataset.short && getComputedStyle(who, "::before").content === `"${who.dataset.short}"` ? "one at 16" : "at 20"; const at = `${kind} ${getComputedStyle(who, "::before").translate}`; (by[at] ??= new Set()).add(one.dataset.state ?? "none"); } return Object.entries(by).map(([at, states]) => `${at}: ${[...states].join(" ")}`); });
    const all = await up();
    check("a letter stands in one place in every state", new Set(all.map((one) => one.split(" -")[0])).size === all.length && all.every((one) => /-(1\.5|2)px:/.test(one)), all.join("; "));
  },
  async "mending 9: the open ask's mark"() {
    const mark = await store(() => { const s = window.whole.get(); const on = document.querySelector(".w-asker .calm-mark"); const name = document.querySelector(".w-asker .w-from").textContent; return [on.dataset.state ?? "none", Object.values(s.chats).find((one) => one.name === name.trim()).state]; });
    check("it has its chat's state", mark[0] === mark[1], mark.join(" for a chat that is "));
  },
  async "mending 10: what is red"() {
    for (const theme of ["dark", "light"]) {
      await show(page, { v: V, theme });
      await page.locator('[aria-label="More for Chats"]').click({ force: true });
      await settle(200);
      await page.locator('[role="menuitem"]:text-is("Fold everything")').click();
      await press('[data-row="finished"]');
      await press('.w-status >> text=Notices');
      await page.mouse.move(700, 600);
      // Away: the hand, hands wherever they count, and a chat's own mark; the terminals, whose
      // colours are their programs'; the workspaces' own colours.
      await page.addStyleTag({ content: '.w-term, .w-hand, .w-ws > i, .calm-shape[data-state="needs"], [data-row]:not([data-row^="finished"]) .calm-mark .calm-shape, .w-tab .calm-shape, .w-pane-head .calm-shape, .w-row .calm-shape { visibility: hidden !important }' });
      const png = PNG.sync.read(await page.screenshot());
      const at_ = {};
      for (let y = 0; y < png.height; y += 1) for (let x = 0; x < png.width; x += 1) {
        const i = (y * png.width + x) * 4;
        const [r, g, b] = [png.data[i], png.data[i + 1], png.data[i + 2]];
        // The theme's red is pale in dark and deep in light: told by its hue and its strength, not its light.
        if (r > 80 && (r - g) / r > 0.2 && (r - b) / r > 0.2 && Math.abs(g - b) < 0.2 * r) { const where = `${Math.floor(x / 40) * 40},${Math.floor(y / 40) * 40}`; at_[where] = (at_[where] ?? 0) + 1; }
      }
      check(`${theme}: nothing else is red, with Finished and Notices open`, Object.keys(at_).length === 0, Object.entries(at_).slice(0, 8).map(([where, n]) => `${n} px at ${where}`).join("; "));
    }
    check("Not saved and Doctor keep their words", (await page.locator(".w-title").innerText()).includes("Not saved") && (await page.locator(".w-status").innerText()).includes("Doctor found 1 blocker"));
  },
  async "mending 11: Today's panes"() {
    await show(page, { look: "today", v: "" });
    await settle(1200);
    check("no error about a size", !page.troubles.some((one) => /negative/.test(one)), page.troubles[0]);
    const tiles = await store(() => [...document.querySelectorAll('[data-scope="tabs"][data-part="picture"] rect')].map((one) => Number(one.getAttribute("width")).toFixed(1)));
    check("the split tab's picture has three tiles", tiles.length === 3 && tiles.every((one) => one > 3), tiles.join());
    page.troubles.length = 0;
  },
};
/** In the mix a pane that is not in front has only its three dots. */
async function closeOther() {
  const pane = page.locator(".w-pane:not([data-front])").first();
  if (V !== "m") return pane.locator('[aria-label="Close the pane"]').click();
  await pane.hover();
  await pane.locator('button[aria-label^="More for"]').click();
  await page.locator('[role="menuitem"]', { hasText: "Close the pane" }).click();
}
const steps = {
  ...mendings,
  async "tooltips go at once, and the next comes at once"() {
    await point(700, 600);
    await point(...await at('button[aria-label="Explorer"]'));
    await settle(1100);
    check("a tooltip after a rest", (await tips())[0]?.startsWith("Explorer"), String(await tips()));
    const [x, y] = await at('button[aria-label="Search"]');
    await page.mouse.move(x, y);
    await settle(40);
    check("the next in the row 40 ms later, alone", /^Search[^,]*(, \S+)?$/.test(String(await tips())), String(await tips()));
    // Timed in the page: a busy machine is late to ask, not the tooltip late to go.
    await page.evaluate(() => {
      const button = document.querySelector('button[aria-label="Search"]');
      globalThis.__gone = new Promise((done) => button.addEventListener("pointerleave", () => {
        const from = performance.now();
        const look = () => (document.querySelector('[data-scope="tooltip"][data-part="root"]') === null ? done(performance.now() - from) : performance.now() - from > 2000 ? done(Infinity) : setTimeout(look, 1));
        look();
      }, { once: true }));
    });
    await page.mouse.move(700, 600);
    const gone = await page.evaluate(() => globalThis.__gone);
    check("gone 40 ms after the pointer left", gone <= 40, `${Math.round(gone)} ms`);
    for (const [css, says] of [['button[aria-label="Repos"]', "in a bar"], [".w-pane[data-front] [aria-label='Split below']", "under a pane's button"], [".w-hand", "under the hand"]]) {
      await page.mouse.move(700, 600);
      await settle(600);
      await point(...await at(css));
      await settle(1150);
      const from = await boxOf(css);
      const to = await boxOf('[data-scope="tooltip"][data-part="root"]').catch(() => null);
      if (to === null) { check(`a tooltip ${says}`, false); continue; }
      const below = to.y >= from.y + from.height - 1;
      const [sx, sy] = [from.x + from.width / 2, from.y + from.height / 2];
      const [ex, ey] = below ? [sx, to.y + 6] : [to.x + 8, sy];
      for (let n = 1; n <= 30; n += 1) { await page.mouse.move(sx + ((ex - sx) * n) / 30, sy + ((ey - sy) * n) / 30); await page.waitForTimeout(12); }
      await settle(120);
      check(`the pointer can go onto it ${says}`, (await tips()).length === 1);
      check(`it stands across the row, not along it ${says}`, below || css.includes("Repos"));
    }
  },
  async "the card, by pointer and by keyboard"() {
    await point(...await at("[data-row] >> nth=3"));
    await settle(700);
    const words = async () => (await count(".w-card")) ? (await page.locator(".w-card").innerText()).replace(/\s+/g, " ") : "";
    check("a card with harness, context and where it came from", /Harness .+ Context \d+% left From List the call sites/.test(await words()), await words());
    const row = await boxOf("[data-row] >> nth=3");
    const card = await boxOf(".w-card");
    check("it covers no row", card.x >= row.x + row.width);
    for (let x = row.x + row.width / 2; x < card.x + 30; x += 6) await page.mouse.move(x, row.y + 14);
    await settle();
    check("the pointer can go onto it", (await count(".w-card")) === 1);
    await page.mouse.move(700, 700);
    await settle(40);
    check("and it goes at once", (await count(".w-card")) === 0);
    await page.locator("[data-row] >> nth=1").focus();
    await page.keyboard.press("ArrowDown");
    await settle(700);
    check("the keyboard brings it", (await words()).includes("List the call sites"), await words());
    check("a screen reader is told", (await page.evaluate(() => document.activeElement.getAttribute("aria-describedby") ?? "")).includes("w-card"));
    await page.keyboard.press("Escape");
    await settle(40);
    check("Escape takes it away, and the keyboard stays", (await count(".w-card")) === 0 && (await focus()).startsWith("row"), await focus());
    await page.locator('[role="tab"][aria-selected="true"]').focus();
    await page.keyboard.press("ArrowRight");
    await settle(750);
    check("on a tab too", (await count(".w-card")) === 1);
  },
  async "a pane's buttons, and nothing moves"() {
    const all = () => page.evaluate(() => [...document.querySelectorAll(".w-pane *, .w-tabs *, .w-side *")].filter((one) => !one.closest(".calm-more, .working")).map((one) => { const r = one.getBoundingClientRect(); return `${r.x},${r.y},${r.width}`; }).join("|"));
    await page.mouse.move(700, 890);
    await settle(200);
    const before = await all();
    const other = ".w-pane:not([data-front])";
    const seen = () => page.locator(`${other} .w-pane-buttons`).first().evaluate((one) => getComputedStyle(one).opacity);
    check("the others' buttons are away at rest", (await seen()) === "0");
    await point(...await at(other));
    await settle(250);
    check("and there on hover", (await seen()) === "1");
    check("nothing has moved", (await all()) === before);
    const was = await count(".w-pane");
    await closeOther();
    await settle();
    check("another pane closes, by its button or its three dots", (await count(".w-pane")) === was - 1);
    await page.locator(".w-result button").click();
    await settle();
    check("Undo brings it back", (await count(".w-pane")) === was);
    check("the pane in front stayed", (await page.locator(".w-pane[data-front]").getAttribute("aria-label")).startsWith("Make the basket"));
    await page.locator('.w-pane[data-front] [aria-label="Stop"]').focus();
    check("Stop is reached by keyboard", (await focus()) === "BUTTON Stop", await focus());
    await page.keyboard.press("Enter");
    await settle();
    check("Stop stops", (await page.locator(".w-pane[data-front]").getAttribute("aria-label")).endsWith("idle"));
  },
  async "the bell"() {
    await page.locator('[aria-label$="to know"]').press("Enter");
    await settle(200);
    check("it opens, with the keyboard in it", (await focus()).includes("Got it"), await focus());
    await page.keyboard.press("Enter");
    await settle();
    check("Got it empties it, and it goes", (await count('[aria-label$="to know"]')) === 0);
  },
  async "the refused save"() {
    const says = await page.locator(".w-hand").getAttribute("aria-label");
    check("the hand says it, and names the workspaces", says.includes("could not be saved") && says.includes("search-rewrite"), says);
    await page.locator(".w-unsaved").click();
    await settle(250);
    check("its ask is open, with the keyboard on Save again", (await focus()).includes("Save again"), await focus());
    await page.keyboard.press("Enter");
    await settle(500);
    check("the button shows its work", (await count('.w-ask [data-pending], .w-ask [aria-disabled="true"]')) > 0);
    await settle(1500);
    check("then it is saved, and one less waits", (await page.locator(".w-saved").innerText()) === "Saved" && (V === "m" ? (await page.locator(".w-hand").getAttribute("aria-label")).includes("30 need") : (await page.locator(".w-hand").innerText()).trim() === "30"), await page.locator(".w-hand").innerText());
    check("and the keyboard is on the next ask", (await store(() => document.activeElement.closest(".w-ask") !== null)), await focus());
  },
  async "command K: tile, projects, pin, clear finished"() {
    const run = async (words) => { await page.keyboard.press("Meta+k"); await settle(); await page.keyboard.type(words); await settle(80); await page.keyboard.press("Enter"); await settle(250); };
    await run("clear finished");
    check("Finished is gone from Chats", (await count('[data-row="finished"]')) === 0);
    await page.locator(".w-result button").click();
    await settle();
    await page.locator('[data-row="finished"]').hover();
    await page.locator('[data-row="finished"] .calm-more button').click();
    await settle(200);
    check("Clear finished is in its own row's menu, alone", (await page.locator('[role="menuitem"]').allInnerTexts()).join() === "Clear finished", (await page.locator('[role="menuitem"]').allInnerTexts()).join());
    await page.keyboard.press("Escape");
    await settle(250);
    await run("hide the projects");
    check("the projects are away", (await count(".w-project-tile")) === 0 && (await count('button[aria-label="Explorer"]')) === 1);
    await run("show the projects");
    check("and back", (await count(".w-project-tile")) > 0);
    check("a pinned tab has its pin, and no close", (await count(".w-tab .w-pin")) === 1);
    await run("pin this tab");
    check("another is pinned", (await count(".w-tab .w-pin")) === 2);
    await run("tile all");
    const all = await panes();
    check("every open chat side by side", all.length + (await count(".w-fold-one")) === 7, `${all.length} panes, ${await count(".w-fold-one")} icons`);
    check("each has its 40 columns", all.every((one) => one.columns >= 40), all.map((one) => one.columns).join());
  },
  async "widths"() {
    for (const [width, height, least] of [[1440, 900, 40], [1280, 800, 40], [1024, 768, 60]]) {
      await page.setViewportSize({ width, height });
      await show(page, { v: V });
      const all = await panes();
      const spilled = await page.evaluate(() => [...document.querySelectorAll(".w-window button, .w-window [data-scope=button]")].filter((one) => { const r = one.getBoundingClientRect(); return r.width > 0 && (r.right > innerWidth + 1 || r.left < -1); }).length);
      check(`${width}: front has ${least} columns or more`, all.find((one) => one.front).columns >= least, all.map((one) => `${one.front ? "front " : ""}${one.columns} x ${one.rows}`).join(", "));
      check(`${width}: nothing spills`, spilled === 0);
    }
    check("1024: the others are icons", (await count(".w-fold-one")) === 2);
    await page.locator(".w-fold-one").first().press("Enter");
    await settle(200);
    check("an icon brings its pane to the front, with the keyboard", (await focus()).includes("Terminal of Write the failing"), await focus());
    check("and it too has 60 columns", (await panes()).find((one) => one.front).columns >= 60, (await panes()).map((one) => one.columns).join());
    await page.setViewportSize({ width: 1440, height: 900 });
    await settle(200);
    check("wide again, all three come back", (await count(".w-pane")) === 3);
  },
  async "reduced motion"() {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.evaluate(() => [...document.querySelectorAll(".proto-bar button")].find((one) => one.textContent === "An ask arrives")?.click());
    await settle(60);
    const moving = await page.evaluate(() => document.getAnimations().filter((one) => one.playState === "running" && (one.effect?.getComputedTiming().duration ?? 0) > 1).map((one) => one.animationName ?? one.transitionProperty ?? "script"));
    check("nothing moves when an ask arrives", moving.length === 0, moving.join());
    check("but it is there", (await count(".w-peek")) === 1);
    await page.emulateMedia({ reducedMotion: "no-preference" });
  },
};
try {
  for (const [name, step] of Object.entries(steps)) {
    if (wanted.length && !wanted.some((one) => name.includes(one))) continue;
    // The mix has no card by hover: `prove.mjs` has its details.
    if (V === "m" && name.startsWith("the card")) continue;
    const query = { v: V, bar: name === "reduced motion" ? "on" : "off" };
    if (page === undefined) page = await openWindow(browser, query);
    else { await page.setViewportSize({ width: 1440, height: 900 }); await page.mouse.move(700, 1); await show(page, query); }
    console.log(` ${name}`);
    try { await step(); } catch (error) { check(name, false, String(error).split("\n")[0]); }
    if (page.troubles.length) check("no error in the console", false, page.troubles[0]);
  }
} finally {
  await browser.close().catch(() => undefined);
}
console.log(wrong ? `${wrong} did not answer` : "all answered");
