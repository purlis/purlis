// PROTOTYPE (#10907), throwaway: never merged. Presses the built page as a person would, and says
// what it found: `node prototype/notices/try.mjs [name of a part]`.
import { readFileSync } from "node:fs";
import { launch, serve } from "../shoot.mjs";

const only = process.argv[2];
let bad = 0;
const said = (what, good, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more === "" ? "" : `: ${more}`}`); };
const browser = await launch("chromium");
const page = await serve(browser);
const open = async (query, size = { width: 1440, height: 900 }) => {
  page.troubles.length = 0;
  await page.setViewportSize(size);
  await page.mouse.move(1, 1);
  await page.goto(`http://window.invalid/notices.html?${query}`);
  await page.waitForFunction(() => document.querySelector(".w-window") && globalThis.notices, undefined, { timeout: 25_000 });
  await page.waitForTimeout(400);
};
const run = (f, arg) => page.evaluate(f, arg);
const focused = () => run(() => { const on = document.activeElement; return `${on?.tagName} ${on?.getAttribute("aria-label") ?? on?.textContent?.slice(0, 40)}`; });
const parts = {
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
    said("a line is at most 320 by 32", lines.length === 2 && lines.every(([w, h]) => w <= 320 && h <= 32), JSON.stringify(lines));
    said("a pane under 10 rows has Answer in its head", (await page.locator(".n-head-answer").count()) === 1);
    await page.locator(".n-head-answer").click();
    await page.waitForTimeout(150);
    const over = await page.locator(".n-over").boundingBox();
    said("its ask is whole, inside the window", over !== null && over.y >= 0 && over.y + over.height <= 900, JSON.stringify(over));
    await page.keyboard.press("Escape");
    await page.waitForTimeout(100);
    said("Escape closes it", (await page.locator(".n-over").count()) === 0, await focused());
    await page.locator(".n-line [aria-label^=Fold]").first().click();
    await page.waitForTimeout(100);
    said("× folds the line into the head's bell", (await page.locator(".n-line").count()) === 1 && (await page.locator(".n-bell").count()) === 1);
    await open("stop=line&program=diff");
    await run(() => notices.add(notices.make("permission", notices.LINED[0])));
    await page.waitForTimeout(150);
    said("a permission opens no line, only the bell", (await page.locator(".n-line").count()) === 0 && (await page.locator(".n-bell").count()) === 1);
    await open("stop=line&program=fresh");
    await run(() => notices.add(notices.make("question", notices.LINED[0])));
    await page.waitForTimeout(300);
    said("with the cursor at the top, the line stands low", (await page.locator(".n-line").getAttribute("data-at")) === "low");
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
    said("after an answer the keyboard is on the next ask, not on an Allow", await run(() => !!document.activeElement.closest("[data-ask]") && !document.activeElement.matches("[data-yes]")), await focused());
    for (const [flow, want] of [["b", 2], ["a", 3]]) {
      await open(`stop=asks&card=ci2&flow=${flow}`);
      await page.getByRole("button", { name: "View changes" }).click();
      await page.waitForTimeout(700);
      const foot = page.locator(".n-view > footer");
      if (flow === "a") { await foot.getByRole("button", { name: "Push…" }).click(); await page.waitForTimeout(150); }
      const inside = await foot.boundingBox();
      said(`${flow}: the answers are in sight under the changes`, inside.y + inside.height <= 900);
      await foot.getByRole("button", { name: "Push", exact: true }).click();
      await page.waitForTimeout(1700);
      said(`${flow}: a push takes ${want} presses`, (await run(() => notices.q().presses)) === want && (await run(() => notices.q().asks.length)) === 0, await run(() => notices.q().presses));
    }
    await open("stop=asks&card=ci2&flow=b");
    await page.getByRole("button", { name: "View changes" }).click();
    await page.waitForTimeout(700);
    await run(() => notices.put((s) => ({ forge: { ...s.forge, moved: "other" } })));
    await page.locator(".n-view > footer").getByRole("button", { name: "Push", exact: true }).click();
    await page.waitForTimeout(1500);
    said("lines that changed under the press push nothing, and say so", (await page.locator(".n-view [role=alert]").innerText()).includes("others now") && (await run(() => notices.q().asks.length)) === 1);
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
    await page.waitForTimeout(500);
    said("there after 750 ms", (await there()) === "Search", await there());
    await to(1);
    await page.waitForTimeout(80);
    said("the next one at once, alone", (await there()) === "New file", await there());
    await page.mouse.move(700, 700);
    await page.waitForTimeout(80);
    said("gone within 80 ms", (await there()) === "", await there());
    await page.keyboard.press("Tab");
    await icons.nth(2).focus();
    await page.waitForTimeout(700);
    said("the keyboard gets it too", (await there()).includes("New folder"), await there());
  },
  async axe() {
    const source = readFileSync(new URL("../../node_modules/axe-core/axe.min.js", import.meta.url), "utf8");
    for (const query of ["stop=hand&waiting=30", "stop=asks&card=ci2", "stop=asks&card=run&theme=light", "stop=line", "stop=buttons&theme=light", "stop=settings", "stop=inbox&waiting=5&theme=light"]) {
      await open(query);
      if (query === "stop=line") { await run(() => notices.add(notices.make("question", notices.LINED[0]))); await page.waitForTimeout(400); }
      await run(source);
      const found = await run(() => axe.run(document.querySelector(".w-window"), { runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"] }).then((all) => all.violations.map((one) => `${one.id} ×${one.nodes.length} ${one.nodes[0].target} ${one.nodes[0].any[0]?.message ?? ""}`)));
      said(`WCAG, ${query}`, found.length === 0, found.join(" ; ").slice(0, 700));
    }
  },
};
try {
  for (const [name, part] of Object.entries(parts)) {
    if (only && name !== only) continue;
    console.log(`-- ${name}`);
    try { await part(); } catch (error) { said(name, false, String(error).split("\n").slice(0, 2).join(" ")); }
    if (page.troubles.length) said("no errors on the page", false, page.troubles[0]);
  }
} finally { await browser.close().catch(() => undefined); }
console.log(bad ? `${bad} bad` : "all good");
process.exitCode = bad ? 1 : 0;
