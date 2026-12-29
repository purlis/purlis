// PROTOTYPE (#10906), throwaway: never merged. Every mending of round one's score, as a check that fails
// on A and B and passes on C. `node prototype/settings/mend.mjs [a|b|c]`; without one, all three.
import { fileURLToPath, pathToFileURL } from "node:url";
import { launch } from "../shoot.mjs";

const at = pathToFileURL(fileURLToPath(new URL("../dist/settings.html", import.meta.url))).href;
const versions = process.argv[2] ? [process.argv[2]] : ["a", "b", "c"];
const browser = await launch(process.env.BROWSER ?? "chromium");
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
// Set for each version below: long enough on C that a busy machine is no failure.
let patience = 1500;
page.setDefaultNavigationTimeout(20_000);
const troubles = [];
page.on("pageerror", (error) => troubles.push(String(error).slice(0, 300)));
page.on("console", (said) => said.type() === "error" && troubles.push(said.text().slice(0, 300)));
const row = (id) => page.locator(`[data-setting="${id}"]`);
const wait = (ms) => page.waitForTimeout(ms);
const holds = (what, ok) => { if (!ok) throw new Error(what); };
const press = async (where) => { await where.focus(); await page.keyboard.press("Enter"); await wait(300); };
/** Which row the keyboard is in, and on what. */
const stands = () => page.evaluate(() => { const on = document.activeElement; return `${on?.closest("[data-setting]")?.dataset.setting ?? "nowhere"}/${on?.tagName.toLowerCase() ?? ""}`; });
/** Waits for what should come to be, so a slow machine is not taken for a fault. */
const comes = async (what, is) => { const from = Date.now(); while (!(await is())) { if (Date.now() - from > patience) throw new Error(typeof what === "function" ? await what() : what); await wait(50); } };
const inRow = (what, id) => comes(async () => `${what}: the keyboard is at ${await stands()}`, async () => (await stands()).startsWith(`${id}/`));
const state = (what) => page.evaluate((one) => globalThis.settings.now()[one], what);
const asks = () => page.evaluate(() => globalThis.whole.get().asks.filter((one) => one.project === 0).length);
const choose = async (id, option) => { await page.click(`#${id}`); await page.getByRole("option", { name: option, exact: true }).click(); await wait(350); };
const live = "limits-live-per-lineage";

