// PROTOTYPE (#10909), throwaway. Dialogs with forms, an ask with a field, the find bar.
import { open } from "./look.mjs";
const shots = new URL("../shots/", import.meta.url).pathname;
let bad = 0;
const is = (what, ok, more = "") => { if (!ok) bad += 1; console.log(`${ok ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
for (const theme of ["dark", "light", "dark-high-contrast", "light-high-contrast"]) {
  const { browser, page, errors } = await open({ query: `?panes=1&theme=${theme}` });
  const wait = (ms) => page.waitForTimeout(ms);
  const press = async (name) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await wait(100); await page.locator(".one-try").getByRole("button", { name, exact: true }).click(); await wait(500); };
  const shot = (name) => page.screenshot({ path: `${shots}r9-${name}-${theme}.png` });
  const up = page.locator('[role="dialog"], [role="alertdialog"]');
  await press("Start a chat"); await shot("start");
  is(`${theme}: Start a chat: the keyboard is in First words`, await page.evaluate(() => document.activeElement?.tagName === "TEXTAREA" && !!document.activeElement.closest('[role="dialog"]')));
  await up.getByRole("radio", { name: "runner-2" }).click({ force: true }); await wait(200); await shot("start-off");
  is(`${theme}: Start is off, and the footer says why`, (await up.getByRole("button", { name: "Start", exact: true }).getAttribute("aria-disabled")) === "true" && /runner-2 does not answer/.test(await up.innerText()));
  await page.keyboard.press("Escape"); await wait(400);
  is(`${theme}: Escape closes it`, (await up.count()) === 0);
  await press("New workspace"); await page.keyboard.type("checkout-flow"); await page.keyboard.press("Enter"); await wait(300); await shot("refused");
  is(`${theme}: a refused name: said under the field, the dialog stays, the keyboard in the field`, /already/.test(await up.innerText()) && await page.evaluate(() => document.activeElement?.tagName === "INPUT" && document.activeElement.getAttribute("aria-invalid") === "true"));
  await page.keyboard.press("Escape"); await wait(400);
  await press("End the chat in front"); await shot("end");
  is(`${theme}: End: the list, and the keyboard on Cancel`, (await up.locator("li").count()) > 0 && await page.evaluate(() => document.activeElement?.textContent === "Cancel"), `${await up.locator("li").count()} chats`);
  await page.keyboard.press("Escape"); await wait(400);
  await page.locator(".w-pane[data-front] .n-term textarea").focus(); await page.keyboard.press("Meta+f"); await wait(300); await page.keyboard.type("basket"); await wait(400); await shot("find");
  is(`${theme}: find: a count`, /\d/.test(await page.locator(".pane-find-count").innerText()), await page.locator(".pane-find-count").innerText());
  await page.keyboard.press("Escape"); await wait(300);
  is(`${theme}: Escape: the bar is gone and the keyboard in the terminal`, (await page.locator(".pane-find").count()) === 0 && await page.evaluate(() => !!document.activeElement.closest(".n-term")));
  await press("A chat asks for a secret"); await wait(1200);
  const ask = page.locator('[data-kind="secret"]').first();
  const came = page.locator(".one-came");
  const inSight = await ask.evaluate((el) => { const box = el.closest(".n-asks").getBoundingClientRect(), at = el.getBoundingClientRect(); return at.top >= box.top - 12 && at.top < box.bottom - 20; }).catch(() => false);
  is(`${theme}: a new ask is in sight, or a line says it came`, inSight || (await came.count()) > 0, inSight ? "in sight" : "said");
  if (await came.count()) { await came.first().click(); await wait(400); }
  await ask.scrollIntoViewIfNeeded().catch(() => {}); await shot("secret");
  is(`${theme}: the secret's ask has a field, and what is typed is not drawn`, (await ask.locator('input[type="password"]').count()) === 1);
  is(`${theme}: no error`, errors.length === 0, errors.join(" | ").slice(0, 300));
  await browser.close();
}
console.log(`${bad} not as it should be`);
process.exit(bad ? 1 : 0);
