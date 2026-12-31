// PROTOTYPE (#10909), throwaway: never merged. What was decided and was missing: each by real keys and presses. `node one/ruled.mjs [theme]`
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark";
let bad = 0;
const ok = (is, says, saw = "") => { if (!is) bad++; console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(saw)?.slice(0, 400)); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900 });
page.setDefaultTimeout(10_000);
const run = (what, ...more) => page.evaluate(what, ...more), wait = (ms) => page.waitForTimeout(ms), key = async (one) => { await page.keyboard.press(one); await wait(250); };
const at = () => run(() => { const on = document.activeElement; return on.closest(".n-term") ? "terminal" : on.closest("[data-row]") && on.closest('[data-view="chats"]') ? `row ${on.closest("[data-row]").dataset.row}` : `${on.getAttribute("role") ?? on.tagName} ${on.ariaLabel ?? on.textContent.slice(0, 30)}`; });
const front = () => run(() => document.querySelector(".w-pane[data-front]").dataset.pane);
await run(() => { const s = window.whole.get(); window.whole.open(s.order.find((one) => s.chats[one].project === 0 && s.chats[one].state === "working" && s.chats[one].ws === "checkout-flow")); }); await wait(700);
const id = await front();

// F6 is the program's, ⌃Tab leaves.
await page.locator(".w-pane[data-front] .n-term textarea").focus(); await key("F6"); ok(await at() === "terminal", "F6 stays in the terminal", await at());
await key("Control+Tab"); ok(await at() !== "terminal", "⌃Tab leaves it", await at());

// End starts on Cancel while a turn runs, and afterwards the keyboard is in no agent's terminal.
await run((id) => window.whole.ask({ is: "end", id }), id); await wait(500);
ok(/Cancel/.test(await at()), "End a chat starts on Cancel while a turn runs", await at());
await key("Escape"); await wait(200); ok(await at() !== "terminal", "after the question the keyboard is in no terminal it was not in", await at());

// Stop, never Interrupt; and the foot asks for one chat too.
const words = await run(() => document.body.innerText + [...document.querySelectorAll("[aria-label]")].map((one) => one.ariaLabel).join(" ")); ok(!/Interrupt/.test(words), "nothing says Interrupt");
await run((id) => { const s = window.whole.get(); window.whole.set({ chats: Object.fromEntries(Object.entries(s.chats).map(([one, chat]) => [one, ["working", "waiting"].includes(chat.state) && one !== id ? { ...chat, state: "idle" } : chat])) }); }, id); await wait(300);
await page.locator(".w-stop-all").first().click(); await wait(500);
const asked = await run(() => document.querySelector('[role="dialog"], [role="alertdialog"]')?.innerText ?? ""); ok(/Stop 1 chat\?/.test(asked), "the foot's Stop asks for one chat too", asked); await key("Escape");

// No card by hover on the level.
await run((id) => { const s = window.whole.get(); window.whole.set({ chats: { ...s.chats, [id]: { ...s.chats[id] } } }); }, id);
for (const one of await run(() => { const s = window.whole.get(); return s.order.filter((id) => s.chats[id].project === 0).slice(0, 12); })) { await run((id) => window.whole.open(id), one); await wait(120); if (await page.locator(".w-ring:visible").count()) break; }
if (!(await page.locator(".w-ring:visible").count())) { await run(() => { const s = window.whole.get(); window.whole.set({ chats: { ...s.chats, "0:4": { ...s.chats["0:4"], context: 82 } } }); window.whole.open("0:4"); }); await wait(900); }
const ring = page.locator(".w-ring:visible").first();
if (await ring.count()) { await ring.hover(); await wait(700); ok(await page.locator(".w-card").count() === 0, "no card opens when the pointer rests on the level"); await ring.click(); await wait(200); ok(await page.locator(".w-card").count() === 1, "a press opens it"); await key("Escape"); } else ok(false, "a level is in sight somewhere", await run(() => ({ front: document.querySelector(".w-pane[data-front]")?.dataset.pane, dialog: document.querySelector("[role=dialog], [role=alertdialog]")?.innerText.slice(0, 80), rings: document.querySelectorAll(".w-ring").length, context: window.whole.get().chats["0:4"]?.context, head: document.querySelector(".w-pane[data-front]")?.dataset.head, bar: document.querySelector(".w-title")?.parentElement?.innerHTML.includes("w-ring") })));

