// PROTOTYPE (#10909), throwaway. The way in, and a list with a page at two widths.
import { open } from "./look.mjs";
const shots = new URL("../shots/", import.meta.url).pathname;
let bad = 0;
const is = (what, ok, more = "") => { if (!ok) bad += 1; console.log(`${ok ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
for (const theme of ["dark", "light", "light-high-contrast"]) {
  for (const way of ["welcome", "create", "clone", "signin", "trust", "empty"]) {
    const { browser, page, errors } = await open({ query: `?way=${way}&theme=${theme}` });
    await page.waitForTimeout(400); await page.screenshot({ path: `${shots}r10-${way}-${theme}.png` });
    const at = await page.evaluate(() => ({ in: !!document.activeElement.closest(".wi"), what: document.activeElement.tagName, wide: document.querySelector(".wi-main").scrollWidth <= document.querySelector(".wi-main").clientWidth }));
    is(`${theme}, ${way}: the keyboard is in the step, on its field or its title`, at.in && ["INPUT", "H1"].includes(at.what), at.what);
    is(`${theme}, ${way}: nothing is cut at the side, no error`, at.wide && errors.length === 0, errors.join(" | ").slice(0, 200));
    if (way === "create" && theme === "dark") {
      await page.keyboard.type("harbour"); await page.keyboard.press("Enter"); await page.waitForTimeout(200); await page.screenshot({ path: `${shots}r10-create-refused.png` });
      is("a name that is taken is refused under the field", /already/.test(await page.locator(".wi").innerText()));
      await page.keyboard.press("Meta+a"); await page.keyboard.type("lantern"); await page.keyboard.press("Enter"); await page.waitForTimeout(400);
      await page.keyboard.type("checkout-flow"); await page.keyboard.press("Enter"); await page.waitForTimeout(900); await page.screenshot({ path: `${shots}r10-first-chat.png` });
      is("New project, a workspace, the first chat: the keyboard is in its terminal", await page.evaluate(() => !document.querySelector(".wi") && !!document.activeElement.closest(".n-term")));
      is("and the title bar says it is only on this Mac", /Only on this Mac/.test(await page.locator(".w-title").innerText()));
    }
    await browser.close();
  }
}
for (const kind of ["saving", "skills"]) for (const width of [1440, 1024]) for (const split of ["", "&beside=1&panes=1"]) {
  const theme = kind === "saving" ? "light" : "dark";
  const { browser, page, errors } = await open({ query: `?opens=${kind}&theme=${theme}${split}`, width });
  await page.waitForTimeout(500);
  const name = `${kind}-${width}${split ? "-split" : ""}`;
  await page.screenshot({ path: `${shots}r10-${name}.png` });
  const it = await page.evaluate(() => { const lp = document.querySelector(".lp"); return lp && { wide: lp.clientWidth, both: lp.hasAttribute("data-both"), list: !!lp.querySelector(".lp-list"), page: !!lp.querySelector(".lp-page"), inner: innerWidth }; });
  is(`${name}: ${it?.both ? "two columns" : "the list alone"}`, !!it && (it.wide >= 640 ? it.both && it.list && it.page : it.list && !it.page), JSON.stringify(it));
  if (it && !it.both) {
    await page.locator('.lp-list [role="row"]').first().click(); await page.waitForTimeout(200); await page.screenshot({ path: `${shots}r10-${name}-page.png` });
    is(`${name}: a press opens the page, with a way back`, await page.locator(".lp-page").count() === 1 && await page.getByRole("button", { name: /^Back to/ }).count() === 1);
    await page.getByRole("button", { name: /^Back to/ }).click(); await page.waitForTimeout(200);
    is(`${name}: back, and the keyboard is on a row`, await page.evaluate(() => !!document.activeElement.closest('.lp-list [role="row"]')));
  }
  if (kind === "saving" && width === 1440 && !split) {
    const save = page.locator(".w-pane[data-page] .w-pane-head, .w-one-act").getByRole("button", { name: "Save", exact: true });
    is("Save is off while a file is to be decided", (await save.getAttribute("aria-disabled")) === "true");
    await page.getByRole("button", { name: "Keep yours" }).click(); await page.waitForTimeout(200);
    is("decided: Save is on, the head has Undo", (await save.getAttribute("aria-disabled")) !== "true" && await page.locator(".w-pane-head, .w-one-act").getByRole("button", { name: "Undo" }).count() === 1);
  }
  is(`${name}: no error`, errors.length === 0, errors.join(" | ").slice(0, 200));
  await browser.close();
}
console.log(`${bad} not as it should be`);
process.exit(bad ? 1 : 0);
