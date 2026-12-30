// PROTOTYPE (#10909), throwaway. axe at WCAG 2.2 AA on what holes 1 to 5 added, in four looks.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { open } from "./look.mjs";
const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
let bad = 0;
for (const theme of ["dark", "light", "dark-high-contrast", "light-high-contrast"]) {
  const see = async (page, state) => {
    await page.evaluate(axe);
    const found = await page.evaluate(async () => (await window.axe.run({ include: [document], exclude: [".xterm"] }, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] })).violations.map((one) => `${one.id}: ${one.nodes.slice(0, 3).map((node) => `${node.html.slice(0, 160)} [${node.failureSummary.split("\n")[1]?.trim().slice(0, 160)}]`).join(" || ")}`));
    bad += found.length;
    console.log(`${found.length ? "BAD " : "ok  "} ${theme}, ${state}${found.length ? `\n  ${found.join("\n  ")}` : ""}`);
  };
  for (const [state, query] of [["file", "opens=file"], ["changes", "opens=diff&beside=1&panes=1"], ["note", "opens=note"], ["persona", "opens=persona"], ["Dispatches", "opens=table"], ["vault", "opens=vault"], ["browser", "opens=browser"], ["shell", "opens=shell"], ["Saving", "opens=saving"], ["Skill studio in a split", "opens=skills&beside=1&panes=1"], ["welcome", "way=welcome"], ["new project", "way=create"], ["clone", "way=clone"], ["sign in", "way=signin"], ["open this project", "way=trust"], ["no workspace", "way=empty"]]) {
    const { browser, page } = await open({ query: `?theme=${theme}&${query}` });
    await see(page, state); await browser.close();
  }
  const { browser, page } = await open({ query: `?theme=${theme}&panes=1` });
  const press = async (name) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.waitForTimeout(100); await page.locator(".one-try").getByRole("button", { name, exact: true }).click(); await page.waitForTimeout(700); };
  for (const name of ["Start a chat", "New workspace", "End the chat in front"]) { await press(name); await see(page, name); await page.keyboard.press("Escape"); await page.waitForTimeout(400); }
  await press("Find in the pane"); await see(page, "find bar"); await page.keyboard.press("Escape"); await page.waitForTimeout(300);
  for (const name of ["Ended, screen kept", "Runner gone", "Key changed", "Did not come back", "Second lines in Chats, or not", "An agent started by hand in a shell", "Are empty", "Failed", "As usual", "A chat asks for a secret"]) { await press(name); await see(page, name); }
  await browser.close();
}
console.log(bad === 0 ? "PASS" : `FAIL ${bad}`);
