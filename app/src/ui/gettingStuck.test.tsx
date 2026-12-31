// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **Where a person gets stuck** (#10805): what a listed screen tells, and what nothing tells. */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen as page } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { useRef, useState, type ReactNode } from "react";
import { commands, type UsageDataScreen } from "../bindings";
import { Button, ToggleButton } from "./button/Button";
import { AlertDialog, Dialog } from "./dialog/Dialog";
import { TextField } from "./field/Field";
import { ANSWERED_MS, GettingStuck, NEVER_TOLD, WAY_OUT, WITHIN_MS } from "./gettingStuck";

let told: string[] = [];

beforeEach(() => {
  told = [];
  vi.spyOn(commands, "gotStuck").mockImplementation((...said) => {
    told.push(said.join(" "));
    return Promise.resolve();
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

/** A page, as `screen`. */
function Page({ screen, children }: { screen?: UsageDataScreen; children: ReactNode }) {
  const root = useRef<HTMLElement>(null);
  return (
    <section ref={root}>
      <GettingStuck screen={screen} root={root} />
      {children}
    </section>
  );
}

const press = async (name: string, times: number) => {
  for (let n = 0; n < times; n += 1) await userEvent.click(page.getByRole("button", { name }));
};

/** The clock presses are timed by, moved on by hand. */
function atTimes() {
  let now = 1000;
  vi.spyOn(performance, "now").mockImplementation(() => now);
  return (ms: number) => {
    now += ms;
  };
}

describe("a screen that is not on the list", () => {
  it("tells nothing, whatever happens on it, until it is given its place on it", async () => {
    /** A new screen, and everything a person can do wrong on it. */
    function New({ screen }: { screen?: UsageDataScreen }) {
      const [refused, setRefused] = useState(false);
      return (
        <Dialog
          screen={screen}
          title="New"
          onClose={() => undefined}
          main={{ children: "Save", onPress: () => setRefused(true) }}
        >
          {refused && <p role="alert">Refused</p>}
        </Dialog>
      );
    }
    const drawn = render(<New />);
    await press("Save", 3);
    await press("Cancel", 1);
    await userEvent.keyboard("{Escape}");
    expect(told).toEqual([]);
    drawn.unmount();

    render(<New screen="start_chat" />);
    await press("Save", 3);
    await press("Cancel", 1);
    expect(told).toEqual([
      "start_chat refused",
      "start_chat pressed_again",
      "start_chat left_unfinished",
    ]);
  });

  it("is not seen for having been opened from one that is", async () => {
    render(
      <Page screen="settings">
        <Dialog title="A vault" onClose={() => undefined} main={{ children: "Unlock" }}>
          <p>Its words</p>
        </Dialog>
      </Page>,
    );
    await press("Unlock", 4);
    await press("Cancel", 1);
    expect(told).toEqual([]);
  });
});

describe("pressed again", () => {
  it("is one button pressed three times in a few seconds, told once however long it goes on", async () => {
    render(
      <Page screen="setup">
        <Button>Go</Button>
      </Page>,
    );
    await press("Go", 2);
    expect(told).toEqual([]);
    await press("Go", 6);
    expect(told).toEqual(["setup pressed_again"]);
  });

  it("is told again once the person has stopped for a while and begins again", async () => {
    const wait = atTimes();
    render(
      <Page screen="setup">
        <Button>Go</Button>
      </Page>,
    );
    await press("Go", 3);
    wait(WITHIN_MS);
    await press("Go", 3);
    expect(told).toEqual(["setup pressed_again", "setup pressed_again"]);
  });

  it("is not a double click", async () => {
    render(
      <Page screen="setup">
        <Button>Go</Button>
      </Page>,
    );
    await userEvent.dblClick(page.getByRole("button", { name: "Go" }));
    expect(told).toEqual([]);
  });

  it("is not presses that come slowly, nor of several buttons in turn", async () => {
    const wait = atTimes();
    render(
      <Page screen="setup">
        <Button>One</Button>
        <Button>Other</Button>
      </Page>,
    );
    for (let n = 0; n < 5; n += 1) {
      await press("One", 1);
      wait(WITHIN_MS / 2 + 1);
    }
    for (let n = 0; n < 5; n += 1) {
      await press("One", 1);
      await press("Other", 1);
    }
    expect(told).toEqual([]);
  });

  it("is not a held key, and is a key pressed again", async () => {
    const pressed = vi.fn();
    render(
      <Page screen="setup">
        <Button onPress={pressed}>Go</Button>
      </Page>,
    );
    page.getByRole("button", { name: "Go" }).focus();
    await userEvent.keyboard("{Enter>12/}");
    // The same from an engine that clicks for each repeat.
    const button = page.getByRole("button", { name: "Go" });
    fireEvent.keyDown(button, { key: "Enter", repeat: true });
    for (let n = 0; n < 5; n += 1) button.click();
    fireEvent.keyUp(button, { key: "Enter" });
    expect(told).toEqual([]);

    pressed.mockClear();
    await userEvent.keyboard("{Enter}{Enter}{Enter}");
    expect(pressed).toHaveBeenCalledTimes(3);
    expect(told).toEqual(["setup pressed_again"]);
  });

  it("is a pointer's presses after a held key was let go of somewhere else", async () => {
    render(
      <Page screen="setup">
        <Button>Go</Button>
      </Page>,
    );
    fireEvent.keyDown(page.getByRole("button", { name: "Go" }), { key: "Tab", repeat: true });
    fireEvent.keyUp(document.body, { key: "Tab" });
    await press("Go", 3);
    expect(told).toEqual(["setup pressed_again"]);
  });

  it("counts a key's press once, on a button that sends its form too", async () => {
    const sent = vi.fn((event: { preventDefault: () => void }) => event.preventDefault());
    render(
      <Page screen="setup">
        <form onSubmit={sent}>
          <Button type="submit">Send</Button>
          <Button>Other</Button>
        </form>
      </Page>,
    );
    for (const name of ["Send", "Other"]) {
      page.getByRole("button", { name }).focus();
      await userEvent.keyboard("{Enter} ");
    }
    expect(sent).toHaveBeenCalledTimes(2);
    expect(told).toEqual([]);
  });

  it("is not a button meant to be pressed again, nor one that switches or opens something", async () => {
    render(
      <Page screen="change_review">
        <Button repeats>Next match</Button>
        <ToggleButton>Wrap</ToggleButton>
        <Button aria-expanded={false}>More</Button>
      </Page>,
    );
    for (const name of ["Next match", "Wrap", "More"]) await press(name, 5);
    expect(told).toEqual([]);
  });
});

describe("refused", () => {
  /** A press that is refused in `how` a screen says it. */
  function Refusing({ how, at }: { how: ReactNode; at?: object }) {
    const [times, setTimes] = useState(0);
    return (
      <Page screen="pair_phone">
        <Button onPress={() => setTimes((n) => n + 1)}>Try</Button>
        <div {...at}>{times > 0 && <div key={times}>{how}</div>}</div>
      </Page>
    );
  }

  it.each([
    ["an alert", <p role="alert">/home/someone is not there</p>],
    [
      "a Notice of trouble",
      <div data-scope="notice" data-part="root" data-variant="trouble">
        <p role="alert">Both</p>
      </div>,
    ],
    ["a field that is invalid", <TextField label="Name" error="Taken" />],
  ])("is %s after the person did something, once for each thing they did", async (_, how) => {
    render(<Refusing how={how} />);
    await press("Try", 2);
    expect(told).toEqual(["pair_phone refused", "pair_phone refused"]);
  });

  it("is an alert that was there and says something else, and not one that falls silent", async () => {
    function Says() {
      const [why, setWhy] = useState("");
      return (
        <Page screen="pair_phone">
          <Button onPress={() => setWhy("One")}>Try</Button>
          <Button onPress={() => setWhy("")}>Clear</Button>
          <p role="alert">{why}</p>
        </Page>
      );
    }
    render(<Says />);
    await press("Try", 1);
    await press("Clear", 1);
    expect(told).toEqual(["pair_phone refused"]);
  });

  it("is not an alert that comes by itself", async () => {
    function ByItself() {
      const [late, setLate] = useState(false);
      return (
        <Page screen="pair_phone">
          <button ref={(at) => at?.addEventListener("later", () => setLate(true))} />
          {late && <p role="alert">Late</p>}
        </Page>
      );
    }
    render(<ByItself />);
    await act(async () => {
      page.getByRole("button").dispatchEvent(new Event("later"));
      await Promise.resolve();
    });
    expect(page.getByRole("alert")).toBeTruthy();
    expect(told).toEqual([]);
  });

  it("is not an alert that comes long after what the person did", async () => {
    const wait = atTimes();
    function Later() {
      const [said, setSaid] = useState(0);
      return (
        <Page screen="pair_phone">
          <Button>New code</Button>
          <i
            data-testid="timer"
            ref={(at) => at?.addEventListener("later", () => setSaid((n) => n + 1))}
          />
          {said > 0 && (
            <p key={said} role="alert">
              No phone scanned the code
            </p>
          )}
        </Page>
      );
    }
    const comes = () =>
      act(async () => {
        page.getByTestId("timer").dispatchEvent(new Event("later"));
        await Promise.resolve();
      });
    render(<Later />);
    await press("New code", 1);
    wait(ANSWERED_MS + 1);
    await comes();
    expect(told).toEqual([]);
    await press("New code", 1);
    wait(ANSWERED_MS - 1);
    await comes();
    expect(told).toEqual(["pair_phone refused"]);
  });

  it("is not an alert that comes after something done in a part that is never told", async () => {
    function Beside() {
      const [said, setSaid] = useState(0);
      return (
        <Page screen="start_chat">
          <div {...NEVER_TOLD}>
            <input type="checkbox" onChange={() => setSaid((n) => n + 1)} />
            <input type="text" onKeyDown={() => setSaid((n) => n + 1)} />
          </div>
          <div data-setting="setup-protection">
            <input type="radio" onChange={() => setSaid((n) => n + 1)} />
          </div>
          {said > 0 && (
            <p key={said} role="alert">
              Beside it
            </p>
          )}
        </Page>
      );
    }
    render(<Beside />);
    await userEvent.click(page.getByRole("checkbox"));
    await userEvent.type(page.getByRole("textbox"), "{Enter}");
    await userEvent.click(page.getByRole("radio"));
    expect(page.getByRole("alert")).toBeTruthy();
    expect(told).toEqual([]);
  });

  it("is never told of a part about a vault, the sandbox or a permission", async () => {
    render(<Refusing how={<p role="alert">The sandbox</p>} at={NEVER_TOLD} />);
    await press("Try", 2);
    expect(told).toEqual([]);
    cleanup();

    // Nor of one that was there and speaks again, a box in it, or a button in it.
    function Part() {
      const [why, setWhy] = useState("");
      return (
        <Page screen="start_chat">
          <Button onPress={() => setWhy(`${why}!`)}>Start</Button>
          <div {...NEVER_TOLD}>
            <p role="alert">{why}</p>
            <input aria-invalid={why !== ""} />
            <Button>Allow</Button>
          </div>
        </Page>
      );
    }
    render(<Part />);
    await press("Start", 2);
    await press("Allow", 4);
    expect(told).toEqual([]);
  });
});

describe("left unfinished", () => {
  it("is Cancel or Esc, and not the dialog's own answer", async () => {
    const close = vi.fn();
    const dialog = (
      <Dialog
        screen="dispatch_task"
        title="Ask"
        onClose={close}
        main={{ children: "Ask", onPress: close }}
      />
    );
    render(dialog);
    await press("Ask", 1);
    expect(told).toEqual([]);
    await press("Cancel", 1);
    expect(told).toEqual(["dispatch_task left_unfinished"]);
    await userEvent.keyboard("{Escape}");
    expect(told).toEqual(["dispatch_task left_unfinished", "dispatch_task left_unfinished"]);
    expect(close).toHaveBeenCalledTimes(3);
  });

  it("is Cancel pressed by a key that takes the dialog away", async () => {
    function Asked() {
      const [open, setOpen] = useState(true);
      return open ? (
        <Dialog screen="start_chat" title="Ask" onClose={() => setOpen(false)}>
          <p>Its words</p>
        </Dialog>
      ) : null;
    }
    render(<Asked />);
    page.getByRole("button", { name: "Cancel" }).focus();
    await userEvent.keyboard("{Enter}");
    expect(page.queryByRole("dialog")).toBeNull();
    expect(told).toEqual(["start_chat left_unfinished"]);
  });

  it("is not Esc in a dialog with nothing left to cancel", async () => {
    render(
      <Dialog
        screen="pair_phone"
        title="Paired"
        onClose={() => undefined}
        cancel={false}
        main={{ children: "Done" }}
      />,
    );
    await userEvent.keyboard("{Escape}");
    expect(told).toEqual([]);
  });

  it("is not the way out of a dialog whose work goes on without it", async () => {
    const dialog = (done: boolean) => (
      <Dialog screen="dispatch_task" title="Ask" onClose={() => undefined} done={done} />
    );
    const { rerender } = render(dialog(true));
    await press("Cancel", 1);
    await userEvent.keyboard("{Escape}");
    expect(told).toEqual([]);
    rerender(dialog(false));
    await press("Cancel", 1);
    await userEvent.keyboard("{Escape}");
    expect(told).toEqual(["dispatch_task left_unfinished", "dispatch_task left_unfinished"]);
  });

  it("is a page's own way out, and not one that takes no press", async () => {
    render(
      <Page screen="setup">
        <Button {...WAY_OUT}>Back</Button>
        <Button {...WAY_OUT} unavailable>
          Not now
        </Button>
      </Page>,
    );
    await press("Not now", 1);
    expect(told).toEqual([]);
    await press("Back", 1);
    expect(told).toEqual(["setup left_unfinished"]);
  });

  it("is never told of a screen with nothing to finish", async () => {
    render(
      <AlertDialog
        screen="change_review"
        title="Merge?"
        onClose={() => undefined}
        main={{ children: "Merge" }}
      />,
    );
    await press("Cancel", 1);
    await userEvent.keyboard("{Escape}");
    expect(told).toEqual([]);
  });
});

it("tells a screen and a kind, and nothing of what was typed, pressed or refused", async () => {
  function Form() {
    const [refused, setRefused] = useState(false);
    return (
      <Dialog
        screen="setup"
        title="A secret title"
        onClose={() => undefined}
        main={{ children: "Send", onPress: () => setRefused(true) }}
      >
        <TextField label="Path" />
        {refused && <p role="alert">/home/someone/project is refused</p>}
      </Dialog>
    );
  }
  const sent = vi.mocked(commands.gotStuck);
  render(<Form />);
  await userEvent.type(page.getByRole("textbox"), "/home/someone/project");
  await press("Send", 3);
  await press("Cancel", 1);
  expect(sent.mock.calls).toEqual([
    ["setup", "refused"],
    ["setup", "pressed_again"],
    ["setup", "left_unfinished"],
  ]);
});
