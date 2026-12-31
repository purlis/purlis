// PROTOTYPE (#10909), throwaway: never merged. Two walks with a real pointer and real keys. `start`: + and ⌘N open the form, the
// empty tab's line starts a chat (154). `hour`: the first hour, from the welcome to a closed project and back (152).
// `node one/first-hour.mjs start|hour [theme] [w h]`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const [which = "start", theme = "dark", w = "1440", h = "900"] = process.argv.slice(2);
const { browser, page, errors } = await open({ query: `?theme=${theme}&bar=off${which === "hour" ? "&way=welcome" : "&waiting=0"}`, width: Number(w), height: Number(h), scale: 2 });
page.setDefaultTimeout(8000);
mkdirSync("shots/hour", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : more); };
const wait = (ms) => page.waitForTimeout(ms), run = (what, more) => page.evaluate(what, more);
const shot = (name) => page.screenshot({ path: `shots/hour/${name}-${theme}-${w}.png` });
const step = async (says, what) => { try { await what(); } catch (error) { check(says, false, String(error.message).replaceAll("\n", " ").slice(0, 260)); await shot(`fault-${says.replaceAll(" ", "-").slice(0, 24)}`); await page.keyboard.press("Escape"); } };
const front = () => run(() => { const s = window.whole.get(), tab = s.tabs.find((one) => one.id === s.front[`${s.project}/${s.ws[s.project]}`]) ?? s.tabs.at(-1); return tab ? { ...s.chats[tab.focus], wrote: s.wrote[tab.focus]?.says } : null; });
const until = async (what, ms = 12_000) => { for (const at = Date.now(); Date.now() - at < ms; await wait(150)) if (await what()) return true; return false; };
const button = (name) => page.getByRole("button", { name }).first();
const chats = () => run(() => window.whole.get().order.length);
/** What a terminal shows, from its own buffer. */
const screen = () => run(() => document.querySelector('.w-pane .xterm-rows, .xterm-rows')?.textContent ?? "");