const MENDINGS = [
  ["1 search finds limits, tokens and minutes as rows", "page=project.general", async (v) => {
    for (const word of ["limit", "token", "minutes", "grant", "locked by policy", "registry.example.com"]) {
      await page.fill('.sf-find input', word);
      await wait(120);
      holds(`“${word}” finds no row`, (await page.locator(".sf-page :is(.sf-row, tr[data-grant])").count()) > 0);
    }
  }],
  ["1 a page is found by its name, with its rows", "page=project.general", async () => {
    await page.fill('.sf-find input', "dispatch");
    await wait(150);
    holds("Dispatch's limits", (await row(live).count()) === 1);
    holds("in the list", (await page.locator(".sf-pages").innerText()).includes("Dispatch"));
  }],
  ["1 never less than today's, over 40 words", "page=project.general&v2", async (v) => {
    // Counted on the page itself, in any version.
    for (const word of ["limit", "token", "theme", "pool"]) {
      await page.fill(".sf-find input", word);
      await wait(120);
      const mine = await page.locator(".sf-page :is(.sf-row, tr[data-grant])").count();
      const today = await page.evaluate((one) => globalThis.settings.todayFinds(one), word);
      holds(`“${word}”: ${mine} rows here, ${today} today`, mine >= today);
    }
    const less = await page.evaluate(() => ["limit", "token", "minutes", "sandbox", "host", "pool", "memory", "cpu", "profile", "persona", "theme", "font", "colour", "phone", "browser", "account", "vault", "forge", "git", "branch", "save", "skill", "report", "chat", "dispatch", "grant", "network", "terminal", "certificate", "update", "version", "workspace", "editor", "motion", "contrast", "preview", "extension", "price", "runner", "policy"]
      .map((word) => [word, globalThis.settings.finds(word), globalThis.settings.todayFinds(word), globalThis.settings.missing(word)]).filter(([, mine, today, missing]) => mine < today || missing.length > 0));
    holds(JSON.stringify(less), less.length === 0);
  }],
  ["2 after Undo the keyboard is on the row's control", "page=project.general", async () => {
    await row("reports").locator("label").first().click();
    await wait(250);
    await press(row("reports").getByRole("button", { name: /^Undo/ }));
    await inRow("Undo", "reports");
  }],
  ["2 after Reset too", "page=project.general", async () => {
    await press(row("persona").getByRole("button", { name: /^Changed\. Reset/ }));
    await inRow("Reset", "persona");
  }],
  ["2 after Allow and Not now too", "page=project.sandbox", async () => {
    await press(row("expects").getByRole("button", { name: "Not now" }));
    await inRow("Not now", "expects");
    await press(row("expects").getByRole("button", { name: "Allow on this machine" }));
    await inRow("Allow", "expects");
  }],
  ["2 after Add too: a host's, a grant's, and Accept", "page=project.sandbox", async () => {
    await page.getByRole("textbox", { name: "A host to add" }).fill("mirror.example.com");
    await press(row("hosts").getByRole("button", { name: "Add", exact: true }));
    await inRow("Add", "hosts");
    await page.evaluate(() => globalThis.settings.put({ page: "project.dispatch" }));
    await wait(100);
    await press(page.getByRole("button", { name: "Accept steward to devops" }));
    holds(`Accept: ${await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))}`, (await page.evaluate(() => document.activeElement?.closest("tr")?.textContent))?.includes("devops"));
    await press(page.getByRole("button", { name: "Add a grant…" }));
    await choose("grant-to-control", "analyst");
    await press(page.getByRole("button", { name: "Add grant", exact: true }));
    await comes("Add grant: the keyboard is lost", async () => (await page.evaluate(() => document.activeElement?.textContent)) === "Add a grant…");
  }],
  ["3 in force for the project, a workspace, a persona and an open chat, with whose", "page=project.dispatch", async () => {
    holds("said for whom", (await row("limits-for").innerText()).includes("Project"));
    await choose("sf-limits-for-control", "checkout-flow");
    holds("4 in checkout-flow", (await row("limits-running-per-chat@workspace:checkout-flow").locator("input").inputValue()) === "4");
    await choose("sf-limits-for-control", "builder");
    holds("3 as builder", (await row("limits-may-run-at-once@persona:builder").locator("input").inputValue()) === "3");
    const chat = await page.evaluate(() => Object.values(globalThis.whole.get().chats).find((one) => one.project === 0 && one.ws === "checkout-flow" && one.who !== "builder" && (one.state === "working" || one.state === "needs")).id);
    await page.evaluate((id) => globalThis.settings.put({ view: `chat:${id}` }), chat);
    await wait(150);
    for (const [id, says] of [["limits-running-per-chat", "4, from checkout-flow"], [live, "12, yours"], ["limits-minutes-per-task", "60, policy"], ["limits-depth", "3, default"]])
      holds(`${says}: ${await row(id).innerText()}`, (await row(id).innerText()).includes(says));
    holds("may run at once says whom it follows", /persona dispatched to/.test(await row("limits-may-run-at-once").innerText()) && (await row("limits-may-run-at-once@to:builder").innerText()).includes("3, from builder"));
  }],
  ["4 each number has its own Changed, Undo and refusal", "page=project.dispatch", async () => {
    const mine = row("limits-running-per-chat@workspace:checkout-flow");
    const box = mine.locator("input");
    await box.fill("many");
    await box.press("Enter");
    await wait(250);
    holds("refused at its own line", (await mine.locator(".sf-why").count()) === 1 && (await page.locator(".sf-why").count()) === 1);
    await box.fill("5");
    await box.press("Enter");
    await wait(250);
    await press(mine.getByRole("button", { name: /^Undo/ }));
    holds("undone", (await box.inputValue()) === "4");
    await mine.getByRole("button", { name: /^Changed\. Reset to 8/ }).waitFor();
  }],
  ["5 an Allow is taken back at its row, and does not come back to the hand", "page=project.sandbox", async () => {
    for (const [id, allow] of [["expects", "Allow on this machine"], ["devops", "Allow again"]]) {
      await press(row(id).getByRole("button", { name: allow }));
      const had = await asks();
      await press(row(id).getByRole("button", { name: /^Take back/ }));
      await inRow("Take back", id);
      holds("may be allowed again", (await row(id).getByRole("button", { name: allow }).count()) === 1);
      holds("the hand", (await asks()) === had);
    }
  }],
  ["6 a refused value keeps its edge and marks its page", "page=project.general", async () => {
    const box = row("version").locator("input");
    await box.fill("1.2");
    await box.press("Enter");
    await wait(250);
    await page.locator("#sf-persona-control").focus();
    const edge = await page.evaluate(() => { const probe = document.createElement("i"); probe.style.color = "var(--danger-base)"; document.querySelector(".sf-settings").append(probe); const red = getComputedStyle(probe).color; probe.remove(); return [getComputedStyle(document.querySelector('[data-setting="version"] [data-scope="text-input"][data-part="root"]')).borderColor, red]; });
    holds(`its edge at rest: ${edge}`, edge[0] === edge[1]);
    await page.locator(".sf-pages").getByRole("row", { name: /Dispatch/ }).click();
    await wait(200);
    holds("its page is marked", (await page.locator('.sf-pages [role="row"]', { hasText: "General" }).innerText()).includes("Not saved"));
    await page.locator(".sf-pages").getByRole("row", { name: /General/ }).click();
    await wait(200);
    holds("still there", (await row("version").locator("input").inputValue()) === "1.2" && (await row("version").locator(".sf-why").count()) === 1);
  }],
  ["7 in high contrast what is set differs by more than grey", "page=project.dispatch&theme=dark-high-contrast", async () => {
    const weight = (id) => page.evaluate((one) => getComputedStyle(document.querySelector(`[data-setting="${one}"] input`)).fontWeight, id);
    holds("rows of limits", (await row("limits-depth").count()) === 1);
    holds("weight", Number(await weight("limits-running-per-chat")) >= 600 && Number(await weight("limits-depth")) < 600);
    holds("a word", (await row("limits-depth").innerText()).includes("default") && (await row("limits-running-per-chat").innerText()).includes("Changed"));
  }],
  ["8 a persona's changed hosts are in the hand, and go from it when answered", "page=project.sandbox", async () => {
    const had = await asks();
    holds("in the hand", await page.evaluate(() => globalThis.whole.get().asks.some((one) => /devops's hosts/.test(one.asks))));
    await press(row("devops").getByRole("button", { name: "Allow again" }));
    holds("one less", (await asks()) === had - 1);
  }],
  ["9 a policy's ceiling shows before a refusal; a held control takes the keyboard and says why", "page=project.dispatch", async () => {
    holds("At most 20", (await row(live).innerText()).includes("At most 20"));
    await page.evaluate(() => globalThis.settings.put({ page: "project.sandbox" }));
    await wait(100);
    const held = row("certificates").locator('input[role="switch"], [role="switch"]').first();
    await held.focus();
    await inRow("the held switch", "certificates");
    const why = await held.evaluate((one) => (one.getAttribute("aria-describedby") ?? "").split(" ").map((id) => document.getElementById(id)?.textContent).join(" "));
    holds(`described by why: ${why}`, why.includes("Locked by policy"));
    const was = await held.isChecked();
    await page.keyboard.press("Space");
    await wait(150);
    holds("held", (await held.isChecked()) === was);
    holds("said", (await page.locator(".sf-heard[role=status]").innerText()).includes("Locked by policy"));
  }],
  ["10 Reset names its result", "page=project.general", async () => {
    const back = row("persona").getByRole("button", { name: /^Changed\. Reset to Not set/ });
    await back.hover();
    await wait(200);
    holds("on it", (await back.innerText()).includes("Reset to Not set"));
    await row("persona").hover();
    await row("persona").getByRole("button", { name: /^More for/ }).click();
    holds("in its menu", (await page.getByRole("menuitem", { name: "Reset to Not set" }).count()) === 1);
  }],
  ["11 Only what is set here is a filter that is pressed; no view of the rail is lit", "page=project.general", async () => {
    holds("the rail", (await page.locator(".w-joined .w-view-icon[data-on], .w-joined .w-view-icon [aria-pressed=true]").count()) === 0);
    const filter = page.getByRole("button", { name: "Only what is set here" });
    holds("its mark", (await filter.locator("svg").count()) === 1);
    const look = () => filter.evaluate((one) => { const s = getComputedStyle(one); return `${s.backgroundColor} ${s.boxShadow}`; });
    const rest = await look();
    await filter.click();
    await page.mouse.move(700, 850);
    await wait(250);
    holds("pressed", (await filter.getAttribute("aria-pressed")) === "true" && (await look()) !== rest);
    holds("limits among them", (await row("limits-running-per-chat").count()) === 1);
  }],
  ["12 Not saved and Doctor in the window are not red", "page=project.general", async () => {
    const red = await page.evaluate(() => { const probe = document.createElement("i"); probe.style.color = "var(--state-failed)"; document.querySelector(".w-status").append(probe); const its = getComputedStyle(probe).color; probe.remove(); return [".w-unsaved .calm-shape", ".w-doctor > svg"].filter((one) => getComputedStyle(document.querySelector(one)).color === its); });
    holds(`red: ${red}`, red.length === 0);
  }],
];
let wrong = 0;
for (const v of versions) for (const [name, query, run] of MENDINGS) {
  patience = v === "c" ? 8000 : 1500;
  page.setDefaultTimeout(patience);
  await page.goto(`${at}?bar=off&v=${v}&${query}`);
  await page.waitForSelector(".sf-page h1", { timeout: 20_000 });
  let why = null;
  try { await run(v); } catch (error) { why = String(error).split("\n").slice(0, 2).join(" | ").slice(0, 260); }
  const right = v === "c" ? why === null : why !== null;
  if (!right) wrong++;
  console.log(`${right ? "ok " : "BAD"} ${v} ${why === null ? "holds" : "does not hold"}: ${name}${why === null ? "" : ` (${why.replace(/^Error: /, "")})`}`);
}
if (troubles.length) console.log("errors on the page:", [...new Set(troubles)]);
console.log(wrong === 0 && troubles.length === 0 ? "as it should be: C holds all, round one none" : `${wrong} not as it should be`);
await browser.close().catch(() => undefined);
process.exit(wrong || troubles.length ? 1 : 0);
