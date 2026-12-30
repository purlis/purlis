// PROTOTYPE (#10909), throwaway: never merged. The maintainer's four points (136): the glide, no outline in text, one tree, and a
// chat of another workspace from the start. `node one/gliding.mjs [theme]`. The glide is slowed to be seen, by real presses.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const OUT = new URL("../shots/glide/", import.meta.url).pathname; mkdirSync(OUT, { recursive: true });
const theme = process.argv[2] ?? "dark"; let bad = 0;
const check = (says, ok, saw = "") => { if (!ok) bad++; console.log(`${ok ? "ok " : "BAD"} ${says}${saw === "" ? "" : ` (${String(saw).slice(0, 300)})`}`); };
const { browser, page, errors } = await open({ query: `?theme=${theme}`, scale: 2 }); page.setDefaultTimeout(12_000);
const run = (what, ...more) => page.evaluate(what, ...more), wait = (ms) => page.waitForTimeout(ms);
const near = (name, x, y, width, height) => page.screenshot({ path: `${OUT}${name}-${theme}.png`, clip: { x, y, width, height } });
await run(() => {
  window.told = []; window.slow = 0;
  const own = Element.prototype.animate;
  Element.prototype.animate = function (frames, how) {
    window.told.push({ on: this.className?.toString().slice(0, 40) || this.getAttribute("role"), part: how?.pseudoElement ?? "", says: Object.keys(frames[0] ?? {}).join(), ms: how?.duration });
    const made = own.call(this, frames, how); if (window.slow) made.playbackRate = 1 / window.slow; return made;
  };
});
const told = () => run(() => window.told.splice(0));
/** A press, slowed, photographed on the way, and then let go to its end. */
const glides = async (says, press, clip) => {
  await wait(400); await told(); await run(() => { window.slow = 40; });
  await press(); await wait(500); if (clip) await near(`way-${says.replaceAll(" ", "-").toLowerCase()}`, ...clip);
  const on = await run(() => document.querySelectorAll("[data-glides]").length), all = await told();
  await run(() => { window.slow = 0; document.getAnimations().forEach((one) => one.effect?.getTiming().iterations !== Infinity && one.finish()); }); await wait(120);
  const plate = all.filter((one) => /transform/.test(one.says)), fade = all.filter((one) => one.says === "opacity");
  check(`1: ${says} glides, 160 ms, and what it opens fades, 120 ms`, on > 0 && plate.length > 0 && plate.every((one) => one.ms === 160) && fade.length > 0 && fade.every((one) => one.ms === 120), `${plate.length} plates, ${fade.length} fades`);
  check(`1: ${says}: only transform and opacity`, all.every((one) => /^(transform|opacity)$/.test(one.says)), all.map((one) => one.says).join());
  check(`1: ${says}: nothing is left`, await run(() => document.querySelector("[data-glides], [data-gliding]") === null));
};
const ws = (name) => page.locator(".w-ws", { hasText: name }).first(), row = (view, name) => page.locator(`[data-view="${view}"] [data-part="root"]`, { hasText: name }).first();

// 4. From the start.
check("4: the page opens with one under the chat that asked", await run(() => { const row = document.querySelector('[data-view="chats"] [data-row="0:9001"]'); return /Rank results/.test(row?.textContent ?? "") && /in search-rewrite/.test(row.textContent); }));
await near("4-start", 0, 36, 300, 420); await page.screenshot({ path: `${OUT}all-${theme}.png` });

await glides("Workspaces", () => ws("search-rewrite").click(), [140, 0, 520, 40]);
check("4: and in its own workspace, under its heading", await run(() => /for Make the basket/.test(document.querySelector("[data-heading]")?.textContent ?? ""))); await near("4-there", 0, 36, 300, 420);
await ws("checkout-flow").click(); await wait(400);
await glides("Chats", () => row("chats", "Move the search index").click(), [0, 36, 300, 420]);
await glides("Tabs", () => page.locator('.w-tab:not([data-on]) [role="tab"]').first().click(), [290, 36, 700, 60]);
await glides("Whose asks", () => page.locator(".w-seg", { hasText: "Project" }).click(), [1110, 36, 290, 130]);
await glides("Right rail", () => page.locator('[data-view-icon="updates"] button').first().click(), [1110, 36, 330, 260]);
await page.locator('[data-view-icon="asks"] button').first().click(); await wait(300);
await glides("Left rail", () => page.locator('[data-view-icon="explorer"] button').first().click(), [0, 36, 300, 420]);
await row("explorer", "keep.ts").click(); await wait(500);
await glides("Explorer", () => row("explorer", "price.ts").click(), [0, 36, 300, 420]);
await near("3-explorer", 0, 36, 300, 300); await near("3-repos", 0, 560, 300, 290);
// 3. One tree.
const tree = (view) => run((view) => { const rows = [...document.querySelectorAll(`[data-view="${view}"] [data-scope="tree"][data-part="root"]`)].filter((one) => one.getAttribute("aria-level") === "2"); const one = rows[0], turn = getComputedStyle(one, "::after"); return { turns: rows.every((row) => getComputedStyle(row, "::after").content !== "none"), line: turn.borderInlineStartColor, round: turn.borderEndStartRadius, inn: getComputedStyle(one).paddingInlineStart, high: one.offsetHeight }; }, view);
const files = await tree("explorer"), repos = await tree("repos"); await page.locator('[data-view-icon="chats"] button').first().click(); await wait(300); const chats = await tree("chats");
check("3: the three trees have the same corner, grey and indent", chats.turns && files.turns && repos.turns && ["line", "round", "inn"].every((one) => files[one] === chats[one] && repos[one] === chats[one]), JSON.stringify([chats, files, repos]));

