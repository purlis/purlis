// PROTOTYPE (#10907), throwaway: never merged. Presses the built page as a person would, and says
// what it found: `node prototype/notices/try.mjs [name of a part]`.
import { readFileSync } from "node:fs";
import { launch, serve } from "../shoot.mjs";

const only = process.argv.slice(2);
let bad = 0;
const said = (what, good, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more === "" ? "" : `: ${more}`}`); };
const browser = await launch("chromium");
const page = await serve(browser);
const open = async (query, size = { width: 1440, height: 900 }) => {
  page.troubles.length = 0;
  await page.setViewportSize(size);
  await page.mouse.move(1, 1);
  await page.goto(`http://window.invalid/one.html?bar=off&${query}`);
  await page.waitForFunction(() => document.querySelector(".w-window") && globalThis.notices, undefined, { timeout: 25_000 });
  await page.waitForTimeout(400);
};
const run = (f, arg) => page.evaluate(f, arg);
const focused = () => run(() => { const on = document.activeElement; return `${on?.tagName} ${on?.getAttribute("aria-label") ?? on?.textContent?.slice(0, 40)}`; });
/** Reads the changes to their end by the wheel. */
const readOn = async () => {
  const view = await page.locator(".n-view-scroll").boundingBox();
  await page.mouse.move(view.x + 200, view.y + 200);
  for (let n = 0; n < 20; n++) { await page.mouse.wheel(0, 150); await page.waitForTimeout(25); }
  await page.waitForTimeout(150);
};
const LOOKS = ["dark", "light", "dark-high-contrast", "light-high-contrast", "custom"];
const axe = async (theme) => {
  const source = readFileSync(new URL("../../node_modules/axe-core/axe.min.js", import.meta.url), "utf8");
  for (const [query, size] of [["stop=hand&waiting=30"], ["stop=asks&card=ci6"], ["stop=line&program=shell"], ["stop=hand&waiting=5", { width: 1024, height: 768 }], ["stop=buttons"], ["stop=settings"], ["stop=kinds"]]) {
    await open(`${query}&theme=${theme}`, size);
    if (query.startsWith("stop=line")) { await run(() => { for (const card of ["question", "reach", "ci2"]) notices.add(notices.make(card, notices.LINED[0])); }); await page.waitForTimeout(300); await page.locator(".n-line button").first().click(); await page.waitForTimeout(300); }
    if (query.includes("ci6")) { await page.getByRole("button", { name: "Details" }).click(); await page.waitForTimeout(300); }
    await run(source);
    const found = await run(() => axe.run(document.querySelector(".w-window"), { runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"] }).then((all) => all.violations.map((one) => `${one.id} ×${one.nodes.length} ${one.nodes[0].target} ${one.nodes[0].any[0]?.message ?? ""}`)));
    said(`WCAG, ${theme}, ${query}${size ? ", 1024 px" : ""}`, found.length === 0, found.join(" ; ").slice(0, 700));
  }
};
const parts = {
  /** The maintainer's own list, a to h, and what Stop says. */
  async mine() {
    await open("stop=asks&card=ci6&look=last");
    const card = page.locator(".n-asks article.n-ask");
    said("a the chat's words are its first line and Show, not a number of letters", /The chat says/.test(await card.innerText()) && !/letters/.test(await card.innerText()));
    await card.getByRole("button", { name: "Show", exact: true }).click();
    said("a Show opens the rest", (await card.locator(".n-words-of[data-whole]").count()) === 1);
    const names = await run(() => [...document.querySelectorAll(".n-ask .n-name")].map((one) => `${one.textContent} ${Math.round(one.getBoundingClientRect().height)}`));
    said("b each file's name is one row, cut in its middle", names.every((one) => one.endsWith(" 18")) && names.some((one) => one.includes("…")), names.join(" | "));
    await open("stop=hand&waiting=0");
    await run(() => { const s = notices.get(); notices.put({ asks: [notices.make("question", notices.frontOf(s))], folded: [] }); });
    await page.waitForTimeout(400);
    const lines = () => page.locator(":is(.n-line, .n-asked-head)").count();
    said("d no line while its ask is in sight in Asks", (await lines()) === 0);
    await run(() => notices.set((s) => ({ right: { ...s.right, top: "updates" } })));
    await page.waitForTimeout(400);
    said("d and there once Asks is closed", (await lines()) === 1);
    await open("stop=hand&waiting=30");
    await run(() => notices.put({ scope: "project" }));
    await page.waitForTimeout(300);
    const below = page.locator(".n-below");
    said("e the foot says how many are below", /more below/.test(await below.innerText()), await below.innerText());
    const opened = await run(() => [document.querySelectorAll(".n-asks > .n-ask").length, document.querySelectorAll(".n-asks > .n-row").length]);
    said("g the first three open, the rest rows", opened[0] === 3 && opened[1] === 27, opened.join(" and "));
    await page.locator(".n-asks").evaluate((one) => (one.scrollTop = 900));
    await run(() => notices.add(notices.make("reach", notices.HIDDEN)));
    await page.mouse.move(1, 1);
    await page.waitForTimeout(400);
    said("e an urgent one out of sight is said there first", /Reach api/.test(await below.innerText()), (await below.innerText()).replaceAll("\n", " "));
    await open("stop=line&program=diff&motion=reduced");
    await run(() => notices.add(notices.make("reach", notices.LINED[0])));
    await page.waitForTimeout(60);
    const moving = () => run(() => document.getAnimations().filter((one) => one.playState === "running" && one.effect.getTiming().duration > 1).map((one) => one.animationName ?? one.transitionProperty).join(" "));
    said("with reduced motion the line and its card come without moving", (await moving()) === "", await moving());
    const at = await page.locator(".n-line button").first().boundingBox();
    await page.mouse.move(at.x + 10, at.y + 10, { steps: 4 });
    await run(() => notices.add({ ...notices.make("ci6", notices.LINED[0]), until: Date.now() + 20_000 }));
    await page.waitForTimeout(300);
    const now = await page.locator(".n-line button").first().boundingBox();
    said("a more urgent, longer ask does not move Answer under the pointer", Math.abs(at.y - now.y) < 1 && Math.abs(at.x - now.x) < 1, `${Math.round(at.x)},${Math.round(at.y)} / ${Math.round(now.x)},${Math.round(now.y)}`);
    await open("stop=asks&card=permission");
    const edges = await run(() => ["[data-yes]", "[data-no]"].map((css) => { const at = getComputedStyle(document.querySelector(`.n-asks article.n-ask ${css}`)); return `${at.backgroundColor} ${at.borderColor} ${at.boxShadow}`; }));
    said("f Allow and Deny weigh the same", edges[0] === edges[1], edges[0].slice(0, 80));
    for (const card of ["permission", "login", "question", "merge"]) {
      await open(`stop=asks&card=${card}`);
      await page.waitForTimeout(200);
      said(`h today's own ${card} stands beside the new one`, (await page.locator(".n-today-inbox button").count()) > 1, (await page.locator(".n-bench").innerText()).match(/\d+ px, \d+ rows/g)?.join(" / "));
    }
    await open("stop=hand&waiting=0");
    await run(() => { const s = notices.get(); notices.put({ asks: [notices.make("slow", notices.frontOf(s))], folded: [] }); });
    await page.waitForTimeout(300);
    await page.locator(".n-asks").getByRole("button", { name: "View changes" }).click();
    await page.waitForTimeout(900);
    await readOn();
    await page.locator(".n-view > footer").getByRole("button", { name: "Push", exact: true }).click();
    await page.keyboard.press("Escape");
    await page.waitForTimeout(10_800);
    const inside = await run(() => { const card = document.querySelector(".n-asks > .n-ask").getBoundingClientRect(); return [...document.querySelectorAll(".n-asks .n-far")].map((one) => { const at = one.getBoundingClientRect(); const busy = document.querySelector(".n-asks [data-work]").getBoundingClientRect(); return `${one.textContent} ${at.left >= card.left && at.right <= card.right && (at.right <= busy.left || at.left >= busy.right || at.top >= busy.bottom || at.bottom <= busy.top) ? "in" : "OUT"}`; }); });
    said("in the narrow card too, how far it is and Stop are whole", inside.length === 2 && inside.every((one) => one.endsWith(" in")), inside.join(", "));
    await page.locator(".n-asks").getByRole("button", { name: "Stop" }).click();
    await page.waitForTimeout(1900);
    said("Stop during a push says what the branch has", /Stopped\. Nothing was sent: fix-login still has/.test(await page.locator(".n-asks").innerText()), (await page.locator(".n-asks .n-stopped").innerText().catch(() => "nothing")));
  },
  /** c: what a line hides at the top right and at the bottom right, counted off the terminal. */
  async places() {
    for (const program of ["shell", "editor", "diff", "prompt"]) for (const full of program === "shell" ? [false, true] : [false]) {
      await open(`stop=line&program=${program}`);
      if (full) await run(() => Promise.all(notices.LINED.map((id) => new Promise((done) => notices.terms.get(id).write(`${Array.from({ length: 60 }, (_, n) => ` \u2713 src/login/case-${n}.test.ts (3 tests) in ${n * 7} ms, on the older runtime`).join("\r\n")}\r\nweb-shop $ `, done)))));
      await page.waitForTimeout(200);
      const rows = await run(() => notices.LINED.slice(0, 2).flatMap((id) => {
        const pane = document.querySelector(`[data-pane="${id}"]`), at = pane.getBoundingClientRect(), grid = pane.querySelector(".xterm-screen").getBoundingClientRect(), term = notices.terms.get(id), b = term.buffer.active;
        const cw = grid.width / term.cols, ch = grid.height / term.rows, w = Math.min(266, at.width - 16), h = at.width < 460 ? 50 : 32;
        return ["top", "bottom"].map((place) => {
          const y = place === "top" ? at.top + 37 : at.bottom - (at.width < 460 ? 26 : 4) - h, x = at.right - 8 - w;
          let hides = 0, cursor = false;
          for (let row = 0; row < term.rows; row++) {
            const top = grid.top + row * ch;
            if (top + ch <= y + 1 || top >= y + h - 1) continue;
            const text = b.getLine(b.viewportY + row).translateToString(false);
            hides += text.slice(Math.max(0, Math.floor((x - grid.left) / cw)), Math.ceil((x + w - grid.left) / cw)).replaceAll(" ", "").length;
            if (row === b.cursorY) cursor = true;
          }
          return `${term.cols} columns, ${place}: ${hides} letters${cursor ? " and the cursor's row" : ""}`;
        });
      }));
      console.log(`     ${program}${full ? ", screen full" : ""}: ${rows.join("; ")}`);
    }
  },
  async hand() {
    await open("stop=hand&waiting=5");
    const moves = () => run(() => document.querySelector(".w-title .w-hand svg").getAnimations().length);
    await run(() => notices.add(notices.make("question", notices.HIDDEN)));
    await page.waitForTimeout(60);
    said("an ask makes the hand hop", (await moves()) === 1);
    await page.waitForTimeout(1200);
    await run(() => notices.set({ quiet: true }));
    await run(() => notices.add(notices.make("question", notices.HIDDEN)));
    await page.waitForTimeout(60);
    said("not while Quiet is on", (await moves()) === 0);
    await open("stop=hand&waiting=5&motion=reduced");
    await run(() => notices.add(notices.make("question", notices.HIDDEN)));
    await page.waitForTimeout(60);
    said("not with reduced motion, and the number changes", (await moves()) === 0, await page.locator(".w-title .w-hand").innerText());
    await open("stop=hand&waiting=5");
    await page.locator(".w-title .w-hand").click();
    await page.waitForTimeout(150);
    said("the hand opens Asks with the keyboard in it", await run(() => !!document.activeElement.closest('[aria-label="Attention"]')), await focused());
  },
  async line() {
    await open("stop=line&program=prompt");
    const sizes = () => run(() => notices.LINED.map((id) => `${notices.terms.get(id).cols}x${notices.terms.get(id).rows}`).join(" "));
    const was = await sizes();
    await page.locator(".w-pane .n-term").first().click({ position: { x: 40, y: 300 } });
    await page.keyboard.type("half a sen");
    await run(() => { for (let at = 0; at < 10; at++) notices.add(notices.make(["question", "reach", "login"][at % 3], [...notices.LINED, notices.HIDDEN][at % 4])); });
    await page.waitForTimeout(300);
    said("ten asks leave the keyboard in the terminal", await run(() => !!document.activeElement.closest(".n-term")), await focused());
    await page.keyboard.type("tence");
    const text = await run(() => { const b = notices.terms.get(notices.LINED[0]).buffer.active; return b.getLine(b.baseY + b.cursorY).translateToString(true); });
    said("what is typed goes on in the terminal", text.endsWith("half a sentence"), text.trim().slice(-20));
    said("no terminal changes its size for the line", (await sizes()) === was, was);
    const lines = await run(() => [...document.querySelectorAll(".n-line")].map((one) => { const box = one.getBoundingClientRect(); return [Math.round(box.width), Math.round(box.height)]; }));
    said("a line is at most 320 wide, and at most two rows high", lines.length === 2 && lines.every(([w, h]) => w <= 320 && h <= 52), JSON.stringify(lines));
    said("a pane under 10 rows has Answer in its head", (await page.locator(".n-asked-head").count()) === 1);
    await page.locator(".n-asked-head button").click();
    await page.waitForTimeout(150);
    const over = await page.locator(".n-over").boundingBox();
    said("its ask is whole, inside the window", over !== null && over.y >= 0 && over.y + over.height <= 900, JSON.stringify(over));
    await page.keyboard.press("Escape");
    await page.waitForTimeout(100);
    said("Escape closes it", (await page.locator(".n-over").count()) === 0, await focused());
    await page.waitForTimeout(400);
    // One press folds one ask since the second score.
    for (let n = 0; n < 6 && (await page.locator(".n-bell").count()) === 0; n++) { await page.mouse.move(1, 1); await page.locator(":is(.n-line, .n-asked-head) [aria-label^=Fold]").first().click(); await page.waitForTimeout(100); }
    said("× folds the line into the head's bell", (await page.locator(":is(.n-line, .n-asked-head)").count()) === 1 && (await page.locator(".n-bell").count()) === 1);
    await open("stop=line&program=diff");
    await run(() => notices.add(notices.make("permission", notices.LINED[0])));
    await page.waitForTimeout(150);
    said("a permission opens no line, only the bell", (await page.locator(":is(.n-line, .n-asked-head)").count()) === 0 && (await page.locator(".n-bell").count()) === 1);
    await open("stop=line&program=fresh");
    await run(() => notices.add(notices.make("question", notices.LINED[0])));
    await page.waitForTimeout(300);
    said("with the cursor at the top, the line stands low", (await page.locator(":is(.n-line, .n-asked-head)").getAttribute("data-at")) === "low");
    await open("stop=line&program=prompt&line=today");
    const before = await sizes();
    await run(() => notices.add(notices.make("question", notices.LINED[0])));
    await page.waitForTimeout(400);
    said("today's strip does change the terminal's size", (await sizes()) !== before, `${before} to ${await sizes()}`);
  },
  async asks() {
    await open("stop=hand&waiting=30");
    await run(() => notices.put({ scope: "project" }));
    await page.waitForTimeout(200);
    const list = page.locator('[aria-label="Attention"] .n-asks');
    const box = await list.boundingBox();
    let moved = 0;
    for (const y of [40, 140, 260, 400, 560]) {
      await list.evaluate((one) => (one.scrollTop = 0));
      await page.mouse.move(box.x + box.width / 2, box.y + y);
      await page.mouse.wheel(0, 200);
      await page.waitForTimeout(150);
      if ((await list.evaluate((one) => one.scrollTop)) > 100) moved += 1;
    }
    said("the wheel moves the list from five points of its cards", moved === 5, `${moved} of 5`);
    said("nothing scrolls inside a card", await run(() => [...document.querySelectorAll(".n-ask *")].every((one) => !/auto|scroll/.test(getComputedStyle(one).overflowY))));
    await list.evaluate((one) => (one.scrollTop = 0));
    await run(() => document.querySelector(".n-asks [data-no]").focus());
    await page.keyboard.press("Enter");
    await page.waitForTimeout(400);
    await page.waitForTimeout(500);
    said("after an answer the keyboard is on the next ask, not on an Allow", await run(() => !!document.activeElement.closest("[data-ask]") && !document.activeElement.matches("[data-yes]")), await focused());
    for (const [flow, want] of [["b", 2], ["a", 3]]) {
      await open(`stop=asks&card=ci2&flow=${flow}`);
      await page.getByRole("button", { name: "View changes" }).click();
      await page.waitForTimeout(700);
      const foot = page.locator(".n-view > footer");
      await readOn();
      if (flow === "a") { await foot.getByRole("button", { name: "Push…" }).click(); await page.mouse.move(1, 1); await page.waitForTimeout(500); }
      const inside = await foot.boundingBox();
      said(`${flow}: the answers are in sight under the changes`, inside.y + inside.height <= 900);
      await foot.getByRole("button", { name: "Push", exact: true }).click();
      await page.waitForTimeout(1700);
      said(`${flow}: a push takes ${want} presses`, (await run(() => notices.q().presses)) === want && (await run(() => notices.q().asks.length)) === 0, await run(() => notices.q().presses));
    }
    await open("stop=asks&card=ci2&flow=b");
    await page.getByRole("button", { name: "View changes" }).click();
    await page.waitForTimeout(700);
    await readOn();
    await run(() => notices.put((s) => ({ forge: { ...s.forge, moved: "other" } })));
    await page.locator(".n-view > footer").getByRole("button", { name: "Push", exact: true }).click();
    await page.waitForTimeout(1500);
    said("lines that changed under the press push nothing, and say so", (await page.locator(".n-view [role=alert]").innerText()).includes("other lines now") && (await run(() => notices.q().asks.length)) === 1);
  },
  async buttons() {
    await open("stop=buttons");
    const rows = page.locator(".n-buttons tbody tr");
    const act = (n) => rows.nth(n).locator("[data-act]");
    const phase = (n) => act(n).getAttribute("data-phase");
    for (const [n, ms] of [[0, 100], [1, 1000], [3, 1000]]) {
      const widths = new Set(), phases = new Set();
      await act(n).click();
      for (let at = 0; at < (ms + 700) / 50; at++) { widths.add((await act(n).boundingBox()).width); phases.add(await phase(n)); await page.waitForTimeout(35); }
      said(`${ms} ms: one width, ${n === 0 ? "no mark" : "a mark"}`, widths.size === 1 && phases.has("marked") === (n !== 0), `${[...widths]} ${[...phases]}`);
    }
    said("a refusal is said beside the button", (await rows.nth(3).locator("[role=alert]").innerText()).includes("refused"));
    for (const after of [150, 300]) {
      await open(`stop=buttons&after=${after}`);
      // The quickest of five: the rest is this machine being busy.
      let came = 9999;
      for (let at = 0; at < 5; at++) {
        await page.waitForTimeout(at ? 1400 : 0);
        came = Math.min(came, await run(() => new Promise((done) => {
        const one = document.querySelectorAll(".n-buttons tbody tr")[1].querySelector("[data-act]");
        const from = performance.now();
        new MutationObserver(() => one.dataset.phase === "marked" && done(performance.now() - from)).observe(one, { attributes: true });
        one.click();
      })));
      }
      said(`the mark comes after ${after} ms`, came >= after - 5 && came < after + 120, Math.round(came));
    }
    await act(1).click().catch(() => undefined);
    const ground = await run(() => {
      const lum = (css) => { const c = document.createElement("canvas").getContext("2d", { willReadFrequently: true }); c.fillStyle = "#17161c"; const front = getComputedStyle(document.querySelector(".w-window")).getPropertyValue("--front"); c.fillStyle = front; c.fillRect(0, 0, 1, 1); c.fillStyle = css; c.fillRect(0, 0, 1, 1); const f = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); const [r, g, b] = c.getImageData(0, 0, 1, 1).data; return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
      const probe = document.createElement("i"); document.querySelector(".w-window").append(probe);
      const of = (name) => { probe.style.background = `var(${name})`; return lum(getComputedStyle(probe).backgroundColor); };
      const between = (a, b) => ((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)).toFixed(2);
      const got = { plain: between(of("--step-2"), of("--step-3")), main: between(of("--main-hover"), of("--main-pressed")) };
      probe.remove();
      return got;
    });
    said("pressed from hover is at least 1.25 to 1", ground.plain >= 1.25 && ground.main >= 1.25, JSON.stringify(ground));
  },
  async tips() {
    await open("stop=tips");
    const icons = page.locator(".n-strip").first().getByRole("button");
    const there = () => run(() => [...document.querySelectorAll('[data-scope="tooltip"][data-part="root"]')].map((one) => one.textContent).join("|"));
    // As a pointer goes: a jump in one step is no hover for React Aria.
    const to = async (n) => { const at = await icons.nth(n).boundingBox(); await page.mouse.move(at.x + 14, at.y + 14, { steps: 5 }); };
    await to(0);
    await page.waitForTimeout(250);
    said("nothing after 250 ms", (await there()) === "");
    await page.waitForTimeout(400);
    said("nor after 650 ms", (await there()) === "", await there());
    await page.waitForTimeout(400);
    said("there after a little over 0.8 s", (await there()) === "Search", await there());
    await to(1);
    await page.waitForTimeout(80);
    said("the next one at once, alone", (await there()) === "New file", await there());
    // Timed on the page itself, from the move to the tooltip's last frame; the quickest of three.
    let gone = 9999, drawn = 0;
    for (let n = 0; n < 3; n++) {
      await to(1);
      await page.waitForFunction(() => document.querySelector('[data-scope="tooltip"][data-part="root"]'));
      const left = run(() => new Promise((done) => addEventListener("pointermove", () => { const from = performance.now(); let frames = 0; const look = () => (document.querySelector('[data-scope="tooltip"][data-part="root"]') ? (frames++, requestAnimationFrame(look)) : done([performance.now() - from, frames])); look(); }, { once: true })));
      await page.waitForTimeout(60);
      await page.mouse.move(700, 700);
      const [ms, frames] = await left; if (ms < gone) { gone = ms; drawn = frames; }
    }
    said("gone within 80 ms, or within 3 frames where this machine draws slower", gone <= 80 || drawn <= 3, `${Math.round(gone)} ms, ${drawn} frames`);
    await page.keyboard.press("Tab");
    await icons.nth(2).focus();
    await page.waitForTimeout(700);
    said("the keyboard gets it too", (await there()).includes("New folder"), await there());
  },
  /** The calm card, the second a sign stays, and the quiet tooltip. */
  async calm() {
    await open("stop=kinds");
    await page.waitForTimeout(300);
    const high = await run(() => Object.fromEntries([...document.querySelectorAll("[data-measured]")].map((one) => [one.dataset.measured, Math.round(one.getBoundingClientRect().height)])));
    const of = (name) => high[`${name}:`];
    said("a push is at most 170 px high at 280 px, a command at most 110", of("A, recommended") <= 170 && of("CI push, 2 files") <= 170 && of("A command") <= 110, JSON.stringify(high));
    const rows = await run(() => [...document.querySelectorAll('[data-look="a"]')].map((one) => ({ kind: one.dataset.kind, title: Math.round(one.querySelector("h3").getBoundingClientRect().height / 18), grave: one.querySelectorAll(".n-grave").length, tops: new Set([...one.querySelectorAll(".w-answers > button")].map((two) => Math.round(two.getBoundingClientRect().top))).size, code: [...one.querySelectorAll("code")].map((two) => two.textContent).join() })));
    said("every kind: a title of two rows at most, one grave line at most, the answers on one line", rows.every((one) => one.title <= 2 && one.grave <= 1 && one.tops === 1), rows.filter((one) => one.title > 2 || one.grave > 1 || one.tops > 1).map((one) => JSON.stringify(one)).join(" "));
    const loud = await run(() => [...document.querySelectorAll('[data-look="a"] [data-yes][data-variant="primary"]')].map((one) => one.textContent).filter((one) => !/^Approve/.test(one)));
    said("no act that cannot be taken back is the brightest button", loud.length === 0, loud.join());
    const counts = await run(() => [...document.querySelectorAll('[data-look="a"] .n-grave > b')].map((one) => `${one.previousElementSibling.textContent}${one.textContent} ${one.previousElementSibling.scrollWidth <= one.previousElementSibling.clientWidth + 1 && one.scrollWidth <= one.clientWidth + 1 && one.getBoundingClientRect().right <= one.closest("article").getBoundingClientRect().right - 11 ? "whole" : "CUT"}`));
    said("the grave line says how many more there are, whole", counts.length >= 2 && counts.every((one) => one.endsWith("whole")), counts.join(" | "));
    said("code letters only for a command", rows.every((one) => one.code === "" || one.kind === "permission"));
    await open("stop=hand&waiting=0");
    const start = async (card, ms) => { await page.mouse.move(1, 1); await page.waitForTimeout(300); await run(([one, by]) => { const ask = notices.make(one, notices.HIDDEN); const next = notices.make("question", notices.HIDDEN); notices.put({ asks: [{ ...ask, since: Date.now() - 60_000, yes: { ...ask.yes, ms: by, again: undefined, opens: undefined } }, next], ended: [], signs: {}, scope: "project", turned: { [ask.id]: true, [next.id]: true }, opened: { [ask.id]: { at: "14:02", lines: 1 } }, seen: { [ask.id]: (ask.files ?? []).map((two) => two.path) } }); }, [card, ms]); const at = await page.locator('.n-asks [data-kind="question"]').boundingBox(); await page.mouse.move(at.x + 20, at.y + 6, { steps: 3 }); await page.waitForTimeout(300); };
    /** When a mark was in the list, from the press on, and when the result was. */
    const watch = () => run(() => new Promise((done) => { const from = performance.now(), marks = []; let said_ = 0; const look = () => { const now = performance.now() - from; if (document.querySelector(".n-asks .working[data-alone]")) marks.push(now); if (!said_ && document.querySelector(".n-asks .n-ghost, .n-asks .n-trouble")) said_ = now; if (now < 2600) requestAnimationFrame(look); else done({ first: Math.round(marks[0] ?? -1), last: Math.round(marks.at(-1) ?? -1), result: Math.round(said_) }); }; document.querySelector('.n-asks [data-ask] [data-yes]').click(); look(); }));
    await start("save", 200);
    const quick = await watch();
    said("work of 200 ms shows no sign", quick.first === -1 && quick.result > 0, JSON.stringify(quick));
    await start("save", 500);
    const some = await watch();
    said("work of 500 ms: the sign from 300 ms, its result at once, and the sign ends its second", some.first >= 280 && some.first < 480 && some.result < some.last - 250 && some.last - some.first > 900 && some.last - some.first < 1200, JSON.stringify(some));
    await start("refused", 500);
    const no = await watch();
    said("refused after 500 ms: why is said at once, and the sign ends its second", no.result < no.last - 250 && no.last - no.first > 900 && no.last - no.first < 1200, JSON.stringify(no));
    await start("refused", 500);
    await run(() => document.querySelector('.n-asks [data-ask] [data-yes]').click());
    await page.waitForTimeout(700);
    await run(() => document.querySelector('.n-asks [data-ask] [data-yes]').click());
    await page.waitForTimeout(700);
    said("and the button takes its next press while the sign still turns", (await run(() => notices.q().ended.length)) === 1);
    for (const theme of LOOKS) {
      await open(`stop=tips&theme=${theme}`);
      const buttons = page.locator(".n-strip").first().locator("button");
      const first = await buttons.nth(0).boundingBox(), second = await buttons.nth(1).boundingBox();
      const tips = () => page.locator('[data-scope="tooltip"][data-part="root"]').count();
      await page.mouse.move(first.x + 8, first.y + 8, { steps: 2 });
      await page.waitForTimeout(600);
      const early = await tips();
      await page.waitForTimeout(500);
      const late = await tips();
      const looks = await run(() => { const at = getComputedStyle(document.querySelector('[data-scope="tooltip"][data-part="root"]')); const pen = document.createElement("canvas").getContext("2d", { willReadFrequently: true }); const rgb = (one) => { pen.clearRect(0, 0, 1, 1); pen.fillStyle = one; pen.fillRect(0, 0, 1, 1); return [...pen.getImageData(0, 0, 1, 1).data].slice(0, 3); }; const light = (one) => { const [r, g, b] = rgb(one).map((v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; }; const to = (a, b) => (Math.max(light(a), light(b)) + 0.05) / (Math.min(light(a), light(b)) + 0.05); const muted = getComputedStyle(document.documentElement).getPropertyValue("--text-muted"); return { words: to(at.color, at.backgroundColor), key: to(muted, at.backgroundColor), size: at.fontSize }; });
      await page.mouse.move(second.x + 8, second.y + 8, { steps: 2 });
      await page.waitForTimeout(60);
      const along = await tips();
      await page.mouse.move(700, 700);
      said(`tooltip, ${theme}: after 0.8 s, at once along the row, words and key at 4.5 to 1`, early === 0 && late === 1 && along === 1 && looks.words >= 4.5 && looks.key >= 4.5, JSON.stringify({ early, late, along, ...looks }));
    }
  },
  /** The WCAG check on what the second score added: after a Stop, a room that is over, a brief, a word. */
  async mended() {
    const source = readFileSync(new URL("../../node_modules/axe-core/axe.min.js", import.meta.url), "utf8");
    for (const theme of LOOKS) {
      await open(`stop=hand&waiting=0&theme=${theme}`);
      await run(() => { const asks = ["slow", "reach", "question", "dispatch"].map((one) => notices.make(one, notices.HIDDEN)); const [a, b, c, d] = asks; notices.put({ asks, scope: "project", turned: Object.fromEntries(asks.map((one) => [one.id, true])), stops: { [a.id]: { says: "Stopped. Nothing was sent: `fix-login` still has `7c2e91a`.", state: "unknown" } } }); window.four = [a.id, b.id, c.id, d.id]; });
      await page.waitForTimeout(300);
      await page.locator('.n-asks [data-kind="dispatch"]').getByRole("button", { name: "Read the brief" }).click();
      await page.waitForTimeout(700);
      await run(() => notices.withdraw([window.four[1]], "elsewhere"));
      await page.locator('.n-asks [data-kind="question"]').evaluate((one) => one.focus());
      await page.keyboard.press("Enter");
      await page.waitForTimeout(100);
      await run(source);
      const found = await run(() => axe.run(document.querySelector("body"), { exclude: [".n-bar", ".n-says"], runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"] }).then((all) => all.violations.map((one) => `${one.id} ×${one.nodes.length} ${one.nodes[0].target} ${one.nodes[0].any[0]?.message ?? ""}`)));
      said(`WCAG, ${theme}, after a Stop, a room that is over, a brief and a word`, found.length === 0, found.join(" ; ").slice(0, 700));
    }
  },
  ...Object.fromEntries(LOOKS.map((theme) => [`axe-${theme}`, () => axe(theme)])),
};
try {
  for (const [name, part] of Object.entries(parts)) {
    if (only.length && !only.includes(name)) continue;
    console.log(`-- ${name}`);
    try { await part(); } catch (error) { said(name, false, String(error).split("\n").slice(0, 2).join(" ")); }
    if (page.troubles.length) said("no errors on the page", false, page.troubles[0]);
  }
} finally { await browser.close().catch(() => undefined); }
console.log(bad ? `${bad} bad` : "all good");
process.exitCode = bad ? 1 : 0;
