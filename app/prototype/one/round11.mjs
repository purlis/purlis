// PROTOTYPE (#10909), throwaway. The things that are no chat, what is not saved, the slot at the lists' foot, the welcome page.
import { open } from "./look.mjs";
const shots = new URL("../shots/", import.meta.url).pathname;
let bad = 0;
const is = (what, ok, more = "") => { if (!ok) bad += 1; console.log(`${ok ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
const { browser, page, errors } = await open({ query: "?panes=1&theme=dark" });
const wait = (ms) => page.waitForTimeout(ms);
const press = async (name) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await wait(100); await page.locator(".one-try").getByRole("button", { name, exact: true }).click(); await wait(600); };
const show = async (kind, key) => { await page.evaluate(([kind, key]) => { window.whole.set({ result: null }); window.one.openPage(kind, key); }, [kind, key]); await wait(400); };
const front = () => page.locator(".w-pane[data-front]");
const act = () => page.locator(".w-one-act, .w-pane[data-front] .w-pane-head");
const head = async () => (await page.evaluate(() => (document.querySelector(".w-pane[data-front] .w-pane-head") ?? document.querySelector(".w-tab[data-on]")).innerText + " " + (document.querySelector(".w-one-act")?.innerText ?? ""))).replaceAll("\n", " | ");
await wait(600);
await press("A file, not saved"); await page.screenshot({ path: shots + "r11-file.png" });
is("a file that is not saved: its head says so, with Save", /Not saved, src\/basket/.test(await head()) && await act().getByRole("button", { name: "Save", exact: true }).count() === 1, await head());
await page.locator(".w-tab[data-on]").click({ button: "middle" }); await wait(400); await page.screenshot({ path: shots + "r11-leave.png" });
is("closing it asks first, and nothing has gone", await page.getByRole("alertdialog").count() === 1 && await page.locator('.w-pane[data-page="file"]').count() === 1);
{ const ground = await page.getByRole("alertdialog").evaluate((el) => { for (let on = el; on; on = on.parentElement) { const { backgroundColor: c, opacity } = getComputedStyle(on); if (c !== "rgba(0, 0, 0, 0)") return `${c} ${opacity}`; } return "none"; }); is("a dialog's ground is solid once it stands", !/rgba|\/ 0|none/.test(ground) && / 1$/.test(ground), ground); }
await page.getByRole("button", { name: "Keep editing" }).click(); await wait(400);
await page.keyboard.press("Meta+s"); await wait(300); is("⌘S saves it", /Saved/.test(await head()), await head());
await press("A file that changed on disk"); is("changed on disk: the act is Compare", /Changed on disk/.test(await head()) && await act().getByRole("button", { name: "Compare" }).count() === 1, await head());
await page.locator(".w-tab[data-on]").click({ button: "middle" }); await wait(400); await page.getByRole("button", { name: /Discard/ }).click(); await wait(200); is("Discard within 1.5 s is not counted", await page.getByRole("alertdialog").count() === 1); await wait(1600); await page.getByRole("button", { name: /Discard/ }).click(); await wait(400); is("discarded: it is gone, and nothing is unsaved", await page.evaluate(() => window.whole.get().unsaved.length === 0) && !(await page.getByRole("alertdialog").count()));
await show("vault", "staging-databases"); is("a vault is read only when asked", /not read yet/.test(await head()) && await front().getByRole("button", { name: "Read staging-databases" }).count() === 1); await page.screenshot({ path: shots + "r11-vault-shut.png" });
await front().getByRole("button", { name: "Read staging-databases" }).click(); await wait(1500); is("read: five names, no value", /5 secrets/.test(await head()) && await front().locator("tbody tr").count() === 5 && !(await front().locator("code").count())); await page.screenshot({ path: shots + "r11-vault.png" });
await page.keyboard.press("Meta+w"); await wait(400);
await show("browser", "Your basket"); is("the browser says who uses it", /is using it/.test(await head()), await head());
await front().locator(".pg-web").click(); await wait(200); is("taken over: the head says so, with Done", /You are driving/.test(await head()) && await act().getByRole("button", { name: "Done" }).count() === 1); await page.screenshot({ path: shots + "r11-browser.png" });
await act().getByRole("button", { name: "Done" }).click(); await wait(200); is("Done gives it back", /is using it/.test(await head())); await page.keyboard.press("Meta+w"); await wait(400);
await press("An agent started by hand in a shell"); await page.evaluate(() => window.whole.set({ result: null })); await wait(100); is("a shell where an agent was started: Open as chat", /by hand/.test(await head()) && await act().getByRole("button", { name: "Open as chat" }).count() === 1 && await front().locator(".xterm").count() === 1); await page.screenshot({ path: shots + "r11-shell.png" });
await page.keyboard.press("Meta+w"); await wait(400);
await show("persona", "steward"); await page.screenshot({ path: shots + "r11-persona.png" }); is("a persona: a bare drawing begins its tab", await page.locator(".w-tab[data-on] .w-page-icon").count() === 1);
await page.keyboard.press("Meta+w"); await wait(300);
// The slot: no row is ever under it, and it is there only while one that waits is out of sight.
await page.setViewportSize({ width: 1280, height: 560 }); await wait(500);
const slot = () => page.evaluate(() => { const view = document.querySelector('[data-view="chats"]'), list = view.querySelector(".w-scroll").getBoundingClientRect(), one = view.querySelector(".n-below"), at = one?.getBoundingClientRect(); const rows = [...view.querySelectorAll("[data-row]")].map((row) => ({ top: row.getBoundingClientRect().top, waits: Number(row.dataset.waits ?? 0) > 0 && !row.dataset.row.startsWith("finished") })); return { slot: !!one, says: one?.innerText.trim(), clear: !one || at.top >= list.bottom - 0.5, hidden: rows.filter((row) => row.waits && row.top > list.bottom - 20).length }; });
let there = 0, wrong = 0;
for (let at = 0; at < 14; at += 1) { await page.locator('[data-view="chats"] .w-scroll').first().evaluate((el, at) => { el.scrollTop = at * 40; }, at); await wait(120); const now = await slot(); there += Number(now.slot); if (!now.clear || now.slot !== (now.hidden > 0)) { wrong += 1; console.log("     ", at, JSON.stringify(now)); } if (at === 0) await page.screenshot({ path: shots + "r11-slot.png" }); }
is("the slot under Chats: covers no row, and is there only for one out of sight", wrong === 0 && there > 0, `${there} of 14 places have it`);
await page.setViewportSize({ width: 1440, height: 900 });
await press("Welcome"); await page.screenshot({ path: shots + "r11-welcome.png" }); is("the welcome page: the tree's line joins three ways", await page.locator(".wi-goes[data-tree] > .wi-go").count() === 3);
await page.evaluate(() => window.whole.set({ way: null })); await wait(300);
await press("Start a chat"); await wait(500); await page.screenshot({ path: shots + "r11-start.png" }); is("Start a chat says whose default the model is", /Claude Code's default/.test(await page.getByRole("dialog").innerText()));
is("no error", errors.length === 0, errors.join(" | ").slice(0, 300));
await browser.close();
console.log(`${bad} not as it should be`);
process.exit(bad ? 1 : 0);
