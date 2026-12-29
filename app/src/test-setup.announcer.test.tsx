// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Button } from "react-aria-components";
import { announce } from "react-aria/private/live-announcer/LiveAnnouncer";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { endAnnouncer, noAnnouncerOutlivesItsFile } from "./liveAnnouncer.testkit";

const region = () => document.querySelector("body > div[data-live-announcer]");

afterEach(cleanup);

// #10916: the timer of React Aria's announcer ran after its file's environment was gone, asked
// for `document`, and failed a merge group whose every test had passed.
describe("React Aria's live announcer between tests (#10916)", () => {
  it("is started by a focused button whose press is at work", async () => {
    const { rerender } = render(<Button>Save</Button>);
    await userEvent.click(screen.getByRole("button"));
    rerender(<Button isPending>Save</Button>);
    expect(region()).not.toBeNull();
  });

  it("is gone by the next test, ended by the shared setup", () => {
    expect(region()).toBeNull();
  });
});

describe("an announcement still on its timer (#10916)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    // Outside `act`, as a press a test awaits is: React Aria announces at once only inside it.
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", false);
    announce("Saving");
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("throws once the document is gone, while its announcer lives", () => {
    vi.stubGlobal("document", undefined);
    expect(() => vi.runAllTimers()).toThrow("createElement");
  });

  it("does nothing once the announcer is ended", () => {
    endAnnouncer();
    vi.stubGlobal("document", undefined);
    expect(() => vi.runAllTimers()).not.toThrow();
  });

  it("fails the file it would outlive, and is ended there", () => {
    expect(noAnnouncerOutlivesItsFile).toThrow("started after this file's last test");
    expect(region()).toBeNull();
    expect(noAnnouncerOutlivesItsFile).not.toThrow();
  });

  // The last of this file: an announcer whose region is out of the page is never put back.
  it("does nothing where the test emptied the body", () => {
    document.body.replaceChildren();
    expect(endAnnouncer).not.toThrow();
    vi.stubGlobal("document", undefined);
    expect(() => vi.runAllTimers()).not.toThrow();
  });
});
