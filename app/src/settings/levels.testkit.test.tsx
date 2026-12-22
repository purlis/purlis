// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { Segment, SegmentedControl } from "../ui/choice/Radio";
import { levelLabels, levelRadio, levelShown, levelWords } from "./levels.testkit";

/** A level switcher as Settings draws it: levels whose names say what each edits. */
function Switcher({ at }: { at: string }) {
  return (
    <SegmentedControl aria-label="Level" defaultValue={at}>
      <Segment value="you">You</Segment>
      <Segment value="project" aria-label="Project purlis">
        Project
      </Segment>
      <Segment value="workspace" aria-label="Workspace ide">
        Workspace
      </Segment>
    </SegmentedControl>
  );
}

describe("the level testkit", () => {
  afterEach(cleanup);

  it("reads the level shown by its id, whatever it is called", () => {
    render(<Switcher at="project" />);
    expect(levelShown()).toBe("project");
  });

  it("finds a level's radio by its id, and a press on it shows that level", () => {
    render(<Switcher at="you" />);
    fireEvent.click(levelRadio("workspace"));
    expect(levelShown()).toBe("workspace");
  });

  it("reads only the switcher named Level, never another radio group", () => {
    render(
      <>
        <SegmentedControl aria-label="Theme" defaultValue="dark">
          <Segment value="dark">Dark</Segment>
        </SegmentedControl>
        <Switcher at="you" />
      </>,
    );
    expect(levelShown()).toBe("you");
    expect(levelLabels()).toEqual(["You", "Project purlis", "Workspace ide"]);
    expect(levelWords()).toEqual(["You", "Project", "Workspace"]);
  });

  it("looks only inside the element it is given", () => {
    render(
      <div data-testid="here">
        <Switcher at="workspace" />
      </div>,
    );
    expect(levelShown(screen.getByTestId("here"))).toBe("workspace");
  });
});