if (which === "start") {
  await step("+ in Chats", async () => {
    const n = await chats();
    if (Number(w) < 1200) { await page.keyboard.press("Meta+Shift+c"); await wait(400); }
    await button("Start a chat").click(); await wait(500);
    const form = page.getByRole("dialog", { name: "Start a chat" });
    check("+ in Chats opens the form, and starts nothing", (await form.count()) === 1 && (await chats()) === n);
    check("the keyboard is in its first field", await run(() => document.activeElement?.tagName === "TEXTAREA"));
    await shot("form");
    await page.keyboard.type("Add a dark mode switch"); await wait(1600);
    await page.keyboard.press("Meta+Enter"); await wait(700);
    const now = await front();
    check("⌘Return starts it, named by its first words", (await chats()) === n + 1 && now.name === "Add a dark mode switch" && now.wrote === "Add a dark mode switch", JSON.stringify(now));
    check("it answers, edits and asks", await until(() => run((id) => notices.q().asks.some((one) => one.chat === id), now.id)), await screen());
    check("the chat that asks needs you", (await front()).state === "needs", (await front()).state);
    await shot("asks");
  });
  await step("cmd N", async () => { await page.keyboard.press("Meta+n"); await wait(400); check("⌘N opens the same form", (await page.getByRole("dialog", { name: "Start a chat" }).count()) === 1); check("⌘K under it does nothing", await (async () => { await page.keyboard.press("Meta+k"); await wait(200); return run(() => !window.whole.get().palette); })()); await page.keyboard.press("Escape"); await wait(300); });
  await step("+ in the tabs", async () => {
    const n = await chats();
    await button("New tab").click(); await wait(500);
    check("+ in the tabs opens an empty tab, and starts nothing", (await front()).id.startsWith("page:empty") && (await chats()) === n, JSON.stringify(await front()));
    check("the keyboard is in its line", await run(() => document.activeElement?.closest('[data-kind="empty"]') !== null && document.activeElement.tagName === "INPUT"));
    await page.keyboard.type("Look at the slow start"); await shot("tab");
    await button("More choices…").click(); await wait(500);
    check("More choices opens the form with the words kept", (await page.getByRole("dialog").getByRole("textbox", { name: "First words" }).inputValue()) === "Look at the slow start");
    await shot("more"); await page.keyboard.press("Escape"); await wait(300);
    await page.locator('[data-kind="empty"] input').click(); await page.keyboard.press("Enter"); await wait(600);
    const now = await front();
    check("Return starts a chat in that tab", (await chats()) === n + 1 && now.name === "Look at the slow start", JSON.stringify(now));
    check("no empty tab is left", await run(() => !window.whole.get().tabs.some((one) => JSON.stringify(one.tree).includes("page:empty"))));
  });
} else {
  await step("open", async () => {
    await button(/^Open a folder/).click(); await wait(300); await page.locator(".wi").getByRole("button", { name: /^lantern/ }).click(); await wait(400);
    const says = await run(() => document.querySelector(".wi-step").innerText);
    check("the trust page says it in plain words", /One Claude chat, on your account/.test(says) && /Its own programs come before yours/.test(says) && /Asks for looser rules/.test(says), says);
    check("the trust page opens at its top, on its title", await run(() => document.querySelector(".wi-main").scrollTop === 0 && document.activeElement?.tagName === "H1"));
    await shot("trust"); await page.mouse.move(Number(w) / 2, Number(h) / 2); await page.mouse.wheel(0, 2000); await wait(1800); await button("Open project").click(); await wait(900);
    check("the first chat says where it works", /on a new branch from main. Your folder stays as it is/.test(await run(() => document.querySelector(".w-at-prompt")?.textContent ?? "")));
  });
  await step("first words", async () => {
    await page.locator(".xterm-helper-textarea").first().focus(); await page.keyboard.type("Add a dark mode switch"); await page.keyboard.press("Enter");
    const id = (await front()).id;
    check("it asks for one ordinary thing", await until(() => run((id) => notices.q().asks.some((one) => one.chat === id), id)));
    check("no policy is asked", await run(() => !notices.q().asks.some((one) => one.kind === "loosen")));
    check("the chat takes its first words, the workspace does not", (await front()).name === "Add a dark mode switch" && (await front()).ws === "lantern", JSON.stringify(await front()));
    await wait(2200); await button("Allow once").click(); await wait(400);
    check("it ends", await until(async () => (await front()).state === "ended"), (await front()).state); await shot("answered");
  });
  await step("changes", async () => {
    await button(/^1 file changed/).click(); await wait(500);
    const says = await run(() => document.querySelector(".fw")?.innerText ?? "");
    check("the finished page says what ran and where it is", /src\/theme\.ts/.test(says) && /add-a-dark-mode-switch/.test(says), says.slice(0, 260)); await shot("changes");
    await page.locator(".fw-foot textarea").first().fill("Commit it"); await wait(200); await page.locator(".fw-foot [data-main]").first().click();
    check("the chat commits", await until(async () => (await run(() => Object.values(window.whole.get().chats).some((one) => one.committed)))));
  });
  await step("second chat", async () => {
    await page.keyboard.press("Meta+n"); await wait(1700); await page.keyboard.press("Meta+Enter"); await wait(600);
    check("the second chat says where it works too", /on a new branch from main/.test(await run(() => document.querySelector(".w-at-prompt")?.textContent ?? "")));
    await page.keyboard.type("Half a sentence"); await wait(200);
  });
  await step("workspace", async () => {
    await page.keyboard.press("Meta+k"); await wait(300); await page.keyboard.type("New workspace"); await page.keyboard.press("Enter"); await wait(500);
    await page.keyboard.type("try-out"); await page.keyboard.press("Enter"); await wait(1200);
    check("a new workspace opens nothing by itself", (await page.getByRole("dialog").count()) + (await page.getByRole("alertdialog").count()) === 0); await shot("workspace");
    await page.keyboard.press("Meta+k"); await wait(300); await page.keyboard.type("Go to lantern"); await page.keyboard.press("Enter"); await wait(700);
    check("words that were typed are there again", /Half a sentence/.test(await screen()), await screen());
  });
  await step("log", async () => {
    await run(() => { const s = window.whole.get(); window.whole.set({ right: { ...s.right, top: "updates" }, shut: { ...s.shut, right: false } }); }); await wait(500);
    check("Log opens", await run(() => (document.querySelector('[data-view="updates"]')?.textContent ?? "").length > 5)); await shot("log");
  });
}
check("no error in the console", errors.length === 0, errors.join(" | ").slice(0, 700));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
