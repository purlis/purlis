// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The settings row** (DS-8, #1840; the aligned form since #2919, R50–R53): on a settings page
 * the label with its help under it, the control and its Reset each in its column, at one height;
 * where the page keeps its values said once, in its header; a badge only on a row whose value is
 * kept elsewhere, the whole sentence in its tooltip; a mark on a value set at this level. The Project level's "Move to…" menu is held in `ProjectLevel.test.tsx`, where
 * the files it moves between are.
 *
 * Heights are read through the window's cascade (`cascade.testkit.ts`): jsdom lays nothing out,
 * so that a select and its Reset come out the same height on screen is `settings-row.e2e.ts`'s.
 */
import { afterEach, describe, expect, it } from "vitest";
import type { ReactNode } from "react";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { drawnWith } from "../cascade.testkit";
import { Choice, Field, SettingGroup, SettingRow, SettingsLayout } from "./components";
import { selectNamed } from "../ui/select/select.testkit";
import { Button } from "../ui/button/Button";
import { Dialog } from "../ui/dialog/Dialog";
import { Menu, MenuItem, MenuTrigger } from "../ui/menu/Menu";
import { PopoverDialog, PopoverTrigger } from "../ui/popover/Popover";

afterEach(cleanup);

const KEPT = "Kept in purlis.toml, which your team sees.";
const SAYS =
  "From purlis.local.toml, at the Project level: this machine only. purlis.toml has push, which this overrides.";

/** A group of two rows: Mode kept elsewhere than the group, with a value set here; Branch not. */
function Group() {
  return (
    <SettingGroup label="Saving" help="How far a save goes." kept={KEPT}>
      <SettingRow
        label="Mode"
        help="How far a save of the project goes."
        origin={SAYS}
        badge={{ label: "This machine", says: SAYS }}
        modified
        reset={{ label: "Reset", nothing: false, onReset: () => {} }}
        control={(ids) => (
          <Choice
            ids={ids}
            kind="select"
            options={[
              { value: "push", label: "push" },
              { value: "pr", label: "pr" },
            ]}
            value="pr"
            onValueChange={() => {}}
          />
        )}
      />
      <SettingRow
        label="Branch"
        help="The branch a save is meant to end up on."
        origin="Not set at this level, so the value beneath it is in force."
        control={(ids) => <Field ids={ids} kind="text" value="" onChange={() => {}} />}
      />
    </SettingGroup>
  );
}

/** The group on a settings page, as Settings draws it, or what else the page holds. */
function Page({ children = <Group /> }: { children?: ReactNode }) {
  return (
    <SettingsLayout
      levels={[{ id: "project", label: "Project" }]}
      level="project"
      onLevelChange={() => {}}
      groups={[{ id: "saving", label: "Saving" }]}
      group="saving"
      onGroupChange={() => {}}
      filter=""
      onFilterChange={() => {}}
    >
      {children}
    </SettingsLayout>
  );
}

const rowOf = (label: string) =>
  screen.getByLabelText(label).closest(".ui-setting-row") as HTMLElement;

describe("the page's header", () => {
  it("says where the page's values are kept once, on the line under its blurb", () => {
    render(<Page />);
    const group = screen.getByRole("region", { name: "Saving" });

    expect(within(group).getAllByText(/Kept in/)).toHaveLength(1);
    expect(within(group).getByText("How far a save goes.")).toBeVisible();
    expect(within(group).getByText(KEPT)).toBeVisible();
  });

  it("draws no line of where a value comes from under any row", () => {
    render(<Page />);

    for (const label of ["Mode", "Branch"]) {
      const row = rowOf(label);
      const lines = [...row.querySelectorAll("p")].filter(
        (one) => !one.classList.contains("sr-only"),
      );
      expect(lines.map((one) => one.textContent)).not.toContainEqual(
        expect.stringMatching(/^From |^Not set at this level|Kept in/),
      );
    }
  });

  it("still tells a screen reader where each value comes from, in the control's description", () => {
    render(<Page />);

    expect(screen.getByLabelText("Mode")).toHaveAccessibleDescription(
      `How far a save of the project goes. ${SAYS}`,
    );
    expect(screen.getByLabelText("Branch")).toHaveAccessibleDescription(
      /Not set at this level, so the value beneath it is in force\./,
    );
  });
});

