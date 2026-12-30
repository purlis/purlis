// PROTOTYPE (#10909), throwaway: never merged. 149, and every question that became a form on its own page (BETTER, 142).
// `node one/better.mjs [theme] [width height]`
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", width = Number(process.argv[3] ?? 1440), height = Number(process.argv[4] ?? 900);
const { browser, page, errors } = await open({ query: `?theme=${theme}`, width, height, scale: 2 });
page.setDefaultTimeout(8000);
mkdirSync("shots/better", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : String(more).slice(0, 300)); };
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what);
const shot = (name) => page.screenshot({ path: `shots/better/${name}-${theme}-${width}.png` });
const part = async (name, act) => { try { await act(); } catch (error) { check(name, false, error.message.split("\n").slice(0, 4).join(" ")); await shot(`fault-${name.replaceAll(" ", "-")}`); } };
const home = async (row) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try").getByRole("button", { name: "Every modal", exact: true }).click(); await wait(500); await run((row) => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === String(row)).click(), row); await page.getByRole("button", { name: "Show it where it belongs" }).click(); await wait(900); };
const form = (row) => page.locator(`[data-placed="${row}"]`).first();
const says = (row) => form(row).locator("p[role=status]").textContent();
await wait(1200);

await part("a the letter", async () => {
  const is = await run(() => { const own = document.querySelector(".w-project-now > .w-own"), hand = document.querySelector(".w-project-now > .w-elsewhere"), range = document.createRange(); const tile = own.getBoundingClientRect(), b = hand.getBoundingClientRect(), pad = getComputedStyle(own).padding; const clip = [...document.querySelectorAll(".w-project-group, .w-project-icon, .w-rail-in, .w-rail")].filter((one) => one.contains(hand) && getComputedStyle(one).overflow !== "visible" && (one.getBoundingClientRect().right < b.right + 2 || one.getBoundingClientRect().bottom < b.bottom + 2)).map((one) => one.className); return { pad, out: Math.round((b.left + b.width / 2 - tile.right) * 10) / 10, down: Math.round((b.top + b.height / 2 - tile.bottom) * 10) / 10, letter: tile.left + tile.width / 2 + 5, left: b.left - 2, clip }; });
  check("a: the letter is in the middle, the hand half outside the corner, nothing cuts it", is.pad === "0px" && Math.abs(is.out) <= 1.5 && Math.abs(is.down) <= 1.5 && is.letter <= is.left && is.clip.length === 0, JSON.stringify(is));
  await shot("icon");
});
await part("e the asker", async () => {
  const out = await run(async () => { const all = window.whole.get().chats; window.whole.open(Object.values(all).find((one) => /^Rank results/.test(one.name)).id); await new Promise((done) => setTimeout(done, 700)); const one = document.querySelector(".w-space > .w-for-whom"), box = one.parentElement.getBoundingClientRect(), at = one.getBoundingClientRect(); const whole = at.top < box.bottom - 4 && at.left >= box.left - 1; one.focus(); return { whole, takes: document.activeElement === one, seen: getComputedStyle(one).visibility }; });
  check("e: the asker is whole and takes the keyboard, or neither", out.whole === out.takes && out.whole === (out.seen === "visible"), JSON.stringify(out));
});
await part("b c d allowed", async () => {
  await run(() => { const id = Object.values(window.whole.get().chats).find((one) => /basket survive/.test(one.name)).id; window.notices.put({ asks: [], ended: [] }); window.notices.add({ ...window.notices.make("reach", id), until: undefined }); window.whole.showEnd("right", "asks"); window.notices.put({ scope: "project" }); }); await wait(2200);
  await page.locator('[data-view="asks"]').getByRole("button", { name: "Allow for…" }).click(); await wait(1900);
  const rows = await run(() => [...document.querySelectorAll('[role="menuitem"]')].map((one) => [one.textContent, one.getAttribute("aria-label")]));
  check("d: short rows, each with its whole sentence said", JSON.stringify(rows.map(([one]) => one)) === JSON.stringify(["This task and its children", "You, on this machine", "Everyone in this project"]) && rows.every(([, one]) => /^Allow for /.test(one ?? "")), JSON.stringify(rows));
  await shot("allow-for"); await page.getByRole("menuitem", { name: /You, on this machine|Allow for you/ }).click(); await wait(700);
  await home(45);
  const is = await run(() => ({ heads: [...document.querySelectorAll(".sf-group-head h2, .sf-group h2")].map((one) => one.textContent), apart: [...document.querySelectorAll('[data-setting^="allowed:"]')].map((row) => { const button = row.querySelector(".sf-control button").getBoundingClientRect(), box = row.getBoundingClientRect(), name = row.querySelector("h3, label").getBoundingClientRect(); return [Math.round(box.right - button.right), Math.round(Math.abs(name.top + name.height / 2 - button.top - button.height / 2))]; }) }));
  check("b: three groups on one page, and what was just allowed is there", is.heads.length === 3 && is.apart.length === 6, JSON.stringify(is));
  check("c: Revoke at the right edge, on the name's line", is.apart.every(([right, line]) => right <= 24 && line <= 12), JSON.stringify(is.apart)); await shot("allowed");
});
const fill = async (row, name, value) => { await form(row).getByRole("textbox", { name }).first().fill(value); };
const save = async (row, name) => { await form(row).getByRole("button", { name, exact: true }).scrollIntoViewIfNeeded(); await wait(2200); await form(row).getByRole("button", { name, exact: true }).click(); await wait(900); };
await part("65", async () => { await home(65); await fill(65, "What it is for", "A basket that is never lost."); await save(65, "Save vision"); check("65 on the workspace's page", /Saved in workspace/.test(await says(65)), await says(65)); await shot("65"); });
await part("82", async () => { await home(82); check("82 says what is missing", /Fill in Host/.test(await says(82))); await fill(82, "Host", "ghe.example.com"); await fill(82, "Client ID", "Iv1.0123456789abcdef"); await fill(82, "Owner", "acme-platform"); await shot("82"); await save(82, "Use this application"); check("82 pinned, on Accounts", /Pinned/.test(await says(82)), await says(82)); });
await part("98 and 100", async () => { await home(98); await shot("98"); await save(98, "Add pool"); await wait(500); await shot("100"); check("98 the pool stands, on its Profiles tab with two to sign in", await run(() => /harbour/.test(document.querySelector("h1").textContent) && [...document.querySelectorAll("button")].filter((one) => one.textContent === "Sign in").length === 2)); });
await part("119", async () => { await home(119); await page.getByRole("button", { name: "Remove", exact: true }).click(); await wait(200); check("119 removed, with Undo", await run(() => /Removed/.test(document.querySelector('[data-setting="extension:harbour"]').textContent))); await shot("119"); });
await part("94", async () => { await home(94); await page.locator(".hm-typed input").fill("CARD_KEY"); await shot("94"); await page.keyboard.press("Enter"); await wait(400); check("94 typed in its row", await run(() => document.querySelector("[data-secret=CARD_TEST_KEY]").textContent === "CARD_KEY")); });
await part("117", async () => { await home(117); await form(117).getByText("codex", { exact: true }).click(); await save(117, "Save profile"); check("117 on the persona's page", /Saved/.test(await says(117)), await says(117)); await shot("117"); });
await part("134 135", async () => { await home(134); await page.locator(".lp-list").getByText("How chats get them").click(); await wait(400); await fill(134, "Most characters", "many"); check("134 refuses a word", /whole number/.test(await says(134)), await says(134)); await fill(134, "Most characters", "9000"); await save(134, "Change budget"); check("134 changed", /Changed/.test(await says(134)), await says(134)); await form(135).getByText("topic-router", { exact: true }).click(); await save(135, "Change router"); check("135 changed", /Changed/.test(await says(135)), await says(135)); await shot("134"); });
await part("128 129", async () => { const has = () => run(() => document.querySelector(".lp-list").textContent); await home(128); const gone = !/Write release notes/.test(await has()); await page.getByRole("button", { name: "Undo", exact: true }).click(); await wait(400); check("128 Undo brings the skill back", gone && /Write release notes/.test(await has()), await has()); await home(129); const old = /Deprecated/.test(await has()); await page.getByRole("button", { name: "Undo", exact: true }).click(); await wait(400); check("129 the same", old && !/Deprecated/.test(await has()), await has()); });
await part("139 142 23", async () => {
  await home(139); check("139 no Undo where nothing would come back", await page.getByRole("button", { name: "Undo", exact: true }).count() === 0);
  await home(142); await page.locator(".lp-list").getByText("Yesterday").click(); await wait(300); check("142 the versions beside the page", await run(() => /One row less than now/.test(document.querySelector(".lp-page").textContent))); await shot("142");
  await home(23); await run(() => { window.whole.showEnd("right", "asks"); window.notices.put({ scope: "project" }); }); await wait(600); await shot("23"); check("23 an ask with the grant's look and the whole command", await run(() => { const one = [...document.querySelectorAll('[data-view="asks"] [data-ask]')].find((one) => /claude-large/.test(one.textContent)); return one !== undefined && /--model lantern-large/.test(one.textContent) && [...one.querySelectorAll("button")].some((each) => /Approve/.test(each.textContent)); }));
});
check("no error", errors.length === 0, errors.slice(0, 3).join(" | "));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
