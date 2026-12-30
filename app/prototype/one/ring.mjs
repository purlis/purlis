// PROTOTYPE (#10909), throwaway. The working ring against its ground at the lowest point of its breath, in every
// look and place: `node prototype/one/ring.mjs`. WCAG 1.4.11 asks for 3 to 1.
import { open } from "./look.mjs";
let bad = 0;
for (const theme of ["dark", "light", "dark-high-contrast", "light-high-contrast"]) {
  const { browser, page } = await open({ query: `?bar=off&theme=${theme}` });
  const rows = await page.evaluate(() => {
    const pen = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    const rgb = (colour, on = [0, 0, 0]) => { pen.clearRect(0, 0, 1, 1); pen.fillStyle = `rgb(${on.join()})`; pen.fillRect(0, 0, 1, 1); pen.fillStyle = colour; pen.fillRect(0, 0, 1, 1); return [...pen.getImageData(0, 0, 1, 1).data].slice(0, 3); };
    const light = (c) => { const [r, g, b] = c.map((n) => { const s = n / 255; return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
    const ratio = (a, b) => { const [x, y] = [light(a), light(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
    const ground = (el) => { const chain = []; for (let at = el; at; at = at.parentElement) chain.unshift(getComputedStyle(at).backgroundColor); return chain.reduce((on, one) => rgb(one, on), [255, 255, 255]); };
    const frames = [...document.styleSheets].flatMap((one) => [...one.cssRules]).filter((one) => one.name === "working-breathe").flatMap((one) => [...one.cssRules]);
    const low = Math.min(...frames.map((one) => Number(one.style.opacity)));
    const out = {};
    for (const [place, css] of [["list", '[data-view="chats"] .working'], ["tab", ".w-tab .working"], ["head", ".w-pane-head .working"]]) {
      const el = [...document.querySelectorAll(css)].find((one) => one.getBoundingClientRect().width > 0);
      if (!el) continue;
      const on = ground(el.closest(".calm-mark")?.parentElement ?? el.parentElement);
      const ring = rgb(getComputedStyle(el).color);
      const at = (alpha) => ring.map((n, k) => n * alpha + on[k] * (1 - alpha));
      out[place] = [ratio(at(low), on), ratio(at(1), on)].map((n) => n.toFixed(1));
    }
    return { low, out };
  });
  for (const [place, [least, most]] of Object.entries(rows.out)) { if (Number(least) < 3) bad += 1; console.log(`${Number(least) < 3 ? "BAD " : "ok  "} ${theme}, ${place}: ${least} at its lowest (${rows.low}), ${most} at its highest`); }
  await browser.close();
}
console.log(`${bad} under 3 to 1`);
