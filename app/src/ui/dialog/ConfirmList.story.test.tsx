// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { composeStories } from "@storybook/react-vite";
import { cleanup, render, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { afterEach, describe, it } from "vitest";
import * as stories from "./ConfirmList.stories";

/**
 * **The confirm list's stories, walked in jsdom** as `npm run test:stories` walks them in a
 * browser, so what their `play` holds is seen to fail and pass where no browser runs. The
 * stories that need a layout (the seven-item box and its scrolling, group heads in sight, twice
 * the text) run only in the browsers.
 */
const composed = composeStories(stories);
type Composed = (typeof composed)[keyof typeof composed];

afterEach(cleanup);

/** Draws `Story` and walks its `play`, with what a story's run hands it. */
async function walk(Story: Composed) {
  await Story.load();
  const { container } = render(<Story />);
  await Story.play?.({
    canvasElement: container,
    canvas: within(container),
    userEvent: userEvent.setup(),
  } as unknown as Parameters<NonNullable<Composed["play"]>>[0]);
}

describe("the confirm list's stories (#8118)", () => {
  it("a_put_away_list_shows_what_goes_and_what_stays", () => walk(composed.BulkPutAwayList));
  it("a_disk_pressure_review_reads_both_branch_fates_and_the_unmeasured_summary", async () => {
    await walk(composed.DiskPressureReview);
    cleanup();
    await walk(composed.OneGoesOneStays);
  });
  it("a_list_with_nothing_going_offers_no_main_act", () => walk(composed.NothingGoes));
  it("the_main_button_waits_for_its_answer", async () => {
    await walk(composed.WaitsForItsAnswer);
    cleanup();
    await walk(composed.ClosesWhileTheAnswerIsOut);
  });
  it("a_changed_item_is_marked", () => walk(composed.ChangedItems));
  it("group_heads_are_named_and_the_keys_pass_over_them", () => walk(composed.GroupHeads));
  it("each_size_slot_state_reads_its_words_and_its_name", () => walk(composed.SizeSlots));
  it("a_closed_confirm_list_returns_focus_to_its_opener_then_its_tile_then_the_list", async () => {
    await walk(composed.ReturnsToItsOpener);
    cleanup();
    await walk(composed.ReturnsToItsTile);
    cleanup();
    await walk(composed.ReturnsToTheList);
  });
  it("focus_lands_on_a_named_element_after_every_dialog", () =>
    walk(composed.FocusLandsOnANamedElement));
});
