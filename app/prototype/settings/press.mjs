// PROTOTYPE (#10906), throwaway: never merged. Presses through Settings and says what did not answer.
//   node prototype/settings/press.mjs [a|b|c]
import { fileURLToPath, pathToFileURL } from "node:url";
import { launch } from "../shoot.mjs";

const at = pathToFileURL(process.env.DIST ? `${process.env.DIST}/one.html` : fileURLToPath(new URL("../dist/one.html", import.meta.url))).href;
const versions = process.argv[2] ? [process.argv[2]] : ["a", "b", "c"];
const browser = await launch(process.env.BROWSER ?? "chromium");
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
page.setDefaultTimeout(4000);
const troubles = [];
page.on("pageerror", (error) => troubles.push(String(error).slice(0, 300)));
page.on("console", (said) => said.type() === "error" && troubles.push(said.text().slice(0, 300)));
let failed = 0;
const row = (id) => page.locator(`[data-setting="${id}"]`);
const wait = (ms) => page.waitForTimeout(ms);
const asksLeft = () => page.evaluate(() => globalThis.notices.q().asks.filter((one) => one.project === 0).length);
/** Its ask, out of its closed row. */
const toExpects = async () => {
  await page.evaluate(() => globalThis.notices.put({ scope: "project" }));
  await wait(200);
  const row = page.locator('[data-view="asks"] button[data-ask^="expects"]');
  if (await row.count()) { await row.click(); await page.mouse.move(5, 5); await wait(300); }
};
const holds = (what, ok) => { if (!ok) throw new Error(what); };
async function check(v, name, query, run) {
  await page.goto(`${at}?bar=off&v=${v}&${query}`, { timeout: 30_000 });
  await page.waitForSelector(".sf-page h1");
  try {
    await run();
    console.log("ok  ", v, name);
  } catch (error) {
    failed++;
    console.log("FAIL", v, name, String(error).split("\n").slice(0, 3).join(" | "));
  }
}
/** Round two alone: its pools, its limits at 700, and a walk by Tab. */
async function two() {
  const v = "c";
  const pools = "page=you.machine.pools";
  const at = () => page.evaluate(() => { const on = document.activeElement; return `${on?.closest("[data-setting]")?.dataset.setting ?? ""}|${on?.getAttribute("aria-label") ?? on?.textContent ?? ""}`; });
  await check(v, "pools: the list and the tabs by keyboard", pools, async () => {
    await page.locator('.r2-pools [role="row"]').first().focus();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await wait(200);
    holds("workbench", (await page.locator(".sf-page h1").innerText()) === "workbench");
    await page.getByRole("tab", { name: "Overview" }).focus();
    await page.keyboard.press("ArrowRight");
    await wait(200);
    holds("Settings", (await page.getByRole("tab", { name: "Settings" }).getAttribute("aria-selected")) === "true" && (await row("pool:workbench:price").count()) === 1);
  });
  await check(v, "pools: a runner's limit waits for the runner, and Replace asks first", `${pools}&tab=limits`, async () => {
    const box = row("pool:build-box:processes").locator("input");
    await box.fill("9");
    await box.press("Enter");
    await wait(250);
    holds("refused in its row", (await row("pool:build-box:processes").locator(".sf-why").innerText()).includes("64 to"));
    holds("said in the list", (await page.locator('.r2-pools [role="row"]').first().innerText()).includes("not saved"));
    await box.fill("2048");
    await box.press("Enter");
    await wait(250);
    holds("waits", (await row("pool:build-box:replace").innerText()).includes("Processes 2,048"));
    await row("pool:build-box:replace").getByRole("button").focus();
    await page.keyboard.press("Enter");
    await wait(200);
    await page.getByRole("alertdialog").getByRole("button", { name: "Replace the runner" }).click();
    await wait(1600);
    holds("replaced", (await row("pool:build-box:replace").count()) === 0);
    holds(`the keyboard: ${await at()}`, (await at()).startsWith("pool:build-box:"));
  });
  await check(v, "pools: a sign-in under its row, by keyboard", `${pools}&tab=profiles`, async () => {
    await row("pool:build-box:profile-evenings").getByRole("button", { name: /^Sign in/ }).focus();
    await page.keyboard.press("Enter");
    await wait(300);
    holds(`on Open the page: ${await at()}`, (await at()).endsWith("Open the page"));
    await page.keyboard.press("Enter");
    await wait(2900);
    holds("signed in", (await row("pool:build-box:profile-evenings").innerText()).includes("Signed in"));
    holds(`the keyboard: ${await at()}`, (await at()).startsWith("pool:build-box:profile-evenings"));
  });
  await check(v, "pools: saying others sign in forgets logins, and says so before", `${pools}&tab=settings`, async () => {
    await row("pool:build-box:who").getByText("Others might").click();
    holds("said", (await row("pool:build-box:who").innerText()).includes("forgets the logins you allowed"));
    await row("pool:build-box:who").getByRole("button", { name: "Put back" }).click();
    await wait(150);
    holds("back", await row("pool:build-box:who").locator('input[value="mine"]').isChecked());
  });
  await check(v, "pools: Remove asks, and the keyboard goes to a pool that is left", `${pools}&tab=settings`, async () => {
    await row("pool:build-box:remove").getByRole("button").focus();
    await page.keyboard.press("Enter");
    await wait(200);
    await page.getByRole("alertdialog").getByRole("button", { name: "Remove pool" }).click();
    await wait(700);
    holds("gone", (await page.locator('.r2-pools [role="row"]').count()) === 2);
    holds(`the keyboard: ${await at()}`, /workbench/.test(await at()));
  });
  for (const [name, query] of [["general", "page=project.general"], ["dispatch", "page=project.dispatch"], ["sandbox", "page=project.sandbox"], ["pool settings", `${pools}&tab=settings`], ["pool limits", `${pools}&tab=limits`]])
    await check(v, `Tab goes through ${name}: each stop seen, ringed, under no head, and none twice`, query, async () => {
      await page.locator(".sf-page h1").focus();
      const seen = [];
      const bad = [];
      for (let n = 0; n < 120; n++) {
        await page.keyboard.press("Tab");
        const on = await page.evaluate(() => {
          const e = document.activeElement;
          if (!e?.closest(".sf-page")) return null;
          e.dataset.stop ??= String(document.querySelectorAll("[data-stop]").length);
          // What is drawn for it: a switch, a box and a choice have their ring round their own part.
          const shown = e.matches("input") ? e.closest("label, [data-part=root]") ?? e : e;
          const r = shown.getBoundingClientRect();
          const scroll = document.querySelector(".sf-scroll").getBoundingClientRect();
          const head = e.closest(".r2-head, [data-part=list]") ? scroll.top : Math.max(document.querySelector(".r2-head").getBoundingClientRect().bottom, document.querySelector(".r2-main [data-part=list]")?.getBoundingClientRect().bottom ?? 0);
          const ring = [shown, ...shown.querySelectorAll("*")].some((one) => { const s = getComputedStyle(one); return s.outlineStyle !== "none" && parseFloat(s.outlineWidth) >= 1.5 && s.outlineColor !== "rgba(0, 0, 0, 0)"; }) || getComputedStyle(shown).boxShadow !== "none";
          return { stop: e.dataset.stop, name: e.getAttribute("aria-label") ?? e.getAttribute("aria-labelledby") ?? e.textContent, hidden: r.width === 0 || r.top < head - 1 || r.bottom > scroll.bottom + 1, ring };
        });
        if (on === null) break;
        if (seen.includes(on.stop)) { bad.push(`${on.name}: twice`); break; }
        seen.push(on.stop);
        if (on.hidden) bad.push(`${on.name}: not seen`);
        if (!on.ring) bad.push(`${on.name}: no ring`);
      }
      holds(`${seen.length} stops, ${bad.join("; ")}`, seen.length > 5 && bad.length === 0);
    });
  await page.setViewportSize({ width: 700, height: 900 });
  await check(v, "pools at 700: the list first, a pool as a page, and back to its line", pools, async () => {
    holds("the list", (await page.locator(".sf-page h1").innerText()) === "Pools");
    await page.locator('.r2-pools [role="row"]').nth(1).focus();
    await page.keyboard.press("Enter");
    await wait(250);
    holds("the pool", (await page.locator(".sf-page h1").innerText()) === "workbench");
    await page.getByRole("button", { name: "All pools" }).focus();
    await page.keyboard.press("Enter");
    await wait(300);
    holds(`back: ${await at()}`, /workbench/.test(await at()));
  });
  await check(v, "at 700 the list of pages lies over the page, its head included", "page=project.general", async () => {
    await page.locator(".sf-list-button button").click();
    await wait(300);
    const over = await page.evaluate(() => [...document.querySelectorAll(".sf-side :is(input, button, [role=row])")].filter((e) => e.checkVisibility()).filter((e) => { const r = e.getBoundingClientRect(); return !e.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)) && !document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)?.closest(".sf-side"); }).map((e) => e.getAttribute("aria-label") ?? e.textContent));
    holds(`covered: ${over}`, over.length === 0);
    await page.keyboard.press("Escape");
    await wait(250);
    holds("away, and Settings still open", (await page.locator(".sf-settings[data-list]").count()) === 0 && (await page.locator(".sf-settings").count()) === 1);
  });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await check(v, "with less motion asked for, nothing in it moves", "page=project.general", async () => {
    await page.locator(".sf-list-button button").click();
    await row("reports").evaluate((one) => one.querySelector('input[role="switch"], [role="switch"]').click());
    const moving = await page.evaluate(async () => { const seen = new Set(); for (let n = 0; n < 20; n++) { await new Promise(requestAnimationFrame); for (const one of document.getAnimations()) if (one.effect.target?.closest(".sf-settings") && one.effect.getComputedTiming().duration > 1 && !one.effect.target.closest(".calm-shape")) seen.add(`${one.animationName ?? one.transitionProperty} on ${one.effect.target.className || one.effect.target.dataset.part}`); } return [...seen]; });
    holds(moving.join("; "), moving.every((one) => /color|opacity|shadow/.test(one)));
  });
  await page.emulateMedia({ reducedMotion: "no-preference" });
  for (const tab of ["overview", "settings", "limits", "profiles", "older"])
    await check(v, `nothing is wider than the page at 700: a pool's ${tab}`, `${pools}&pool=build-box&tab=${tab}`, async () => {
      const over = await page.evaluate(() => { const s = document.querySelector(".sf-scroll"); const out = [...document.querySelectorAll(".sf-rows *")].filter((e) => e.checkVisibility() && e.getBoundingClientRect().right > e.closest(".sf-rows").getBoundingClientRect().right + 1).map((e) => e.textContent.slice(0, 30)); return [s.scrollWidth - s.clientWidth, ...out]; });
      holds(JSON.stringify(over), over[0] <= 0 && over.length === 1);
    });
  await page.setViewportSize({ width: 1440, height: 900 });
}
for (const v of versions) {
  await check(v, "a press on its name goes to its select, keys open and pick, Undo takes it back", "page=project.general", async () => {
    await page.click("#sf-workspace");
    holds("on it", (await page.evaluate(() => document.activeElement.id)) === "sf-workspace-control");
    await page.keyboard.press("Enter");
    await page.waitForSelector('[role="listbox"]');
    await wait(250);
    await page.keyboard.press("ArrowDown");
    // Held as a person holds it.
    await page.keyboard.press("Enter", { delay: 90 });
    await wait(300);
    holds("the list gone, and not open again", (await page.locator('[role="listbox"]').count()) === 0);
    holds("picked", (await row("workspace").innerText()).includes("checkout-flow"));
    await row("workspace").getByRole("button", { name: /Undo/ }).click();
    holds("undone", (await row("workspace").innerText()).includes("Not set"));
  });
  await check(v, "Changed is the way back, by keyboard too", "page=project.general", async () => {
    await row("persona").getByRole("button", { name: /^Changed\. Reset/ }).focus();
    await page.keyboard.press("Enter");
    await wait(250);
    holds("reset", (await row("persona").innerText()).includes("Not set"));
  });
  await check(v, "a refused value is kept, said, tied to its field; Esc puts the saved one back", "page=project.general", async () => {
    const box = row("version").locator("input");
    await box.fill("1.2");
    await box.press("Enter");
    await wait(300);
    holds("kept", (await box.inputValue()) === "1.2");
    holds("invalid", (await box.getAttribute("aria-invalid")) === "true");
    const ids = (await box.getAttribute("aria-describedby")).split(" ");
    holds("tied", ids.includes("sf-version-why") && (await page.locator("#sf-version-why").innerText()).includes("three numbers"));
    await box.press("Escape");
    holds("back", (await box.inputValue()) === "" && (await page.locator("#sf-version-why").count()) === 0);
    holds("still open", (await page.locator(".sf-settings").count()) === 1);
    await box.fill("1.2.3");
    await box.press("Enter");
    await wait(300);
    holds("taken", (await page.evaluate(() => globalThis.settings.now().set.version)) === "1.2.3");
  });
  await check(v, "a slow save says so after 150 ms, and no sooner", "page=project.general&speed=slow", async () => {
    const seen = await page.evaluate(async () => {
      const at = document.querySelector('[data-setting="reports"]');
      const said = [];
      // The clock starts before the press: the press itself draws, and that takes time too.
      const from = performance.now();
      at.querySelector('input[role="switch"], [role="switch"]').click();
      while (performance.now() - from < 1900) {
        await new Promise(requestAnimationFrame);
        const now = at.querySelector(".sf-after").innerText.trim();
        if (said.at(-1)?.[0] !== now) said.push([now, Math.round(performance.now() - from)]);
      }
      return said;
    });
    const saving = seen.find(([word]) => word === "Saving");
    holds(`Saving, then Undo: ${JSON.stringify(seen)}`, saving && saving[1] >= 140 && saving[1] < 600 && seen.at(-1)[0] === "Undo");
  });
  await check(v, "a refused save puts the control back and Try again takes it", "page=project.general&speed=refused", async () => {
    await row("reports").locator("label").first().click();
    // At work for a second at least, then refused.
    await wait(1500);
    const on = () => row("reports").locator('input[role="switch"], [role="switch"]').first().isChecked();
    holds("back on", await on());
    await row("reports").getByRole("button", { name: "Try again" }).click();
    await wait(1500);
    holds("taken", !(await on()));
  });
  await check(v, "policy holds its switch, and says who", "page=project.sandbox", async () => {
    // Round two's takes the keyboard, to say why: `mend.mjs` holds that it does not turn.
    if (v !== "c") holds("off limits", await row("certificates").locator('input[role="switch"], [role="switch"]').first().isDisabled());
    holds("who", (await row("certificates").innerText()).includes("platform team"));
  });
  await check(v, "a view of the rail puts Settings away and stays open", "page=project.general", async () => {
    // The view open under Settings: round two lights none while it is covered.
    await page.locator(v === "c" ? ".w-joined .w-view-icon" : ".w-joined .w-view-icon[data-on]").first().click();
    await wait(300);
    holds("Settings away", (await page.locator(".sf-settings").count()) === 0);
    holds("the view open", (await page.locator(".w-view-icon[data-lit=open]").count()) > 0);
  });
  await check(v, "the hand puts Settings away and opens the ask; its button opens the row", "page=project.general", async () => {
    const had = await asksLeft();
    await page.click(".w-hand");
    await wait(300);
    holds("Settings gone", (await page.locator(".sf-settings").count()) === 0);
    await toExpects();
    await page.locator('[data-view="asks"] article[data-ask^="expects"]').getByRole("button", { name: "Show in Settings" }).click();
    await wait(400);
    holds("keyboard on Allow", (await page.evaluate(() => document.activeElement?.closest("[data-setting]")?.dataset.setting)) === "expects");
    await page.keyboard.press("Enter");
    await wait(1500);
    holds("the hand counts one less", (await asksLeft()) === had - 1);
    if (v === "c") { await row("devops").getByRole("button", { name: "Allow again" }).click(); await wait(1500); holds("both gone from the hand", (await asksLeft()) === had - 2); }
    holds("no mark in the list", (await page.locator(".sf-pages .calm-shape").count()) === 0);
  });
  await check(v, "allowed from Asks, its row says so", "page=project.sandbox", async () => {
    await page.keyboard.press("Meta+Shift+I");
    await wait(300);
    await toExpects();
    await page.locator('[data-view="asks"] article[data-ask^="expects"]').getByRole("button", { name: "Read them" }).click();
    await wait(400);
    holds("both are named", (await page.locator('[data-view="asks"] article[data-ask^="expects"] .n-rules > div').count()) === 2);
    // Its yes stands where Read them was: a second press there is not counted for 2.5 s, one after reading is.
    await page.locator('[data-view="asks"] article[data-ask^="expects"]').getByRole("button", { name: "Allow both" }).click();
    await wait(300);
    holds("a second press at once is not counted", (await page.evaluate(() => globalThis.settings.now().expects)) !== "allowed");
    await wait(2500);
    await page.locator('[data-view="asks"] article[data-ask^="expects"]').getByRole("button", { name: "Allow both" }).click();
    await wait(1600);
    await page.keyboard.press("Meta+,");
    await row("expects").getByText("Allowed on this machine").waitFor({ timeout: 3000 });
  });
  await check(v, "Command F finds, Esc clears, Esc again leaves", "page=project.general", async () => {
    await page.keyboard.press("Meta+f");
    await wait(100);
    await page.keyboard.type("terminal");
    await wait(150);
    holds("found", (await row("terminals").count()) === 1);
    await page.keyboard.press("Escape");
    await wait(100);
    holds("cleared", (await row("workspace").count()) === 1);
    await page.keyboard.press("Escape");
    await wait(100);
    holds("left", (await page.locator(".sf-settings").count()) === 0);
  });
  await check(v, "a limit past the policy's is refused in its own cell", `page=project.dispatch`, async () => {
    const box = page.getByRole("textbox", { name: "Live per lineage, Project" });
    await box.fill("30");
    await box.press("Enter");
    await wait(250);
    holds("said", (await page.locator(".sf-why").innerText()).includes("at most 20"));
    await box.fill("12");
    await box.press("Enter");
    await wait(250);
    holds("taken", (await page.locator(".sf-why").count()) === 0 && (await box.inputValue()) === "12");
  });
  await check(v, "a grant is accepted, taken back, and added by its button", "page=project.dispatch", async () => {
    await page.getByRole("button", { name: "Accept steward to devops" }).click();
    await wait(200);
    await page.getByRole("button", { name: "Take back builder to analyst" }).click();
    await wait(200);
    holds("taken back", (await page.getByRole("button", { name: "Take back builder to analyst" }).count()) === 0);
    await page.getByRole("button", { name: "Add a grant…" }).click();
    await page.getByRole("button", { name: "Add grant" }).click();
    await wait(250);
    holds("refused", (await page.locator(".sf-why").innerText()).includes("already"));
    await page.click("#grant-to-control");
    await page.getByRole("option", { name: "analyst" }).click();
    await page.getByRole("button", { name: "Add grant" }).click();
    await wait(250);
    holds("added", (await page.getByRole("button", { name: "Take back steward to analyst" }).count()) === 1);
  });
  await check(v, "a host is refused by what is wrong with it, then added", "page=project.sandbox", async () => {
    const box = page.getByRole("textbox", { name: "A host to add" });
    await box.fill("https://cdn.example.org/x");
    await box.press("Enter");
    await wait(250);
    holds("said", (await page.locator("#sf-hosts-why").innerText()).includes("not a host") && (await box.inputValue()).startsWith("https"));
    await box.fill("cdn.example.org");
    await box.press("Enter");
    await wait(1500);
    holds("added", (await row("hosts").innerText()).includes("cdn.example.org") && (await box.inputValue()) === "");
  });
  for (const [width, one] of [[1440, "general"], [700, "general"], [700, "dispatch"], [700, "sandbox"]]) {
    await page.setViewportSize({ width, height: 900 });
    await check(v, `nothing is wider than the page, and no target is under 24: ${one} at ${width}`, `page=project.${one}`, async () => {
      const bad = await page.evaluate(() => {
        const scroll = document.querySelector(".sf-scroll");
        const small = [...document.querySelectorAll(".sf-settings :is(button, a[href], [role=checkbox])")].filter((e) => e.checkVisibility() && !e.matches(".sf-more-words"))
          .filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && Math.min(r.width, r.height) < 23.5; }).map((e) => `${e.getAttribute("aria-label") ?? e.innerText}`);
        return { over: scroll.scrollWidth - scroll.clientWidth, small };
      });
      holds(JSON.stringify(bad), bad.over <= 0 && bad.small.length === 0);
    });
  }
  await page.setViewportSize({ width: 1440, height: 900 });
  if (v === "c") await two();
}
if (troubles.length) console.log("errors on the page:", [...new Set(troubles)]);
console.log(failed === 0 ? "all answered" : `${failed} did not`);
await browser.close().catch(() => undefined);
process.exit(failed || troubles.length ? 1 : 0);
