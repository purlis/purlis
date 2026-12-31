// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **Which Settings pages tell that a person got stuck** (#10805). */
import { describe, expect, it } from "vitest";
import { SETTINGS_GROUPS } from "./catalogue";
import { FOUND_PAGE } from "./components";
import { screenOf, TOLD_PAGES } from "./gettingStuck";

const pages = Object.values(SETTINGS_GROUPS).flat();

describe("the Settings pages that are told", () => {
  it("are pages there are", () => {
    const ids = new Set(pages.map((one) => one.id));
    expect([...TOLD_PAGES].filter((id) => !ids.has(id))).toEqual([]);
  });

  it("hold none that widens what chats may reach, nor one about a vault, the sandbox or a permission", () => {
    expect(pages.filter((one) => one.widensReach && TOLD_PAGES.has(one.id))).toEqual([]);
    const forbidden =
      /sandbox|vault|secret|policy|grant|permission|account|profile|harness|forge|lock|phone|pool|report|send|source/i;
    expect([...TOLD_PAGES].filter((id) => forbidden.test(id))).toEqual([]);
  });

  it("hold no page a person has not put there, nor what a search found", () => {
    // This machine lists the projects a person approved, each with its Revoke.
    for (const page of [
      "you.machine",
      "project.a-page-to-come",
      "project.sandbox",
      "project.policy",
      FOUND_PAGE,
    ])
      expect(screenOf(page)).toBeUndefined();
    expect(screenOf("you.theme")).toBe("settings");
  });
});