describe("the badge", () => {
  it("is drawn only on the row whose value is kept elsewhere, named by its level", () => {
    render(<Page />);

    expect(
      within(rowOf("Mode")).getByText("This machine", { selector: "[data-scope=badge]" }),
    ).toBeVisible();
    expect(
      within(rowOf("Branch")).queryByText("This machine", { selector: "[data-scope=badge]" }),
    ).toBeNull();
    // Beside the name, never inside it: the control is still named by its label alone.
    expect(selectNamed("Mode")).toBeInTheDocument();
  });

  it("shows the whole sentence in its tooltip when the keyboard reaches it, and Escape hides it", async () => {
    const user = userEvent.setup();
    render(<Page />);
    const badge = within(rowOf("Mode")).getByText("This machine", {
      selector: "[data-scope=badge]",
    });

    // From the nav, the first stop on the page is the first row's badge, beside its name.
    screen.getByRole("button", { name: "Saving" }).focus();
    await user.tab();
    expect(badge).toHaveFocus();
    expect(await screen.findByRole("tooltip")).toHaveTextContent(SAYS);
    expect(badge).toHaveAccessibleDescription(SAYS);

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
  });

  it("shows its tooltip under the pointer", async () => {
    const user = userEvent.setup();
    render(<Page />);

    // The pointer comes onto the badge from the page.
    await user.hover(document.body);
    await user.hover(
      within(rowOf("Mode")).getByText("This machine", { selector: "[data-scope=badge]" }),
    );

    expect(await screen.findByRole("tooltip")).toHaveTextContent(SAYS);
  });
});

describe("a row's help (R52)", () => {
  it("is a line under each row's label, after the page's blurb and where it is kept", () => {
    render(<Page />);
    const group = screen.getByRole("region", { name: "Saving" });

    const shown = [...group.querySelectorAll("p")].filter(
      (one) => !one.classList.contains("sr-only"),
    );
    expect(shown.map((one) => one.textContent)).toEqual([
      "How far a save goes.",
      KEPT,
      "How far a save of the project goes.",
      "The branch a save is meant to end up on.",
    ]);
  });

  it("stays the control's description", () => {
    render(<Page />);

    expect(screen.getByLabelText("Branch")).toHaveAccessibleDescription(
      /^The branch a save is meant to end up on\./,
    );
  });

  it("is no stop of the keyboard: from the badge, the next is the control", async () => {
    const user = userEvent.setup();
    render(<Page />);

    screen.getByRole("button", { name: "Saving" }).focus();
    await user.tab();
    await user.tab();

    expect(selectNamed("Mode")).toHaveFocus();
    expect(screen.queryByRole("img", { name: /^About / })).toBeNull();
  });
});

describe("a form outside a settings page", () => {
  it("keeps a field's hint as a line under it, with no info mark", () => {
    render(<Group />);

    expect(screen.getByText("The branch a save is meant to end up on.")).toHaveClass(
      "ui-setting-help",
    );
    expect(screen.queryByRole("img", { name: /^About / })).toBeNull();
  });
});

describe("a Reset beside its control (#10789)", () => {
  const drawn = (state: { nothing: boolean; writing?: boolean }) =>
    render(
      <SettingRow
        label="Mode"
        reset={{ label: "Reset", ...state, onReset: () => {} }}
        control={(ids) => <Field ids={ids} kind="text" value="" onChange={() => {}} />}
      />,
    );

  it("is no stop of the keyboard with nothing to reset", () => {
    drawn({ nothing: true });
    expect(screen.getByRole("button", { name: "Reset" })).toBeDisabled();
  });

  it("is off and still a stop while the value is written", () => {
    drawn({ nothing: false, writing: true });
    const reset = screen.getByRole("button", { name: "Reset" });
    expect(reset).toBeEnabled();
    expect(reset).toHaveAttribute("aria-disabled", "true");
  });
});

