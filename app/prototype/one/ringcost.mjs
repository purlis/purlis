// PROTOTYPE (#10909), throwaway. What turning rings cost the page: none, 40 and 200 of them in sight, each way of turning
// them, interleaved so that the Mac's load is the same for all. Milliseconds of the main thread in a second.
import { open } from "./look.mjs";
const { browser, page } = await open({ query: "?bar=off&theme=dark" });
const cdp = await page.context().newCDPSession(page);
await cdp.send("Performance.enable");
const busy = async () => { const all = Object.fromEntries((await cdp.send("Performance.getMetrics")).metrics.map((one) => [one.name, one.value])); return { task: all.TaskDuration, style: all.RecalcStyleDuration, layout: all.LayoutDuration, at: all.Timestamp }; };
const lay = (n, way) => page.evaluate(([many, how]) => {
  document.querySelector("#rings")?.remove();
  let css = document.querySelector("#ringcss");
  if (!css) { css = document.createElement("style"); css.id = "ringcss"; document.head.append(css); }
  // The page's own rings are out of the way, so "none" is none.
  css.textContent = ".w-window .working { display: none !important; }" + (how === "svg" ? "#rings i { animation: none; will-change: auto; contain: none } #rings svg { animation: working-turn 1.2s linear infinite; }" : how === "bare" ? "#rings i { will-change: auto; contain: none }" : "");
  const box = document.createElement("div");
  box.id = "rings";
  box.style.cssText = "position:fixed;z-index:99;inset:40px auto auto 60px;display:grid;grid-template-columns:repeat(20,16px);gap:12px;";
  for (let at = 0; at < many; at++) { const one = document.createElement("span"); one.className = "working"; one.style.cssText = "width:12px;height:12px"; one.innerHTML = '<i><svg viewBox="0 0 12 12"><circle cx="6" cy="6" r="4.75"/></svg></i>'; box.append(one); }
  document.body.append(box);
}, [n, way]);
const CASES = [[0, "layer"], [40, "layer"], [200, "layer"], [40, "svg"], [200, "svg"], [200, "bare"]];
const seen = CASES.map(() => []);
for (let round = 0; round < 4; round++) for (const [at, [n, way]] of CASES.entries()) {
  await lay(n, way);
  await page.waitForTimeout(400);
  const a = await busy();
  await page.waitForTimeout(1700);
  const b = await busy();
  seen[at].push([(b.task - a.task) / (b.at - a.at) * 1000, (b.style - a.style) / (b.at - a.at) * 1000]);
}
const mid = (all) => [...all].sort((x, y) => x - y)[Math.floor(all.length / 2)];
for (const [at, [n, way]] of CASES.entries()) console.log(`${String(n).padStart(3)} ${way.padEnd(5)}: ${mid(seen[at].map((one) => one[0])).toFixed(0)} ms a second (${seen[at].map((one) => one[0].toFixed(0)).join(", ")}), of it style ${mid(seen[at].map((one) => one[1])).toFixed(0)}`);
await browser.close();