// A second press on the way, a held key, and no motion.
await ws("checkout-flow").click(); await wait(300); await run(() => { window.slow = 40; }); await ws("search-rewrite").click(); await wait(300); await ws("mobile-onboarding").click(); await wait(200);
const on = await run(() => ({ now: document.querySelector(".w-ws[aria-current] > span").textContent, gliding: document.querySelectorAll(".w-workspaces [data-glides]").length })); check("1: a second press on the way counts, and one plate goes on", on.now === "mobile-onboarding" && on.gliding === 1, JSON.stringify(on));
await run(() => { window.slow = 0; document.getAnimations().forEach((one) => one.effect?.getTiming().iterations !== Infinity && one.finish()); }); await ws("checkout-flow").click(); await wait(400);
await page.locator('.w-tab[data-on] [role="tab"]').focus(); await told(); await page.keyboard.down("ArrowRight"); for (let n = 0; n < 4; n++) await page.keyboard.down("ArrowRight"); await page.keyboard.up("ArrowRight"); const held = (await told()).filter((one) => one.part && one.says === "transform"); check("1: a held arrow glides once at most, then stands at once", held.length <= 3, held.length);
await page.emulateMedia({ reducedMotion: "reduce" }); await told(); await ws("search-rewrite").click(); await wait(300); await ws("checkout-flow").click(); await wait(300); const none = (await told()).filter((one) => /transform|opacity/.test(one.says)); check("1: none of it with reduced motion", none.length === 0, JSON.stringify(none.slice(0, 2))); await page.emulateMedia({ reducedMotion: "no-preference" });
// Settings.
await page.getByRole("button", { name: "Settings", exact: true }).click(); await wait(900); const pages = page.locator('.sf-side [data-part="root"]'); await glides("Settings", () => pages.filter({ hasText: /^Skills$/ }).first().click(), [48, 36, 520, 420]); await page.keyboard.press("Escape"); await wait(300); if (await page.locator(".sf-side").count()) await page.getByRole("button", { name: "Settings", exact: true }).click(); await wait(300);

// 2. No outline in text.
for (const [kind, key] of [["A file", ".cm-content"], ["Changes", ".pg"], ["A memory", ".pg"], ["A shell", ".n-term, .n-term textarea"]]) {
  await page.reload(); await page.waitForSelector(".w-pane"); await wait(900); // each beside one chat: a third pane is refused
  await row("chats", "Move the search index").click(); await wait(500);
  await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try button").filter({ hasText: new RegExp(`^${kind}$`) }).first().click(); await wait(900);
  const pane = page.locator(".w-pane[data-front]").last(); if (await pane.locator(key).count() === 0) { await page.screenshot({ path: `${OUT}missing-${theme}.png` }); check(`2: ${kind} is there`, false, await run(() => [...document.querySelectorAll(".w-pane")].map((one) => `${one.hasAttribute("data-front")}:${one.textContent.slice(0, 30)}:${one.querySelectorAll(".n-term").length}`).join(" | "))); continue; }
  await pane.locator(key).last().focus(); await page.keyboard.press("Shift"); await wait(150);
  const lines = await pane.evaluate((pane) => [pane, ...pane.querySelectorAll(".pg, .cm-editor, .cm-editor *, .n-term, .n-term *")].filter((one) => { const look = getComputedStyle(one); return look.outlineStyle !== "none" && parseFloat(look.outlineWidth) > 0; }).map((one) => one.className.toString().slice(0, 50)));
  check(`2: ${kind}: no outline while the keyboard is in it`, lines.length === 0, lines.join()); await near(`2-${kind.split(" ").at(-1).toLowerCase()}`, 290, 36, 840, 420);
}
check("no error", errors.length === 0, errors.join());
await browser.close(); console.log(bad ? `${bad} not as it should be` : "PASS");