// ⌘P: files and projects.
await key("Meta+p"); let list = await run(() => [...document.querySelectorAll('#w-found [role="option"]')].map((one) => one.innerText.replaceAll("\n", " | ")));
ok(list.some((one) => /Project$/.test(one)) && list.some((one) => /keep\.ts/.test(one)) && !list.some((one) => /Settings|Rename/.test(one)), "⌘P has projects and files, and no acts", list.slice(0, 6));
await page.keyboard.type("price.ts"); await wait(200); await key("Enter"); await wait(400); ok(/page:file/.test(await front()) && /price\.ts/.test(await front()), "it opens the file", await front());
await key("Meta+p"); const first = (await run(() => document.querySelector('#w-found [role="option"]').innerText)).split("\n")[0]; await key("Enter"); await wait(500); await key("Meta+p"); const back = await run(() => document.querySelector('#w-found [role="option"]').innerText); ok(!back.startsWith(first), "the last project stands first", [first, back]); await key("Enter"); await wait(600);

// Move a tab without dragging.
const names = () => run(() => window.whole.get().tabs.map((one) => one.id)), was = await names();
await key("Meta+k"); await page.keyboard.type("move this tab"); await wait(200); const move = await run(() => [...document.querySelectorAll('#w-found [role="option"]')].map((one) => one.innerText)); await key("Enter"); await wait(300);
ok(move.length > 0 && (await names()).join() !== was.join(), "a tab moves without dragging", [move, was, await names()]);

// Hold Command, under Try only.
const hold = async () => { await page.keyboard.down("Meta"); await wait(800); const n = await page.locator(".one-key").count(); await page.keyboard.up("Meta"); await wait(100); return [n, await page.locator(".one-key").count()]; };
ok((await hold())[0] === 0, "holding ⌘ shows nothing at first");
await page.reload(); await page.waitForSelector(".w-pane"); await page.waitForTimeout(1200);
const url = new URL(page.url()); url.searchParams.delete("bar"); await page.goto(url.href); await page.waitForSelector(".w-pane"); await wait(1200);
const tries = async (name) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try button", { hasText: name }).first().click(); await wait(500); };
await tries("Hold Command shows"); const [on, off] = await hold(); ok(on >= 4 && on <= 7 && off === 0, "under Try it shows at most seven, and they go with the key", [on, off]);
await page.keyboard.down("Meta"); await wait(800); await page.screenshot({ path: `${process.env.TMPDIR ?? "/tmp"}/ruled-hold-${theme}.png` }); await page.keyboard.up("Meta");
await tries("The one notification"); await tries("The one notification"); const note = await page.locator(".one-note").allInnerTexts(); ok(note.length === 1 && /^purlis\s+\d+ asks? you something, \d+ finished$/.test(note[0]), "one notification of an absence, numbers only", note);
const asks = await run(() => window.notices.q().asks.length); await tries("A chat edits its own folder"); await wait(2200); ok(await run(() => window.notices.q().asks.length) === asks, "an edit in its own folder asks nothing");

// One page of what is allowed.
const allowed = await run(() => { window.settings.put({ open: true, page: "you.allowed", level: "you" }); return null; }); void allowed; await wait(700);
const pages = await run(() => ({ n: [...document.querySelectorAll('.sf-side [data-part="root"]')].filter((one) => one.innerText.trim() === "Allowed").length, says: document.querySelector(".sf-page")?.innerText ?? "" })); ok(pages.n === 1 && /For everyone in this project/.test(pages.says) && /For you, on this machine/.test(pages.says), "Allowed is one page", pages);
ok(errors.length === 0, "no error on the page", errors);
await browser.close(); console.log(bad ? `${bad} not as it should be` : "PASS");
