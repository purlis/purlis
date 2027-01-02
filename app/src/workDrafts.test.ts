// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import {
  forgetWorkDrafts,
  savedOf,
  sendWorkDraft,
  setWorkDraft,
  workDraft,
  workDraftId,
} from "./workDrafts";
import { PICKER_DETAIL, SOME_WORK } from "./workRows.fixtures";

afterEach(forgetWorkDrafts);

const ID = workDraftId("/plane", "alpha", SOME_WORK.rows[0].key);

const started = (body: string) => {
  const from = { body: "was", labels: "ui, picker", milestone: "3" };
  return {
    row: SOME_WORK.rows[0],
    read: PICKER_DETAIL,
    draft: { ...from, body },
    from,
    milestone: "1.0",
  };
};

describe("the answer to a save", () => {
  it("leaves alone an edit that did not send it", () => {
    setWorkDraft(ID, started("first"));
    const answer = sendWorkDraft(ID);
    setWorkDraft(ID, started("second"));

    answer?.saved({ ...PICKER_DETAIL.item, body: "first" }, []);

    expect(workDraft(ID)?.draft.body).toBe("second");
    // The write landed all the same, and what it saved is known.
    expect(savedOf(ID)?.body).toBe("first");
  });

  it("puts a refusal on no edit but the one that sent it", () => {
    setWorkDraft(ID, started("first"));
    const answer = sendWorkDraft(ID);
    setWorkDraft(ID, started("second"));

    answer?.refused("403");

    expect(workDraft(ID)?.trouble).toBeUndefined();
  });
});
