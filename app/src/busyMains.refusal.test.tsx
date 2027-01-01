// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState, type ReactElement } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { ChatAsk } from "./ChatAsk";
import { DeleteWorkspace } from "./DeleteWorkspace";
import { useFixForm, type Fixer } from "./Doctor";
import type { IdentityRefused } from "./GitIdentityForm";
import { Dialog } from "./ui/dialog/Dialog";
import { RemovePersona } from "./RemovePersona";
import { TaskEndAsk, TaskEndConfirm, type TaskEndAsked } from "./TaskEnd";
import { LeaveQuestion } from "./UnsavedWorkQuestion";
import { WorkspaceWriteDialog } from "./WorkspaceWrites";

afterEach(() => {
  cleanup();
  clearMocks();
});

const none = () => undefined;
const REFUSED = "The core said no.";

/**
 * **A main action whose busy flag comes from its parent keeps the keyboard through a refusal**
 * (#9850, after #9835): pressed from the keyboard, it says it is at work and keeps the focus, a
 * second press asks nothing more, and once the core refuses, the refusal is said and the
 * keyboard is still on the answer that was pressed.
 *
 * Each dialog is drawn by {@link Parent}, which holds its busy flag and refusal as the window
 * does: the press sets it busy and is counted, and {@link Parent}'s `refuse` ends the work with
 * the core's sentence.
 */
type Drawn = { busy: boolean; trouble?: string; press: () => void };

/** Each press the dialog made, as the window would be asked. */
const pressed = vi.fn();
let refuse: () => void = none;
/** Where {@link Parent} hands over how the core refuses: outside the component, so nothing
 *  inside it writes a variable of the module's. */
const ready = (refused: () => void) => {
  refuse = refused;
};