describe("the modified mark", () => {
  it("is on a value set at this level, and on no other", () => {
    render(<Page />);

    expect(within(rowOf("Mode")).getByRole("img", { name: "Set at this level" })).toBeVisible();
    expect(within(rowOf("Branch")).queryByRole("img", { name: "Set at this level" })).toBeNull();
  });
});

describe("one line at one height", () => {
  it("draws the select, the field and the row's ⋯ each one control tall, from the tokens", () => {
    render(<Page />);

    expect(drawnWith(screen.getByLabelText("Mode"), "block-size")).toBe("var(--size-control)");
    // The box is the field family's: its box is a control tall (#2905).
    const branch = screen.getByLabelText("Branch").parentElement as Element;
    expect(drawnWith(branch, "block-size")).toBe("var(--size-control)");
    expect(drawnWith(screen.getByRole("button", { name: "More for Mode" }), "block-size")).toBe(
      "var(--size-control)",
    );
  });

  it("puts the label, the control and the ⋯ in the row's columns, every control at one x", () => {
    render(<Page />);
    const row = rowOf("Mode");

    const name = row.querySelector(".ui-setting-name") as HTMLElement;
    expect(within(name).getByText("Mode")).toBeInTheDocument();
    const control = row.querySelector(".ui-setting-control") as HTMLElement;
    expect(selectNamed("Mode", control)).toBeInTheDocument();
    const act = row.querySelector(".ui-setting-act") as HTMLElement;
    expect(within(act).getByRole("button", { name: "More for Mode" })).toBeInTheDocument();
    expect(drawnWith(row, "display")).toBe("grid");
    expect(drawnWith(row, "grid-template-columns")).toBe("minmax(180px, 38%) minmax(0, 1fr) 64px");
  });
});

describe("what a page opens over itself (#10937)", () => {
  const token = (
    <SettingRow
      label="Token"
      help="A token of your account."
      control={(ids) => <Field ids={ids} kind="text" value="" onChange={() => {}} />}
    />
  );
  /** The page's row: its label in one column, and a last column for its actions. */
  const inColumns = (row: Element) => row.querySelector(".ui-setting-act") !== null;
  const tokenRow = async () =>
    (await screen.findByLabelText("Token")).closest(".ui-setting-row") as HTMLElement;

  it("draws the page's own row in the page's columns", async () => {
    render(<Page>{token}</Page>);

    expect(inColumns(await tokenRow())).toBe(true);
  });

  // Each is drawn elsewhere in the document, where none of the page's styles reach.
  const opened: [string, ReactNode][] = [
    [
      "dialog",
      <Dialog key="dialog" title="Sign in with a token" onClose={() => {}}>
        {token}
      </Dialog>,
    ],
    [
      "popover",
      <PopoverTrigger key="popover" defaultOpen>
        <Button>Open</Button>
        <PopoverDialog aria-label="Sign in">{token}</PopoverDialog>
      </PopoverTrigger>,
    ],
    [
      "menu",
      <MenuTrigger key="menu" defaultOpen>
        <Button>Open</Button>
        <Menu aria-label="Sign in">
          <MenuItem id="token" textValue="Token">
            {token}
          </MenuItem>
        </Menu>
      </MenuTrigger>,
    ],
  ];

  it.each(opened)("draws a row in a %s as a form's anywhere, never the page's", async (_, open) => {
    render(<Page>{open}</Page>);
    const row = await tokenRow();

    expect(row.closest(".ui-settings-page")).toBeNull();
    expect(inColumns(row)).toBe(false);
    // Its help is a line under the label and the control, not beside them under the label.
    const line = row.querySelector(".ui-setting-line") as HTMLElement;
    expect(line.querySelector(".ui-setting-help")).toBeNull();
    expect(row.querySelector(".ui-setting-help")).toHaveTextContent("A token of your account.");
  });
});
