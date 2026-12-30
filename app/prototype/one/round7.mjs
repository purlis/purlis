// PROTOTYPE (#10909), throwaway. Panes that are no chat: pictures of each, as a tab and in a split, and what must hold.
import { open } from "./look.mjs";
const shots = new URL("../shots/", import.meta.url).pathname;
let bad = 0;
const is = (what, ok, more = "") => { if (!ok) bad += 1; console.log(`${ok ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
for (const kind of ["file", "diff", "note", "persona", "table"]) for (const [how, more] of [["tab", ""], ["split", "&beside=1&panes=1"]]) {
  const theme = { file: "dark", diff: "light", note: "dark", persona: "light", table: "dark" }[kind];
  const { browser, page, errors } = await open({ query: `?opens=${kind}&theme=${theme}${more}` });
  await page.waitForTimeout(500);
  await page.screenshot({ path: `${shots}r7-${kind}-${how}.png` });
  const it = await page.evaluate(() => {
    const pane = document.querySelector(".w-pane[data-page]");
    const chat = document.querySelector(".w-pane:not([data-page])");
    const head = pane?.querySelector(".w-pane-head")?.getBoundingClientRect();
    return pane && { name: (pane.querySelector(".w-pane-name") ?? document.querySelector(".w-tab[data-on] .w-tab-name"))?.textContent, doing: (pane.querySelector(".w-doing") ?? document.querySelector(".w-tab[data-on] .w-tab-doing"))?.textContent, none: !document.querySelector(".w-pane .w-foot"), headHigh: head?.height, sandbox: pane.textContent.includes("No sandbox"), keys: document.activeElement?.closest(".pg") ? `pg ${document.activeElement.className}` : document.activeElement?.className, same: chat ? chat.querySelector(".w-pane-head").offsetHeight === head.height : null };
  });
  is(`${kind}, ${how}: a name over one fact, no foot, and no "No sandbox"`, !!it?.name && !!it.doing && it.none && !it.sandbox, JSON.stringify(it));
  if (how === "split") is(`${kind}, split: its head is as high as the chat's`, it?.same === true);
  is(`${kind}, ${how}: the keyboard is in the page`, /\bpg\b/.test(it?.keys ?? ""));
  is(`${kind}, ${how}: no error`, errors.length === 0, errors.join(" | ").slice(0, 300));
  if (kind === "diff" && how === "tab") {
    const ask = page.locator("[data-discard]");
    const n = await ask.count();
    await page.waitForTimeout(1200);
    const box = await ask.first().boundingBox();
    await page.mouse.click(box.x + 20, box.y + 12); await page.waitForTimeout(120); await page.mouse.click(box.x + 20, box.y + 12); await page.waitForTimeout(300);
    is("a double press discards one change, not the one that came under the pointer", (await ask.count()) === n - 1, `${n} to ${await ask.count()}`);
    await page.locator(".w-pane-head, .w-one-act").getByRole("button", { name: "Undo" }).click(); await page.waitForTimeout(200);
    is("Undo in the head brings it back", (await ask.count()) === n);
  }
  if (kind === "file" && how === "tab") {
    await page.keyboard.press("Meta+Shift+e"); await page.waitForTimeout(400);
    is("Explorer shows the file of the pane in front", await page.evaluate(() => document.querySelector('[data-view="explorer"] [data-selected], [data-view="explorer"] [aria-current="true"]')?.textContent.includes("keep.ts") ?? false));
    await page.screenshot({ path: `${shots}r7-explorer.png` });
  }
  await browser.close();
}
console.log(`${bad} not as it should be`);
process.exit(bad ? 1 : 0);
