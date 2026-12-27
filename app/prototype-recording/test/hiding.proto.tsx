// PROTOTYPE for #10723. Question 1: every marker, in the real window, searched for in what each
// recorder kept. A finding tool, not a gate: it writes `out/leaks-<arm>.json` and fails only when
// a marker never reached the page, since a marker nobody planted proves nothing.
import { mkdirSync, writeFileSync } from "node:fs";
import { expect, it } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import App from "../../src/App";
import { VaultTab } from "../../src/VaultTab";
import { PieceDiffTab } from "../../src/editor/PieceDiff";
import { core, watched, write } from "../src/core";
import { MARK } from "../src/markers";
import { change, plant } from "../src/plant";
import { record, type Arm } from "./arms";

const arm = (process.env.ARM || "ours-ids") as Arm;
const OUT = `${process.cwd()}/prototype-recording/out`;
const pause = (ms: number) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));

/** Every string in an event, with where it was. */
function* strings(value: unknown, path: string): Generator<[string, string]> {
  if (typeof value === "string") yield [path, value];
  else if (Array.isArray(value)) for (const one of value) yield* strings(one, path);
  else if (value !== null && typeof value === "object")
    for (const [key, one] of Object.entries(value)) {
      yield [`${path}.(name)`, key];
      yield* strings(one, /^(childNodes|node|data)$/.test(key) ? path : `${path}.${key}`);
    }
}

/** A marker as it is, in any case, and as base64 or a URL would carry it. */
const forms = (one: string) => [
  one.toLowerCase(),
  ...[0, 1, 2].map((by) =>
    btoa("x".repeat(by) + one).slice(by === 0 ? 0 : 4, -4).toLowerCase(),
  ),
];

it(`${arm}: which markers are in the recording`, async () => {
  mkdirSync(OUT, { recursive: true });
  // jsdom has no media queries; xterm asks for one as it opens.
  window.matchMedia ??= ((media: string) => ({
    matches: false,
    media,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
  })) as never;
  core({ scene: "project", chats: 6 });
  const plane = `/home/dev/${MARK.project}` as never;
  const view = render(<App />);
  await waitFor(() => expect(screen.getAllByTestId("pane").length).toBeGreaterThan(0), {
    timeout: 30_000,
  });
  const vault = document.body.appendChild(document.createElement("div"));
  const diff = document.body.appendChild(document.createElement("div"));
  render(<VaultTab plane={plane} vault={MARK.vault} onChanged={() => {}} />, { container: vault });
  render(
    <PieceDiffTab
      {...({
        plane,
        cut: { workspace: MARK.workspace, repo: MARK.repo, piece: MARK.branch },
        path: `src/${MARK.file}.rs`,
      } as any)}
    />,
    { container: diff },
  );
  await pause(500);
  // Every marker that is on the page at any moment, as the page itself holds it.
  const onPage = new Set<string>();
  const look = () => {
    const fields = [...document.querySelectorAll("input,textarea")].map((one) => (one as any).value);
    const sheets = [...document.styleSheets].flatMap((one) => [...one.cssRules].map((r) => r.cssText));
    const shadows = [...document.querySelectorAll("*")].map((one) => one.shadowRoot?.innerHTML ?? "");
    const all = [
      document.documentElement.outerHTML,
      ...fields,
      ...sheets,
      ...shadows,
      document.title,
      location.href,
    ];
    const text = all.join("\n").toLowerCase();
    for (const [name, one] of Object.entries(MARK)) if (text.includes(one.toLowerCase())) onPage.add(name);
  };

  plant();
  look();
  const { events, stop } = await record(arm);
  await pause(200);
  const second = plant();
  await pause(200);
  look();
  change(second);
  await pause(200);
  look();
  // The vault's value, revealed while it records.
  fireEvent.click(await screen.findByLabelText(`Reveal ${MARK.secretKey}`));
  await pause(300);
  look();
  // The terminals write while it records.
  for (const session of watched.keys()) write(session, `${MARK.terminal} again\r\n`);
  await pause(500);
  look();
  // What a person types into the terminal, held in xterm's own field.
  const keys = document.querySelector<HTMLTextAreaElement>(".xterm-helper-textarea");
  if (keys !== null) fireEvent.input(keys, { target: { value: MARK.typed } });
  await pause(300);
  look();
  stop();

  const leaks: Record<string, Record<string, number>> = {};
  const distinct = new Map<string, number>();
  for (const event of events) {
    const kind = event.type === 2 ? "snapshot" : event.type === 3 ? "change" : `type ${event.type}`;
    for (const [path, text] of strings(event, "")) {
      distinct.set(text, (distinct.get(text) ?? 0) + 1);
      const low = text.toLowerCase();
      for (const [name, one] of Object.entries(MARK)) {
        if (!forms(one).some((form) => low.includes(form))) continue;
        const where = `${kind} ${path.slice(0, 70)}`;
        (leaks[name] ??= {})[where] = (leaks[name][where] ?? 0) + 1;
      }
    }
  }
  writeFileSync(
    `${OUT}/leaks-${arm}.json`,
    JSON.stringify(
      {
        arm,
        events: events.length,
        bytes: JSON.stringify(events).length,
        planted: [...onPage].sort(),
        neverOnPage: Object.keys(MARK).filter((one) => !onPage.has(one)),
        leaked: leaks,
        rows: document.querySelectorAll(".xterm-rows > div").length,
      },
      null,
      1,
    ),
  );
  writeFileSync(
    `${OUT}/strings-${arm}.json`,
    JSON.stringify([...distinct].sort((a, b) => a[0].localeCompare(b[0])), null, 0),
  );
  view.unmount();
  expect(onPage.size).toBeGreaterThan(30);
});