function Parent({
  draw,
  onReady = ready,
}: {
  draw: (drawn: Drawn) => ReactElement;
  onReady?: (refuse: () => void) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [trouble, setTrouble] = useState<string>();
  useEffect(() => {
    onReady(() => {
      setBusy(false);
      setTrouble(REFUSED);
    });
  }, [onReady]);
  return draw({
    busy,
    trouble,
    press: () => {
      pressed();
      setBusy(true);
      setTrouble(undefined);
    },
  });
}

/** Presses `name` from the keyboard, twice while it works, and has the core refuse. */
async function pressedAndRefused(name: string, working: string = name) {
  pressed.mockClear();
  const answer = await screen.findByRole("button", { name });
  act(() => answer.focus());
  await waitFor(() => expect(answer).toHaveFocus());
  await userEvent.keyboard("{Enter}");
  const busy = await screen.findByRole("button", { name: working });
  expect(busy).toHaveAttribute("aria-disabled", "true");
  expect(busy).toHaveAttribute("aria-busy", "true");
  expect(busy).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  expect(pressed).toHaveBeenCalledTimes(1);

  act(() => refuse());
  expect(await screen.findByRole("alert")).toHaveTextContent(REFUSED);
  expect(screen.getByRole("button", { name })).toHaveFocus();
}

const asked = (busy: boolean, trouble: string | undefined): TaskEndAsked => ({
  session: 4,
  name: "steward 3",
  working: true,
  no_report: null,
  below: [],
  stopping: false,
  reported: false,
  can_merge: null,
  any_can_merge: null,
  belowToo: false,
  busy,
  trouble,
});

describe("a busy main action given by its parent, through a refusal (#9850)", () => {
  it("ChatAsk keeps the keyboard on its answer", async () => {
    render(
      <Parent
        draw={({ busy, trouble, press }) => (
          <ChatAsk
            title="Forget this chat?"
            says="It goes from the list."
            answer="Forget"
            busy={busy}
            trouble={trouble}
            onAnswer={press}
            onCancel={none}
          />
        )}
      />,
    );
    await pressedAndRefused("Forget");
  });

  it("TaskEndAsk keeps the keyboard on Stop and get its report", async () => {
    render(
      <Parent
        draw={({ busy, trouble, press }) => (
          <TaskEndAsk
            asked={asked(busy, trouble)}
            onBelow={none}
            onAnswer={press}
            onCancel={none}
          />
        )}
      />,
    );
    await pressedAndRefused("Stop and get its report");
  });

  it("TaskEndAsk keeps the keyboard on Close now", async () => {
    render(
      <Parent
        draw={({ busy, trouble, press }) => (
          <TaskEndAsk
            asked={asked(busy, trouble)}
            onBelow={none}
            onAnswer={press}
            onCancel={none}
          />
        )}
      />,
    );
    await pressedAndRefused("Close now");
  });

  it("TaskEndConfirm, in place, keeps the keyboard on its answer", async () => {
    render(
      <Parent
        draw={({ busy, trouble, press }) => (
          <TaskEndConfirm
            says="Close steward 3?"
            answer="Close it"
            busy={busy}
            trouble={trouble}
            onAnswer={press}
            onKeep={none}
          />
        )}
      />,
    );
    await pressedAndRefused("Close it");
  });

  for (const answer of ["Save and leave", "Discard and leave"])
    it(`the unsaved work question keeps the keyboard on ${answer}`, async () => {
      render(
        <Parent
          draw={({ busy, trouble, press }) => (
            <LeaveQuestion
              names={["notes.md"]}
              busy={busy}
              refused={trouble}
              onKeep={none}
              onDiscard={press}
              onSave={press}
            />
          )}
        />,
      );
      await pressedAndRefused(answer);
    });

  it("Move to Trash keeps the keyboard on it", async () => {
    const at = { workspace: "alpha", repo: "", piece: null, path: "notes/plan.md" };
    render(
      <Parent
        draw={({ busy, trouble, press }) => (
          <WorkspaceWriteDialog
            asking={{
              does: { verb: "trashWorkspaceEntry", at, folder: false, touchedBy: [] },
              busy,
              trouble,
            }}
            onName={none}
            onGoOn={none}
            onTrash={press}
            onClose={none}
          />
        )}
      />,
    );
    await pressedAndRefused("Move to Trash", "Deleting…");
  });

  it("Delete persona keeps the keyboard on it", async () => {
    render(
      <Parent
        draw={({ busy, trouble, press }) => (
          <RemovePersona
            persona="ops"
            deleting={busy}
            trouble={trouble}
            onDelete={press}
            onCancel={none}
          />
        )}
      />,
    );
    await pressedAndRefused("Delete persona", "Deleting…");
  });

  it("Delete workspace keeps the keyboard on it", async () => {
    mockIPC(() => null);
    render(
      <Parent
        draw={({ busy, trouble, press }) => (
          <DeleteWorkspace
            workspace="alpha"
            atRisk={[]}
            deleting={busy}
            refusal={trouble === undefined ? undefined : { said: trouble, at_risk: [] }}
            onDelete={press}
            onCancel={none}
          />
        )}
      />,
    );
    await pressedAndRefused("Delete workspace", "Deleting…");
  });
});

/**
 * **Of two answers, only the one pressed says it is busy** (#9906, after #9835): both are
 * unavailable while it works, but `aria-busy`, and the words it is at work, go on the pressed
 * one alone. Pressed again after a refusal, the other one says it instead.
 */
async function onlyThePressedIsBusy(first: string, other: string) {
  const one = await screen.findByRole("button", { name: first });
  const two = screen.getByRole("button", { name: other });
  await userEvent.click(one);
  await waitFor(() => expect(one).toHaveAttribute("aria-busy", "true"));
  expect(one).toHaveAttribute("aria-disabled", "true");
  expect(two).toHaveAttribute("aria-disabled", "true");
  expect(two).not.toHaveAttribute("aria-busy", "true");

  act(() => refuse());
  expect(await screen.findByRole("alert")).toHaveTextContent(REFUSED);
  await userEvent.click(two);
  await waitFor(() => expect(two).toHaveAttribute("aria-busy", "true"));
  expect(one).toHaveAttribute("aria-disabled", "true");
  expect(one).not.toHaveAttribute("aria-busy", "true");
}

describe("a question with two answers says only the pressed one is busy (#9906)", () => {
  for (const [first, other] of [
    ["Stop and get its report", "Close now"],
    ["Close now", "Stop and get its report"],
  ])
    it(`TaskEndAsk: ${first} pressed`, async () => {
      render(
        <Parent
          draw={({ busy, trouble, press }) => (
            <TaskEndAsk
              asked={asked(busy, trouble)}
              onBelow={none}
              onAnswer={press}
              onCancel={none}
            />
          )}
        />,
      );
      await onlyThePressedIsBusy(first, other);
    });

  for (const [first, other] of [
    ["Save and leave", "Discard and leave"],
    ["Discard and leave", "Save and leave"],
  ])
    it(`the unsaved work question: ${first} pressed`, async () => {
      render(
        <Parent
          draw={({ busy, trouble, press }) => (
            <LeaveQuestion
              names={["notes.md"]}
              busy={busy}
              refused={trouble}
              onKeep={none}
              onDiscard={press}
              onSave={press}
            />
          )}
        />,
      );
      await onlyThePressedIsBusy(first, other);
    });
});

/**
 * **The git identity form's Set identity keeps the keyboard through its own send** (#9850's
 * review). Its fixer counts the form's own send as a fix at work, as the Doctor's and an alert's
 * do; the form must not be disabled by that, only by another fix. {@link Identity} draws the form
 * as `useFixForm` does, with a fixer that is busy while its send waits on {@link answer}.
 */
let answer: (refused: IdentityRefused) => void = none;
const answered = (given: (refused: IdentityRefused) => void) => {
  answer = given;
};

function Identity({
  inADialog,
  onAnswer = answered,
}: {
  inADialog: boolean;
  onAnswer?: (given: (refused: IdentityRefused) => void) => void;
}) {
  const [busy, setBusy] = useState(false);
  const fixer: Fixer = {
    apply: none,
    busy,
    identity: async () => {
      pressed();
      setBusy(true);
      const refused = await new Promise<IdentityRefused>((done) => onAnswer(done));
      setBusy(false);
      return refused;
    },
    identityNow: () => Promise.resolve({ name: "", email: "" }),
  };
  const { press, form } = useFixForm("git-identity", fixer);
  const opened = useRef(false);
  // Opened once, as its Fix button would open it: what is set is read, then the form is drawn.
  useEffect(() => {
    if (opened.current) return;
    opened.current = true;
    press();
  }, [press]);
  return inADialog ? (
    <Dialog onClose={none} title="Doctor">
      {form}
    </Dialog>
  ) : (
    <>{form}</>
  );
}

describe("the git identity form's own send, through a refusal (#9850)", () => {
  for (const inADialog of [true, false])
    it(`keeps the keyboard on Set identity ${inADialog ? "in a dialog" : "on its own"}`, async () => {
      pressed.mockClear();
      render(<Identity inADialog={inADialog} />);
      const form = await screen.findByRole("form", { name: "Git identity" });
      const name = within(form).getByLabelText("Name");
      const email = within(form).getByLabelText("Email");
      await waitFor(() => expect(name).toHaveFocus());
      await userEvent.type(name, "Ann", { skipClick: true });
      act(() => email.focus());
      await userEvent.type(email, "nope", { skipClick: true });

      const set = screen.getByRole("button", { name: "Set identity" });
      act(() => set.focus());
      await waitFor(() => expect(set).toHaveFocus());
      await userEvent.keyboard("{Enter}");
      const busy = await screen.findByRole("button", { name: "Setting…" });
      expect(busy).not.toBeDisabled();
      expect(busy).toHaveAttribute("aria-disabled", "true");
      expect(busy).toHaveAttribute("aria-busy", "true");
      expect(busy).toHaveFocus();
      await userEvent.keyboard("{Enter}");
      expect(pressed).toHaveBeenCalledTimes(1);

      act(() => answer({ name: [], email: ["That does not look like an email."] }));
      // The keyboard goes to the field the core refused, never to the page.
      await waitFor(() => expect(email).toHaveAccessibleDescription(/does not look like an email/));
      await waitFor(() => expect(email).toHaveFocus());
      expect(screen.getByRole("button", { name: "Set identity" })).not.toBeDisabled();
    });
});
