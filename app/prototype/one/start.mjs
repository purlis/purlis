// PROTOTYPE (#10909), throwaway: never merged. 157c and 160 M3: the short form, the choice of repo and branch, and one name for the branch.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
mkdirSync("shots/look3", { recursive: true });
let bad = 0; const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more)); };
const theme = process.argv[2] ?? "dark", width = Number(process.argv[3] ?? 1440);
const { browser, page, errors } = await open({ query: `?waiting=0&theme=${theme}`, width, height: width > 1100 ? 900 : 700, scale: 2 }); page.setDefaultTimeout(8000);
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what), shot = (name) => page.screenshot({ path: `shots/look3/${name}-${theme}-${width}.png` });
const form = page.getByRole("dialog", { name: "Start a chat" }), front = () => run(() => { const s = window.whole.get(), tab = s.tabs.find((one) => one.id === s.front?.[`${s.project}/${s.ws}`]) ?? null; const id = document.querySelector(".w-pane[data-front]")?.dataset.pane; return { id, name: s.chats[id]?.name, at: s.chats[id]?.at }; });
const step = async (name, act) => { try { await act(); } catch (error) { bad += 1; console.log("BAD", name, String(error).split("\n")[0]); await shot(`bad-${name.replace(/\W+/g, "-")}`); await page.keyboard.press("Escape"); await wait(300); } };
await step("short", async () => {
  await page.keyboard.press("Meta+n"); await wait(500);
  const high = await run(() => Math.round(document.querySelector('[role="dialog"]').getBoundingClientRect().height)); check(`the form is short: ${high} px`, high < 480, high); await shot("1-start");
  check("nothing that is asked has a second scroll", await run(() => { const body = document.querySelector('[role="dialog"] .dp-body, [role="dialog"] .ds-dialog'); return body.scrollHeight <= body.clientHeight + 1; }));
  await form.getByRole("button", { name: /^More:/ }).click(); await wait(400); await shot("2-more");
  check("a runner with no answer can't be chosen", await form.getByRole("radio", { name: "runner-2" }).isDisabled());
  await form.getByText("Start without the sandbox").first().click(); await wait(200); check("the form says the sandbox comes back", (await form.getByText("After a relaunch or a resume, the sandbox is back.").count()) === 1);
  await form.getByRole("button", { name: /^More:/ }).click(); await wait(300);
  const says = await form.getByRole("button", { name: /^More:/ }).innerText(); check("the closed line says what differs", /More: without the sandbox/.test(says), says); await shot("3-differs");
  await form.getByRole("button", { name: /^More:/ }).click(); await wait(300); await form.getByText("runner-1", { exact: true }).click(); await wait(200);
  check("on a runner the sandbox stays on, and the line says so", await form.getByRole("checkbox", { name: /without the sandbox/ }).isDisabled() && (await form.getByRole("button", { name: /^More:/ }).innerText()) === "More: on runner-1");
  await page.keyboard.press("Escape"); await wait(400); await page.keyboard.press("Meta+n"); await wait(500);
  check("without the sandbox is not carried over", (await form.getByRole("button", { name: /^More:/ }).innerText()) === "More: persona, harness, model, name, where it runs, sandbox");
});
await step("repo and branch", async () => {
  await form.getByRole("button", { name: /^New branch from main, in/ }).click(); await wait(300);
  await form.getByRole("button", { name: /Repo$/ }).click(); await wait(300); await page.getByRole("option", { name: "ledger-service" }).click(); await wait(300);
  await form.getByRole("button", { name: /Branch$/ }).click(); await wait(400); await shot("4-branch"); await page.getByRole("option", { name: "New, from split-invoices" }).click(); await wait(300);
  check("the line says the choice", (await form.getByRole("button", { name: /^New branch from split-invoices, in ledger-service/ }).count()) === 1); await shot("5-chosen");
  await form.getByRole("textbox", { name: "First words" }).fill("Add a dark mode switch"); await wait(1700); await page.keyboard.press("Meta+Enter"); await wait(900);
  const now = await front(); check("it starts there", now.at?.repo === "ledger-service" && now.at?.from === "split-invoices" && now.name === "Add a dark mode switch", now);
});
await step("one name", async () => {
  for (let n = 0; n < 40 && !(await run((id) => window.whole.get().chats[id]?.edited, (await front()).id)); n += 1) await wait(300);
  await page.keyboard.press("Control+Shift+g"); await wait(400); const row = page.locator('[data-view="repos"] [data-row="ledger-service"]'); if (!(await page.locator('[data-row="ledger-service/add-a-dark-mode-switch"]').count())) await row.click(); await wait(400);
  check("Repos has its branch, by its first words", (await page.locator('[data-row="ledger-service/add-a-dark-mode-switch"]').count()) === 1, await run(() => [...document.querySelectorAll('[data-view="repos"] [data-row]')].map((one) => one.dataset.row)));
});
await step("the row in hand", async () => {
  await page.locator('[data-view="repos"] [data-row="parcel-api"]').focus(); await page.keyboard.press("Meta+n"); await wait(500);
  check("the form starts with the repo of the row in hand", (await form.getByRole("button", { name: /in parcel-api/ }).count()) === 1, await form.innerText()); await page.keyboard.press("Escape"); await wait(400);
});
await step("the empty tab", async () => {
  await page.keyboard.press("Meta+t"); await wait(600); const line = page.locator('[data-kind="empty"]'); check("the empty tab has the same choice", (await line.getByRole("button", { name: /^New branch from .*, in/ }).count()) === 1, await line.innerText()); await line.getByRole("button", { name: /^New branch from/ }).click(); await wait(300); await shot("6-empty");
});
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
