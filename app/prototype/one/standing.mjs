// PROTOTYPE (#10909), throwaway. Where a project stands is one value (attack 44): the title bar, Settings, Save and Publish say the same in all four
// states, and none says "only on this Mac" of what is elsewhere. Run: node one/stands.mjs [theme] [folder for pictures]
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", pics = process.argv[3], bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 400)); if (!is) bad.push(says); };
const AT = "github.com/robin/notes", CAME = "github.com/acme/team-thing", none = { code: "none", chat: "0:0", repos: [] };
const STATES = [
  ["here", { first: none, local: true, published: null }, "Only on this Mac", null],
  ["private", { first: none, local: false, published: { on: "GitHub", open: false, at: AT } }, "Private on GitHub", AT],
  ["public", { first: none, local: false, published: { on: "GitHub", open: true, at: AT } }, "Public on GitHub", AT],
  ["came", { first: { code: "repo", chat: "0:0", repo: "team-thing", repos: [], cloned: true, from: CAME, folder: "~/code/team-thing" }, local: false, published: null }, "From GitHub", CAME],
];
for (const [name, state, title, at] of STATES) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(15000);
  const wait = (ms) => page.waitForTimeout(ms), box = page.locator('[role="dialog"], [role="alertdialog"]');
  try {
    await wait(800); await page.evaluate((state) => window.whole.set(state), state); await wait(500);
    const bar = await page.locator(".w-title").innerText(); ok(bar.includes(title), `${name}: the title bar says ${title}`, bar);
    await page.evaluate(() => window.whole.ask({ is: "modal", row: 76 })); await box.first().waitFor(); await wait(300);
    const says = await box.first().innerText(); if (pics) await page.screenshot({ path: `${pics}/save-${name}.png` });
    ok(at ? says.includes(`pushed to ${at}`) && /Save and push/.test(says) && (name !== "public" || /Everyone can read it/.test(says)) && !/Nothing is pushed/.test(says) : /Nothing is pushed/.test(says) && !/Save and push/.test(says), `${name}: Save says what leaves and who reads it`, says);
    await wait(1700); await box.first().getByRole("button", { name: at ? "Save and push" : "Save", exact: true }).click(); await wait(1500);
    const foot = await page.locator(".w-status").first().innerText(); ok(at ? foot.includes(`pushed to ${at}`) : /on this Mac/.test(foot), `${name}: what came of it stands at the foot, whole`, foot);
    await page.evaluate(() => window.whole.ask({ is: "modal", row: 16 })); await wait(700);
    const asks = await box.count(), line = asks ? await box.first().innerText() : "";
    ok(at ? line.includes(title) && line.includes(at) && !/Publish/.test(line) && await box.first().getByRole("button").count() === 1 : /Later saves go there too/.test(line), `${name}: Publish ${at ? "is not offered, it says where it is" : "says that later saves go there too"}`, { asks, line });
    await page.evaluate(() => window.whole.set({ dialog: null })); await page.evaluate(() => window.settings.put({ open: true, page: "project.general", level: "project" })); await wait(900);
    const set = await page.locator(".sf-settings").first().innerText(); if (pics) await page.screenshot({ path: `${pics}/settings-${name}.png` });
    ok(at ? set.includes(at) && !/only on this Mac/i.test(set) : /only on this Mac/i.test(set), `${name}: Settings says the same`, set.slice(-400));
  } catch (error) { ok(false, `${name} runs`, String(error).slice(0, 260)); }
  ok(errors.length === 0, `${name}: errors ${errors.length}`, errors[0]); await browser.close();
}
console.log(bad.length ? `FAIL stands ${bad.length}` : "PASS stands");
