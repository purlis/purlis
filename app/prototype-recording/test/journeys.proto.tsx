// PROTOTYPE for #10723. Question 2: three journeys, each kept twice at the same time, as the
// masked recording and as the closed list of steps, with what was really done beside them.
import { writeFileSync } from "node:fs";
import { it } from "vitest";
import { act, render } from "@testing-library/react";
import App from "../../src/App";
import { asked, core, refuse, say } from "../src/core";
import { find, log, press, type, wait } from "../src/drive";
import { steps } from "../src/steps";
import { namedWords } from "../words";
import { labels, record } from "./arms";

const journey = process.env.ARM || "setup";
const OUT = `${process.cwd()}/prototype-recording/out`;
const pause = (ms: number) => act(async () => void (await wait(ms)));
const hit = (what: string | RegExp, think = 300) =>
  act(async () => void (await press(what, think)));
const done = (what: string) => log.push(`(${what})`);

const JOURNEYS: Record<string, () => Promise<void>> = {
  async setup() {
    done("hesitates over the four doors for 4 s");
    await pause(4000);
    done("wrong turn: the forge door, then back");
    await hit("Get a project from your forge");
    await pause(1500);
    await hit("Back");
    await hit("Create a project");
    done("dead press: Create project is off until a name is typed");
    await hit("Create project");
    await pause(1000);
    const name = document.querySelector<HTMLInputElement>("main input:not([type=radio]),input[type=text]");
    if (name !== null) await act(async () => void (await type(name, "invoices")));
    done("the first try is refused");
    refuse.next = "A folder called invoices is already there";
    await hit("Create project");
    await pause(2500);
    await hit("Create project");
    await pause(1500);
  },
  async chat() {
    await hit("New chat");
    done("hesitates between personas for 5 s");
    await pause(5000);
    await hit("steward");
    await hit("No persona");
    done("the first start is refused");
    refuse.next = "claude is not signed in";
    await hit("Start chat");
    await pause(2500);
    await hit("Start chat");
    await pause(1500);
  },
  async setting() {
    done("opens Settings");
    await act(async () => say("settings-asked"));
    await pause(1500);
    done("looks for the theme in two wrong places first");
    for (const one of ["Repos", "Extensions", "Appearance"]) {
      const row = find(one, "[aria-label=Settings] button,[aria-label=Settings] a,[aria-label=Settings] [role=tab]");
      if (row !== undefined) await act(async () => void (await press(row, 300)));
      else log.push(`NOT FOUND ${one}`);
      await pause(1200);
    }
    done("opens the theme's list, reads it for 4 s, picks one");
    await hit("not set — the project's pick");
    await pause(4000);
    const options = [...document.querySelectorAll<HTMLElement>("[role=option]")];
    log.push(`(the list: ${options.map((one) => one.textContent).join(", ")})`);
    if (options[1] !== undefined) await act(async () => void (await press(options[1], 300)));
    await pause(1500);
  },
};

it(`journey: ${journey}`, async () => {
  window.matchMedia ??= ((media: string) => ({
    matches: false,
    media,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
  })) as never;
  core({ scene: journey === "setup" ? "setup" : "project", chats: 4 });
  render(<App />);
  await pause(1500);

  const words = namedWords(`${process.cwd()}/src`);
  const idOf = (el: Element) =>
    el.getAttribute("data-fixed") ??
    el.querySelector("[data-fixed]")?.getAttribute("data-fixed") ??
    undefined;
  /** By an id the compiler gave now, or by a word a build could give one to (marked ~). */
  const nameOf = (el: Element): string | undefined => {
    const id = idOf(el);
    if (id !== undefined) return labels[Number(id)]?.text;
    const own = el.getAttribute("aria-label") ?? (el.textContent ?? "").trim();
    return words.has(own) ? `${own}~` : undefined;
  };
  const list = steps(nameOf);
  const { events, stop } = await record("ours-ids");
  await JOURNEYS[journey]();
  await pause(800);
  stop();
  list.stop();

  const controls = [...document.querySelectorAll("button,h1,h2,h3,[role=tab],[role=option],[role=radio]")]
    .filter((one) => one.closest("[hidden],[inert]") === null);
  writeFileSync(
    `${OUT}/journey-${journey}.json`,
    JSON.stringify(
      {
        journey,
        did: log,
        steps: list.list.map((one) => `${one.gap}: ${one.said}`),
        named: {
          controls: controls.length,
          byIdNow: controls.filter((one) => idOf(one) !== undefined).length,
          byAnyWordOfOurs: controls.filter((one) => nameOf(one) !== undefined).length,
          unnamed: controls
            .filter((one) => nameOf(one) === undefined)
            .map((one) => one.getAttribute("aria-label") ?? one.textContent ?? "")
            .slice(0, 60),
        },
        asked: [...new Set(asked)].slice(-12),
        buttons: controls.map((one) => (one.getAttribute("aria-label") ?? one.textContent ?? "").slice(0, 60)),
        events: events.length,
        bytes: JSON.stringify(events).length,
      },
      null,
      1,
    ),
  );
  writeFileSync(`${OUT}/recording-${journey}.json`, JSON.stringify(events));
});
