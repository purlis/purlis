// PROTOTYPE (#10909), throwaway. A narrower window never makes anything wider, and nothing steps (attack 39, 8 and the left column).
// Run: node one/narrows.mjs
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const bad = [], ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: "?bar=off&theme=dark", width: 1500, height: 900, scale: 1 });
await page.waitForTimeout(900);
const read = () => page.evaluate(() => {
  const wide = (css) => Math.round(document.querySelector(css)?.getBoundingClientRect().width ?? 0);
  const tabs = [...document.querySelectorAll("[role=tablist] [role=tab]")];
  return { left: wide('.w-side[data-side="left"]'), right: wide('.w-side[data-side="right"]'), tabs: tabs.length, more: document.querySelector(".w-rest-hand + span")?.innerText.trim() ?? "" };
});
const all = [];
for (let wide = 1500; wide >= 1040; wide -= 4) { await page.setViewportSize({ width: wide, height: 900 }); await page.evaluate((to) => new Promise((done) => { const look = () => (innerWidth === to ? requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(done))) : requestAnimationFrame(look)); look(); }), wide); all.push({ wide, ...(await read()) }); }
let last = "";
for (const one of all) { const now = `${one.tabs} ${one.more}`; if (now !== last) { console.log("   ", JSON.stringify(one)); last = now; } }
for (const side of ["left", "right"]) {
  const steps = all.slice(1).map((one, n) => [one.wide, all[n][side], one[side]]).filter(([, a, b]) => b > a || (a - b > 9 && b > 0));
  ok(steps.length === 0, `the ${side} column narrows evenly: ${JSON.stringify(steps.slice(0, 5))}`);
}
const turns = all.slice(1).filter((one, n) => /more/.test(one.more) && /^\d+$/.test(all[n].more)).map((one) => one.wide);
ok(turns.length === 0, `"more" goes once and never comes back: ${JSON.stringify(turns)}`);
const grew = all.slice(1).map((one, n) => [one.wide, all[n].tabs, one.tabs]).filter(([, a, b], n) => b > a && (all[n].left > 0) === (all[n + 1].left > 0) && (all[n].right > 0) === (all[n + 1].right > 0)); // A side that folds gives its room.
ok(grew.length === 0, `never a tab more in a narrower window: ${JSON.stringify(grew.slice(0, 5))}`);
ok(errors.length === 0, `errors ${errors.length}`);
await browser.close();
console.log(bad.length ? "FAIL narrows" : "PASS narrows");
