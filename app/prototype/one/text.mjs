// PROTOTYPE (#10909), throwaway. Text as a setting: the page as a person opens it, in its frame. By keys and by Settings,
// at 10, 18 and 24: nothing stands outside the window, the work keeps its room and no state is lost.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const [, , theme = "dark", w = "1440", h = "900"] = process.argv;
let bad = 0;
const ok = (is, says) => { console.log(is ? "ok " : "BAD", says); if (!is) bad++; };
const { browser, page, errors } = await open({ query: `?frame=on&theme=${theme}&bar=off&waiting=0`, width: Number(w), height: Number(h) }).catch((e) => { console.log(e.message); process.exit(1); });
const inside = page.frames().find((one) => one !== page.mainFrame());
ok(inside !== undefined, "the page stands in its frame");
await inside.waitForSelector(".w-window", { timeout: 45_000 });
await page.waitForTimeout(1200);
errors.splice(0, errors.length, ...errors.filter((one) => one !== "no window"));
const look = () => inside.evaluate(() => {
  const seen = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && e.checkVisibility({ opacityProperty: true, visibilityProperty: true }); };
  const cut = (e) => { for (let p = e.parentElement; p; p = p.parentElement) { const c = getComputedStyle(p); if (/auto|scroll|hidden/.test(c.overflowX + c.overflowY)) return true; } return false; };
  const out = [...document.querySelectorAll("button, h2, input, [role=tab]")].filter(seen).filter((e) => { const b = e.getBoundingClientRect(); return !cut(e) && (b.right > innerWidth + 1 || b.bottom > innerHeight + 1 || b.left < -1 || b.top < -1); }).map((e) => e.getAttribute("aria-label") ?? e.innerText);
  const pane = document.querySelector(".w-pane").getBoundingClientRect(), title = document.querySelector(".w-title");
  return { inner: innerWidth, out, pane: Math.round(pane.width), front: document.querySelector('[role=tab][aria-selected=true]')?.innerText, title: title.scrollWidth - title.clientWidth, hand: seen(document.querySelector(".w-hand")), tall: innerHeight };
});
const scale = () => page.evaluate(() => { const f = document.querySelector("iframe"), b = f.getBoundingClientRect(); return { by: b.width / f.offsetWidth, w: b.width, h: b.height }; });
const first = await look();
ok((await scale()).by === 1, "13 is drawn as it is");
const key = async (one, n) => { for (let i = 0; i < n; i++) await page.keyboard.press(one); await page.waitForTimeout(700); };
for (const [size, press, n] of [["18", "Meta+Equal", 4], ["24", "Meta+Equal", 3], ["10", "Meta+Minus", 10]]) {
  await key(press, n);
  const at = await scale(), is = await look();
  ok(Math.abs(at.by - Number(size) / 13) < 0.01, `${size}: everything is drawn ${at.by.toFixed(2)} times as large`);
  ok(Math.abs(at.w - Number(w)) < 1.5 && Math.abs(at.h - Number(h)) < 3, `${size}: it still fills the window`);
  ok(is.out.length === 0, `${size}: nothing stands outside the window ${JSON.stringify(is.out.slice(0, 6))}`);
  ok(is.title <= 1, `${size}: the title bar holds what it has (${is.title})`);
  ok(is.hand, `${size}: the hand is in sight`);
  ok(is.pane >= 480, `${size}: the work has 480 px or more (${is.pane} of ${is.inner})`);
  await page.screenshot({ path: `shots/text-${size}-${theme}-${w}.png` });
}
await key("Meta+0", 1);
ok((await scale()).by === 1 && (await look()).inner === first.inner, "⌘0 brings it back");
await key("Meta+,", 1);
await inside.evaluate(() => window.settings?.goTo?.("you.text")); if (!(await inside.getByText("Text size", { exact: true }).count())) { await inside.getByRole("radio", { name: "You" }).or(inside.getByRole("tab", { name: "You" })).or(inside.getByRole("button", { name: "You", exact: true })).first().click(); await page.waitForTimeout(300); await inside.getByText("Text", { exact: true }).first().click(); } await page.waitForTimeout(500);
await inside.getByRole("button", { name: /Text size/ }).click(); await page.waitForTimeout(400);
await inside.getByRole("option", { name: "24" }).click(); await page.waitForTimeout(900);
ok(Math.abs((await scale()).by - 24 / 13) < 0.01, "Settings, Text sets it");
await page.screenshot({ path: `shots/text-settings-${theme}-${w}.png` });
await inside.getByRole("button", { name: "Back to 13" }).click(); await page.waitForTimeout(600);
ok((await scale()).by === 1, "Back to 13 is one press");
ok(errors.length === 0, `no error ${errors.slice(0, 2).join(" | ").slice(0, 300)}`);
console.log(bad ? `${bad} not as it should be` : "PASS");
await browser.close();
