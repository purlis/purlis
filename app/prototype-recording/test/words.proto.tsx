// PROTOTYPE for #10723. Two ways to show a fixed word: a list of exact strings, or an id the
// compiler gave. What each does when a person's own text happens to be one of our words.
import { writeFileSync } from "node:fs";
import { it } from "vitest";
import { labels, record, strings, type Arm } from "./arms";

const OUT = `${process.cwd()}/prototype-recording/out`;
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));

it("a person's text that is one of our words", async () => {
  const save = labels.find((one) => one.text === "Cancel") ?? labels[0];
  const said: Record<string, unknown> = {
    words: strings.size,
    ids: labels.length,
    byTag: Object.fromEntries(
      ["Button", "h1", "h2", "h3", "label", "MenuItem", "p", "span"].map((tag) => [
        tag,
        labels.filter((one) => one.tag === tag).length,
      ]),
    ),
  };
  for (const arm of ["ours-exact", "ours-ids"] as Arm[]) {
    document.body.innerHTML = `
      <button data-fixed="${save.id}">${save.text}</button>
      <span class="pane-name" id="chat">${save.text}</span>
      <code class="vault-value" id="secret">${[...strings][3]}</code>
      <p id="split">my password is <b>${save.text}</b> ok</p>`;
    const { events, stop } = await record(arm);
    // A chat renamed, while it records, to another of our words.
    (document.querySelector("#chat") as HTMLElement).firstChild!.nodeValue = [...strings][5];
    await wait(100);
    stop();
    const kept: string[] = [];
    const walk = (value: any): void => {
      if (value === null || typeof value !== "object") return;
      if (value.type === 3 && value.textContent?.trim()) kept.push(value.textContent);
      if (typeof value.value === "string") kept.push(`changed: ${value.value}`);
      if (value.attributes?.["data-fixed"] !== undefined)
        kept.push(`id ${value.attributes["data-fixed"]}`);
      for (const one of Object.values(value)) walk(one);
    };
    walk(events);
    said[arm] = kept;
  }
  writeFileSync(`${OUT}/words.json`, JSON.stringify(said, null, 1));
});
