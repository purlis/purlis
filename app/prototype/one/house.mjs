// PROTOTYPE (#10909), throwaway. The maintainer's two wishes of 1 January (238, 239): the house is a place, and each view of Asks has its number.
// `LOOK=... DIST=... node one/house.mjs [theme]`, ONLY=place|menu|counts|fits. PLANT=chosen: only the chosen view counts right, and it has to fail.
const { open } = await import(process.env.LOOK);
const theme = process.argv[2] ?? "dark", bad = [];
const ok = (is, says, what) => { if (!is) { bad.push(says); console.log("BAD", says, JSON.stringify(what ?? "").slice(0, 400)); } };
async function part(name, job, { width = 1440, height = 900, more = "" } = {}) {
  if (process.env.ONLY && process.env.ONLY !== name.split(" ")[0]) return;
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${process.env.PLANT ? `&plant=${process.env.PLANT}` : ""}${more}`, width, height }); page.setDefaultTimeout(12000);
  const wait = (ms) => page.waitForTimeout(ms), run = (job, arg) => page.evaluate(job, arg);
  try { await wait(1200); await job({ page, wait, run }); } catch (error) { ok(false, `${name} runs`, String(error).slice(0, 300)); }
  const wrong = errors.filter((one) => !/^no window/.test(one)); /* The outer page of ?frame=on has no window of its own. */ ok(wrong.length === 0, `${name}: no error`, wrong[0]); await browser.close(); console.log("ran", name);
}
const root = ".w-root";
await part("place", async ({ page, wait, run }) => {
  const chips = () => run(() => [...document.querySelectorAll(".w-workspaces .w-ws")].map((one) => `${one.innerText.trim()} ${Math.round(one.getBoundingClientRect().left)}`)), lit = () => run(() => [...document.querySelectorAll(".w-title .w-ws[aria-current]")].map((one) => one.innerText.trim()));
  const before = await chips(), was = await lit();
  await page.locator(root).click(); await wait(500);
  ok(JSON.stringify(await lit()) === '["Project root"]', "a press on the house goes there, and only it is chosen", await lit());
  ok((await chips()).every((one) => !/\+/.test(one)) && await page.locator(".w-ws[data-dashed]").count() === 0, "no workspace stands there as not pinned", await chips());
  const list = await run(() => [...document.querySelectorAll('[data-view="chats"] [role="row"]')].map((one) => one.innerText.split("\n")[0]));
  ok(list.some((one) => /name branches/.test(one)) && list.every((one) => !/basket survive/.test(one)), "Chats shows the project's own chats, and no workspace's", list);
  ok(/name branches/.test(await run(() => document.querySelector(".w-pane")?.innerText ?? document.body.innerText)) , "its chat is in front");
  await run(() => window.whole.set({ left: { top: "repos", low: null } })); await wait(500); const repos = await run(() => [...document.querySelectorAll('[data-view="repos"] [role="row"]')].map((one) => one.innerText.replace(/\n/g, " ")));
  ok(repos.length === 1 && /lantern/.test(repos[0]) && /2 to save/.test(repos[0]), "Repos shows the project's own repo", repos);
  await run(() => window.whole.set({ left: { top: "explorer", low: null } })); await wait(500); const files = await run(() => document.querySelector('[data-view="explorer"]').innerText);
  ok(/purlis\.toml/.test(files) && /personas/.test(files) && !/package\.json/.test(files), "Explorer shows the project's own files", files);
  const at = await chips(); await run(() => window.notices.add(window.notices.make("question", "0:8001"))); await wait(500);
  ok(await page.locator(`${root} .calm-shape`).count() === 1 && /1 ask waits/.test(await page.locator(root).getAttribute("aria-label")), "its dot tells what waits there", await page.locator(root).getAttribute("aria-label"));
  ok(JSON.stringify(at) === JSON.stringify(await chips()), "and nothing in the row moves for it", [at, await chips()]);
  await page.locator(".w-workspaces .w-ws").first().click(); await wait(500); ok(JSON.stringify(await lit()) === JSON.stringify(was) && JSON.stringify((await chips())) === JSON.stringify(before), "back in the workspace all is as it was", [before, await chips()]);
  await page.keyboard.press("Meta+k"); await wait(300); await page.keyboard.type("project root"); await wait(300); await page.keyboard.press("Enter"); await wait(500); ok((await lit())[0] === "Project root", "Command K goes there too", await lit());
  ok(!/plane root/i.test(await run(() => document.body.innerText)), "nothing says plane root");
});
await part("menu", async ({ page, wait }) => {
  const rows = () => page.locator('[role="menuitem"]').allInnerTexts(), want = ["New project…", "Open a folder…", "Save all…", "Close the project…"];
  const square = page.locator(".w-project-now").first();
  await square.click({ button: "right" }); await wait(400); ok(want.every((one) => rows && true) && JSON.stringify((await rows()).map((one) => one.trim())) === JSON.stringify(want), "the second button on the project's square opens its menu", await rows());
  await page.keyboard.press("Escape"); await wait(300); await square.click(); await wait(400); const dots = page.locator(".w-project-menu button"); ok((await dots.boundingBox())?.width >= 24, "its dots stand there while the projects are open", await dots.boundingBox());
  await dots.click(); await wait(400); ok((await rows()).length === want.length, "and open the same menu", await rows()); await page.keyboard.press("Escape"); await wait(200);
  await page.keyboard.press("Meta+k"); await wait(300); await page.keyboard.type("close the project"); await wait(300); ok(await page.getByText("Close the project…").first().isVisible(), "Command K has Close the project");
});
const look = (page) => page.evaluate(() => ({
  says: [...document.querySelectorAll('[data-view="asks"] .w-seg')].map((one) => [one.querySelector("span").textContent, one.querySelector("small").textContent, one.innerText.replace(/\s+/g, " "), one.getBoundingClientRect().left]),
  rows: new Set([...document.querySelectorAll('[data-view="asks"] .n-asks :is([data-ask], [data-back])')].filter((one) => !one.parentElement.closest("[data-ask]")).map((one) => one.dataset.ask ?? one.dataset.back)).size }));
await part("counts", async ({ page, wait, run }) => {
  const same = async (when) => {
    const first = await look(page);
    for (const [at, name] of ["In view", "Workspace", "Project"].entries()) { await page.locator('[data-view="asks"] .w-seg').nth(at).click(); await wait(450); const now = await look(page); const n = Number(first.says[at][1] || 0); ok(n === now.rows, `${when}: ${name} says ${n} before it is chosen, and shows as many`, now.rows); }
    return first.says.map(([, n]) => n || "0").join(" ");
  };
  ok(!/\d/.test(await run(() => document.querySelector('[data-view="asks"] h2').innerText)), "the title says no number a second time");
  const all = [await same("at the start")];
  await run(() => { const n = window.notices; n.add(n.make("question", "0:8001")); n.add(n.make("permission", window.whole.get().order.find((id) => window.whole.get().chats[id].ws !== window.whole.get().ws[0]))); }); await wait(900); all.push(await same("two came"));
  await run(() => window.notices.withdraw([window.notices.get().asks.find((one) => one.chat === "0:8001").id], "stopped")); await wait(900); all.push(await same("one went"));
  await page.locator(root).click(); await wait(700); all.push(await same("at the project root"));
  await page.locator(".w-workspaces .w-ws").nth(1).click(); await wait(700); all.push(await same("in the second workspace"));
  const hand = await run(() => document.querySelector(".w-hand")?.innerText.trim()); ok(hand === (await look(page)).says[2][1], "the hand in the bar says the project's number", [hand, (await look(page)).says[2][1]]);
  const voice = await run(() => [...document.querySelectorAll('[data-view="asks"] .w-seg')].map((one) => [...one.children].filter((each) => each.ariaHidden !== "true").map((each) => each.textContent).join(""))); ok(/^Project, \d+ asks?$/.test(voice[2]), "a voice reader hears the number with its word", voice);
  ok(new Set(all).size > 2, "the numbers did change, so the check can fail", all); console.log("   numbers", all.join(" | "));
});
for (const [name, size] of [["fits 1440", {}], ["fits 1024", { width: 1024, height: 700 }], ["fits 1024 text 20", { width: 1024, height: 700, more: "&text=20&frame=on" }]]) await part(name, async ({ page, wait }) => {
  let on = page; for (const frame of page.frames()) if (await frame.evaluate(() => Boolean(window.whole && document.querySelector(".w-window"))).catch(() => false)) on = frame;
  await on.evaluate(() => window.whole.page || 0); if (await on.locator('[data-view="asks"]:visible').count() === 0) { await on.locator(".w-hand").click(); await wait(700); }
  const fits = () => on.evaluate(() => { const segs = [...document.querySelectorAll('[data-view="asks"] .w-seg')].filter((one) => one.offsetWidth), menu = document.querySelector('[data-view="asks"] .w-scope-menu button'); return { column: document.querySelector('[data-view="asks"]').clientWidth, menu: menu?.offsetWidth ? menu.innerText.replace(/\s+/g, " ") : null, cut: segs.filter((one) => one.scrollWidth > one.clientWidth + 1 || one.querySelector("span").scrollWidth > one.querySelector("span").clientWidth + 1).map((one) => one.innerText), at: segs.map((one) => Math.round(one.getBoundingClientRect().left * 2)), bar: (() => { const one = document.querySelector(".w-workspaces"); return [one.scrollWidth, one.clientWidth]; })(), root: (() => { const all = [".w-root .w-root-name", ".w-title-name .w-project"].map((at) => document.querySelector(at)), cut = all.find((one) => one.scrollWidth > one.clientWidth) ?? all[0]; return [cut.scrollWidth, cut.clientWidth]; })() }; });
  const first = await fits(); ok(first.cut.length === 0 && (first.at.length === 3 || first.menu), "the words of the three views stand whole", first); ok(first.root[0] <= first.root[1] + 1, "the project's name stands whole", first.root); ok(first.bar[0] <= first.bar[1] + 1, "the workspaces and \"3 more\" stand whole", first.bar);
  await on.evaluate(() => { const n = window.notices, id = window.whole.get().order[0]; for (let at = 0; at < 4; at++) n.add(n.make("question", id)); }); await wait(900); const more = await fits(); ok(JSON.stringify(more.at) === JSON.stringify(first.at) && more.cut.length === 0, "from one figure to two nothing moves", [first, more]); console.log("  ", name, JSON.stringify(more));
}, size);
console.log(bad.length ? `FAIL house ${bad.length}` : "PASS house");
