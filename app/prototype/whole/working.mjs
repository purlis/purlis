// PROTOTYPE (#10909), throwaway: never merged. What the sign for working costs, with 16 and with 200
// of them in sight, that they turn in step, and that they stand still when motion is reduced.
//   node prototype/whole/working.mjs
import { launch, serve, show } from "../shoot.mjs";

const browser = await launch("chromium");
let wrong = 0;
const check = (says, ok, more = "") => { if (!ok) wrong += 1; console.log(`${ok ? "  ok  " : "  NO  "} ${says}${more ? ` (${more})` : ""}`); };
const page = await serve(browser);
const cdp = await page.context().newCDPSession(page);
await cdp.send("Performance.enable");
const metrics = async () => Object.fromEntries((await cdp.send("Performance.getMetrics")).metrics.map((one) => [one.name, one.value]));
const SECONDS = 3;
try {
  for (const work of ["none", "ring", "light", "line"]) {
    for (const many of [16, 200]) {
      await show(page, { v: "m", work });
      await page.evaluate((n) => {
        const from = document.querySelector('[data-view="chats"] .calm-mark[data-state="working"]');
        const row = document.createElement("div");
        row.id = "many"; row.dataset.scope = "tree"; row.dataset.part = "root";
        row.style.cssText = "position:fixed;inset:80px auto auto 320px;z-index:9;display:grid!important;grid-template-columns:repeat(20,26px);gap:6px;background:var(--desk)";
        for (const one of document.querySelectorAll(".working")) one.closest(".calm-shape").style.display = "none";
        for (let at = 0; at < n; at += 1) row.append(from.cloneNode(true));
        document.querySelector(".w-window").append(row);
        for (const one of row.querySelectorAll(".calm-shape")) one.style.removeProperty("display");
      }, many);
      await page.waitForTimeout(300);
      const from = await metrics();
      const frames = await page.evaluate((seconds) => new Promise((done) => { let n = 0; let last = performance.now(); let worst = 0; const start = last; const go = (now) => { n += 1; worst = Math.max(worst, now - last); last = now; if (now - start < seconds * 1000) requestAnimationFrame(go); else done([Math.round((n / (now - start)) * 1000), Math.round(worst)]); }; requestAnimationFrame(go); }), SECONDS);
      const to = await metrics();
      const per = (name) => (((to[name] - from[name]) / SECONDS) * 1000).toFixed(1);
      const turning = await page.evaluate(() => { const all = document.getElementById("many").getAnimations({ subtree: true }); return { n: all.length, starts: new Set(all.map((one) => one.startTime)).size, moves: [...new Set(all.flatMap((one) => one.effect.getKeyframes().flatMap((k) => Object.keys(k)).filter((k) => !["offset", "easing", "composite", "computedOffset"].includes(k))))].join() }; });
      console.log(`    ${work}, ${many}: ${frames[0]} frames a second, worst ${frames[1]} ms; main thread ${per("TaskDuration")} ms a second, layouts ${to.LayoutCount - from.LayoutCount}`);
      if (work !== "none") check(`${work}, ${many}: only ${work === "ring" ? "opacity" : "transform"} changes, all in step, nothing is laid out`, turning.n === many && turning.starts === 1 && turning.moves === (work === "ring" ? "opacity" : "transform") && to.LayoutCount - from.LayoutCount <= 1, JSON.stringify(turning));
    }
    if (work === "none") continue;
    await show(page, { v: "m", work });
    const step = await page.evaluate(() => new Set(document.getAnimations().filter((one) => one.animationName?.startsWith("working-")).map((one) => one.startTime)).size);
    check(`${work}: in the window itself all are in step`, step === 1, `${step} starts`);
    // A chat that begins later, and one that stops to ask.
    const row = () => page.evaluate((id) => { const one = document.querySelector(`[data-view="chats"] [data-row="${id}"] .calm-shape`); return { state: one?.dataset.state, ring: !!one?.querySelector(".working")?.getBoundingClientRect().width, starts: new Set(document.getAnimations().filter((all) => all.animationName?.startsWith("working-")).map((all) => all.startTime)).size }; }, later);
    const turn = (state) => page.evaluate(([id, to]) => window.whole.set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state: to } } })), [later, state]);
    const later = await page.evaluate(() => { const s = window.whole.get(); return [...document.querySelectorAll('[data-view="chats"] [data-row]')].map((one) => one.dataset.row).find((id) => s.chats[id]?.state === "idle"); });
    await page.waitForTimeout(700);
    await turn("working");
    await page.waitForTimeout(150);
    const began = await row();
    check(`${work}: one that begins later is in step`, began.ring && began.starts === 1, JSON.stringify(began));
    await turn("needs");
    await page.waitForTimeout(50);
    const asks = await row();
    check(`${work}: the moment it needs you the sign is gone and the hand is there`, asks.state === "needs" && !asks.ring, JSON.stringify(asks));
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.waitForTimeout(100);
    const still = await page.evaluate(() => ({ moving: document.getAnimations().filter((one) => one.playState === "running").length, there: [...document.querySelectorAll('[data-view="chats"] .working')].every((one) => one.getBoundingClientRect().width > 0) }));
    check(`${work}: with reduced motion it is there, and still`, still.moving === 0 && still.there, `${still.moving} moving`);
    await page.emulateMedia({ reducedMotion: "no-preference" });
  }
  // Told apart from idle and from waiting without colour or motion: by what is drawn.
  await show(page, { v: "m" });
  check("idle has no mark", await page.evaluate(() => [...document.querySelectorAll('.calm-shape[data-state="idle"]')].every((one) => getComputedStyle(one).display === "none")));
  await page.locator(".w-unsaved").click();
  await page.waitForTimeout(250);
  // Timed in the page: how long the button's own second holds the answer back is what counts.
  await page.evaluate(() => { globalThis.__told = null; addEventListener("keydown", () => { const start = performance.now(); setTimeout(() => { globalThis.__act = performance.now() - start; }, 1400); const look = () => { if (document.querySelector(".w-saved")) globalThis.__told = performance.now() - start; else setTimeout(look, 5); }; look(); }, { once: true, capture: true }); });
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => globalThis.__told !== null && globalThis.__act);
  const [told, act] = await page.evaluate(() => [globalThis.__told, globalThis.__act]);
  check("a busy button's answer is told as soon as it is known", told - act < 300, `${Math.round(told - act)} ms after the act was done`);
  if (page.troubles.length) check("no error in the console", false, page.troubles[0]);
} finally { await browser.close().catch(() => undefined); }
console.log(wrong ? `${wrong} did not hold` : "all held");
