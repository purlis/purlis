// PROTOTYPE for #10723. What can be pressed on a screen, to write the journeys by.
import { writeFileSync } from "node:fs";
import { it } from "vitest";
import { act, render } from "@testing-library/react";
import App from "../../src/App";
import { asked, core } from "../src/core";
import { press, log } from "../src/drive";

const pause = (ms: number) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));

it("looks", async () => {
  window.matchMedia ??= ((media: string) => ({
    matches: false,
    media,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
  })) as never;
  const steps = (process.env.MODE_WORDS ?? "").split(">").filter((one) => one !== "");
  core({ scene: process.env.ARM === "setup" ? "setup" : "project", chats: 3 });
  render(<App />);
  await pause(1500);
  const said: string[] = [];
  const look = (after: string) => {
    said.push(`## ${after}`);
    for (const one of document.querySelectorAll(
      "h1,h2,h3,button,[role=tab],[role=menuitem],[role=option],[role=radio],input,textarea,[role=dialog]",
    )) {
      const id = one.closest("[data-fixed]") ?? one.querySelector("[data-fixed]");
      const words = one.getAttribute("aria-label") ?? one.textContent ?? "";
      said.push(
        `${one.tagName.toLowerCase()}${one.getAttribute("role") ? `[${one.getAttribute("role")}]` : ""} ${words.slice(0, 70)}${id === null ? "" : " #"}${one.hasAttribute("disabled") ? " (disabled)" : ""}`,
      );
    }
  };
  look("start");
  for (const step of steps) {
    await act(async () => void (await press(step, 10)));
    await pause(500);
    look(step);
  }
  writeFileSync(
    `${process.cwd()}/prototype-recording/out/look-${process.env.ARM}.txt`,
    [...said, "## log", ...log, "## asked", [...new Set(asked)].join(" ")].join("\n"),
  );
});
