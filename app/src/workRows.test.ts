// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import {
  cappedSaid,
  chatSaid,
  chatShows,
  emptySaid,
  keySaid,
  milestoneSaid,
  repoSaid,
  rowsShown,
  unreadSaid,
  updatedSaid,
  visibilitySaid,
} from "./workRows";
import { CAPPED_WORK, NO_WORK, SOME_WORK, UNREAD_WORK, workRow } from "./workRows.fixtures";

describe("what the Work view says of its model (W6, #737)", () => {
  it("shows one state's rows, in the model's order", () => {
    expect(rowsShown(SOME_WORK, "open").map((row) => row.title)).toEqual([
      "Port the picker",
      "Fix the sign-in page",
      "Tabs keep their order",
    ]);
    expect(rowsShown(SOME_WORK, "closed").map((row) => row.title)).toEqual([
      "Drop the old setting",
    ]);
  });

  it("says 200 of N where the cap left items out, and nothing where it holds them all", () => {
    expect(cappedSaid(CAPPED_WORK, "open")).toBe("200 of 431");
    expect(cappedSaid(CAPPED_WORK, "closed")).toBe("200 of 250");
    expect(cappedSaid(SOME_WORK, "open")).toBeUndefined();
  });

  it("names a repo and an item as their people do", () => {
    expect(repoSaid("github:github.com/acme/api")).toBe("acme/api");
    expect(repoSaid("gitlab:gitlab.example.com/team/app")).toBe("team/app");
    expect(keySaid(workRow(12))).toBe("acme/api#12");
    const epic = workRow(5, {
      key: "gitlab:gitlab.example.com/team&5",
      repo: "gitlab:gitlab.example.com/team",
      kind: "epic",
    });
    expect(keySaid(epic)).toBe("team&5");
  });

  it("says unknown visibility as unknown, never as private or public", () => {
    expect(visibilitySaid(null)).toBe("visibility unknown");
    expect(visibilitySaid(null)).not.toMatch(/private|public/);
    expect(visibilitySaid("internal")).toBe("internal");
    expect(visibilitySaid("private")).toBe("private");
  });

  it("says a milestone with its due day, and the day an item last changed", () => {
    expect(milestoneSaid(SOME_WORK.rows[0])).toBe("1.0, due 2026-12-20");
    expect(milestoneSaid(workRow(1, { milestone: { title: "Later", due: null } }))).toBe("Later");
    expect(milestoneSaid(workRow(1))).toBe("");
    expect(updatedSaid("2026-12-03T09:30:00Z")).toBe("2026-12-03");
  });

  it("names a linked chat, and shows only one this app has open", () => {
    const [open] = SOME_WORK.rows[0].chats;
    const [gone] = SOME_WORK.rows[1].chats;
    expect(chatSaid(open)).toBe("Port the picker (port-the-picker)");
    expect(chatShows(open)).toBe(true);
    expect(chatSaid(gone)).toBe("a chat not open here");
    expect(chatShows(gone)).toBe(false);
  });

  it("says which repos the forge hasn't answered for yet", () => {
    expect(unreadSaid([])).toBeUndefined();
    expect(unreadSaid(["github:github.com/acme/api"])).toMatch(
      /^Not read from the forge yet: acme\/api\./,
    );
    expect(
      unreadSaid([
        "github:github.com/acme/api",
        "github:github.com/acme/web",
        "gitlab:x.example/t/a",
      ]),
    ).toMatch(/acme\/api, acme\/web and t\/a\./);
  });

  it("tells an unread tracker from an empty one", () => {
    expect(emptySaid(UNREAD_WORK).headline).toBe("Not read from the forge yet");
    expect(emptySaid(NO_WORK).headline).toBe("No issues in this workspace's repos");
  });
});
