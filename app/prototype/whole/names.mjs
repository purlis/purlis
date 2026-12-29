// PROTOTYPE (#10905), throwaway: never merged. How many names in Chats are cut, at four widths,
// and how many letters of each cut name are left.
//   node prototype/whole/names.mjs          DIST=<another build> node prototype/whole/names.mjs
import { launch, openWindow, show } from "../shoot.mjs";

/** The version it runs on: the mix, or `V=d` for round two. */
const V = process.env.V ?? "m";
const browser = await launch("chromium");
let page;
try {
  for (const [width, height] of [[1024, 768], [1280, 800], [1440, 900], [1920, 1080]]) {
    if (page === undefined) page = await openWindow(browser, { v: V }, { width, height });
    else { await page.setViewportSize({ width, height }); await show(page, { v: V }); }
    const got = await page.evaluate(() => {
      const box = document.querySelector('[data-view="chats"] .w-scroll').getBoundingClientRect();
      const rows = [...document.querySelectorAll('[data-view="chats"] [data-row]')].filter((row) => row.getBoundingClientRect().bottom <= box.bottom);
      const range = document.createRange();
      return { side: box.width, rows: rows.map((row) => {
        const label = row.querySelector('[data-part="label"]');
        const text = document.createTreeWalker(label, NodeFilter.SHOW_TEXT).nextNode();
        const right = label.getBoundingClientRect().right;
        const cut = label.scrollWidth > label.clientWidth;
        let left = text.data.length;
        // The dots take about 9 px of the room.
        if (cut) for (left = 0; left < text.data.length; left += 1) { range.setStart(text, left); range.setEnd(text, left + 1); if (range.getBoundingClientRect().right > right - 9) break; }
        return { name: text.data, cut, left };
      }) };
    });
    const cut = got.rows.filter((one) => one.cut);
    const letters = got.rows.reduce((sum, one) => sum + one.left, 0) / got.rows.length;
    console.log(`${width}: column ${got.side}, ${cut.length} of ${got.rows.length} cut, ${letters.toFixed(1)} letters in view on average, least: ${cut.sort((a, b) => a.left - b.left).slice(0, 2).map((one) => `"${one.name.slice(0, one.left)}…" of "${one.name}"`).join(", ")}`);
  }
} finally {
  await browser.close().catch(() => undefined);
}
