// PROTOTYPE (#10909), throwaway: never merged. ONE STATE OF A PROJECT: for each project that can be opened, the same facts are read from
// every place that shows them, and compared: the page before opening, Settings, the title bar and Publish. `node one/project.mjs [theme]`
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", shots = process.env.TMPDIR;
let bad = 0;
const ok = (is, says, more = "") => { if (!is) bad += 1; console.log(`${is ? "ok " : "BAD"} ${says}`, is ? "" : JSON.stringify(more).slice(0, 420)); };
const HOST = /\b[a-z0-9-]+\.example\.com(?::\d+)?\b/g, hostsIn = (text) => [...new Set(text.match(HOST) ?? [])].sort().join(" ");
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900 });
const run = (act, arg) => page.evaluate(act, arg), wait = (ms) => page.waitForTimeout(ms), press = (name, role = "button", on = page) => on.getByRole(role, { name }).first().click(), way = (name) => press(name, "button", page.locator(".wi-main"));
const text = (css) => run((css) => document.querySelector(css)?.innerText.replace(/\s+/g, " ") ?? "", css);
await wait(800);
for (const name of ["lantern", "work", "notes", "New"]) {
  await run(() => { window.settings.put({ open: false }); window.whole.set({ dialog: null, way: "welcome" }); }); await wait(300);
  await page.keyboard.press("Meta+n"); await wait(150); ok(!/Start a chat in/.test(await run(() => document.body.innerText)) || (await run(() => document.querySelector(".w-window").inert)) && !(await page.getByRole("dialog").count()), `${name}: ⌘N does nothing on Welcome`);
  let before = "";
  if (name === "New") { await way(/^New project/); await page.getByLabel("Name", { exact: true }).fill("Garden"); await way("Make it"); }
  else { await way(/^Open a folder/); await way(new RegExp(`^${name}`)); await wait(300); await run(() => document.querySelector(".wi-main").scrollTo(0, 9999)); before = await text(".wi-main"); if (name !== "work") await page.screenshot({ path: `${shots}/proj-trust-${name}-${theme}.png` }); await wait(1900); await way("Open project"); }
  await wait(700);
  const bar = await text(".title-bar");
  await run(() => window.settings.put({ open: true, level: "project", page: "project.sandbox" })); await wait(500);
  // The box for a host to add shows an example as its placeholder, which innerText leaves out.
  const sandbox = await text(".sf-sheet, .sf-settings, .sf-page"); if (name === "notes") await page.screenshot({ path: `${shots}/proj-sandbox-${name}-${theme}.png` });
  ok(hostsIn(sandbox) === hostsIn(before), `${name}: Settings has the hosts the page before opening had`, { before: hostsIn(before), sandbox: hostsIn(sandbox) });
  ok(name === "New" || ["AI providers", "Code hosting", "ackage registries"].every((one) => before.includes(one) && sandbox.includes(one)), `${name}: and both name purlis's own list`, before);
  ok(/Asks for looser rules/.test(before) === /Looser rules this project asks for/.test(sandbox), `${name}: and both or neither ask for looser rules`, sandbox);
  ok(!/platform team|by policy|devops|3 now/i.test(sandbox) && /None now/.test(sandbox), `${name}: nobody locked, allowed or named anything yet`, sandbox);
  await run(() => window.settings.put({ open: false })); await wait(300);
  const only = name === "notes" || name === "New"; ok(/Only on this Mac/.test(bar) === only, `${name}: the title bar says where it is`, bar);
  if (only) {
    const open_ = name === "notes"; await press("Only on this Mac"); await wait(400); if (open_) { await press(/^Public/, "radio").catch(() => page.getByText("Public", { exact: true }).click()); }
    await wait(300); const ask = await text('[role="alertdialog"], [role="dialog"]'); if (open_) await page.screenshot({ path: `${shots}/proj-publish-${theme}.png` });
    ok(/All files in this folder, as they are now\. Earlier versions stay on this Mac/.test(ask) && !/commit/.test(ask), `${name}: Publish says that the files go`, ask);
    await run(() => document.querySelectorAll('[role="alertdialog"] *, [role="dialog"] *').forEach((one) => one.scrollTo?.(0, 9999))); await wait(1900); await press(open_ ? "Publish to everyone" : "Publish privately"); await wait(400);
    const where = open_ ? "Public on GitHub" : "Private on GitHub"; ok((await text(".title-bar")).includes(where), `${name}: then the title bar says ${where}`, await text(".title-bar"));
    ok(!/Published/.test(await run(() => [...document.querySelectorAll('[role="tab"], [data-view="chats"]')].map((one) => one.innerText).join(" "))), `${name}: and no chat is called published`);
    await press(where); await wait(400); const again = await text('[role="alertdialog"], [role="dialog"]'); ok(/github\.com\//.test(again) && !/Publish/.test(again), `${name}: a press shows where, not Publish again`, again);
    await page.keyboard.press("Escape"); await wait(200);
  }
}
// A chat closed and opened again is in Chats; while closed it is in Sessions.
const id = await run(() => { const s = window.whole.get(), id = s.order.find((one) => s.chats[one].project === s.project && !one.startsWith("page:")); window.whole.set({ order: s.order.filter((one) => one !== id) }); window.whole.showEnd("right", "sessions"); return id; }); await wait(400);
ok(/closed|No name|./.test(await text('[data-view="sessions"]')) && !/No sessions/.test(await text('[data-view="sessions"]')), "8 a closed chat is in Sessions", await text('[data-view="sessions"]'));
await run((id) => window.whole.open(id), id); await wait(300); ok(await run((id) => window.whole.get().order.includes(id), id), "8 and opened it is in Chats again");
// Clone: the place before, the host of the address, and the copy that stays.
await run(() => window.whole.set({ way: "clone" })); await wait(300); await page.getByLabel("Address").fill("https://git.acme.com/web/shop.git"); await wait(150);
ok(/The copy goes to ~\/code\/shop/.test(await text(".wi-main")), "6 Clone names its place before", await text(".wi-main"));
await way("Sign in first"); await wait(300); ok(/Sign in to git\.acme\.com/.test(await text(".wi-main")), "5 Sign in names the host of the address", await text(".wi-main"));
await way("Back"); await wait(200); await way("Clone"); await page.getByRole("heading", { name: "Open shop?" }).waitFor({ timeout: 6000 }); await way("Don't open"); await wait(300);
ok(/The copy stays in ~\/code\/shop/.test(await text(".wi-main")), "6 and where the copy stays after Don't open", await text(".wi-main")); await way("Move it to the Trash"); await wait(150); ok(/Moved ~\/code\/shop to the Trash/.test(await text(".wi-main")), "6 and it can go to the Trash");
ok(errors.length === 0, "no error on the page", errors); await browser.close();
const other = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900 }); await other.page.waitForTimeout(700);
const said = await other.page.evaluate(() => { window.settings.put({ open: true, level: "project", page: "project.sandbox" }); return new Promise((done) => setTimeout(() => done(document.body.innerText), 500)); });
ok(hostsIn(said) !== "" && /devops/.test(said), "planted: a Settings with facts of its own, as it was for every project, is seen"); await other.browser.close();
console.log(bad ? `${bad} not as it should be` : "PASS");
