// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useRef, useState, type KeyboardEvent } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { useRefusalFocus } from "./refusalFocus";

afterEach(cleanup);

let refuse: () => void = () => undefined;
let goThrough: () => void = () => undefined;

/**
 * A form as the window draws one: its box and its other box are disabled while its act works,
 * and Return in either presses the act. `toTheBox` names the box the refusal hands back to.
 */
function Form({ toTheBox = false }: { toTheBox?: boolean }) {
  const [working, setWorking] = useState(false);
  const [said, setSaid] = useState<string>();
  const box = useRef<HTMLInputElement>(null);
  const keyboard = useRefusalFocus(working);
  const press = () => {
    if (working) return;
    keyboard.hold();
    setWorking(true);
    refuse = () => {
      setWorking(false);
      setSaid("Refused.");
      keyboard.give(toTheBox ? box.current : undefined);
    };
    goThrough = () => setWorking(false);
  };
  const enter = (event: KeyboardEvent) => {
    if (event.key === "Enter") press();
  };
  return (
    <div>
      <input aria-label="Name" ref={box} disabled={working} onKeyDown={enter} />
      <input aria-label="Host" disabled={working} onKeyDown={enter} />
      <button type="button" onClick={press}>
        Add
      </button>
      {said && <p role="alert">{said}</p>}
    </div>
  );
}

/** A browser drops the focus of a field drawn disabled; jsdom keeps it, so it is dropped here. */
const dropped = () => act(() => (document.activeElement as HTMLElement | null)?.blur());

describe("the keyboard after a refusal (#9850)", () => {
  it("goes back to the field Return was pressed in, once it is enabled again", async () => {
    render(<Form />);
    const host = screen.getByRole("textbox", { name: "Host" });
    await userEvent.click(host);
    await userEvent.keyboard("{Enter}");
    expect(host).toBeDisabled();
    dropped();
    expect(document.activeElement).toBe(document.body);
    act(() => refuse());
    expect(await screen.findByRole("alert")).toHaveTextContent("Refused.");
    await waitFor(() => expect(host).toHaveFocus());
  });

  it("goes to the field the refusal names, wherever the keyboard was", async () => {
    render(<Form toTheBox />);
    await userEvent.click(screen.getByRole("textbox", { name: "Host" }));
    await userEvent.keyboard("{Enter}");
    dropped();
    act(() => refuse());
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus());
  });

  it("takes nothing from where the keyboard went meanwhile", async () => {
    render(<Form />);
    const host = screen.getByRole("textbox", { name: "Host" });
    await userEvent.click(host);
    await userEvent.keyboard("{Enter}");
    const add = screen.getByRole("button", { name: "Add" });
    act(() => add.focus());
    act(() => refuse());
    await screen.findByRole("alert");
    expect(add).toHaveFocus();
  });

  it("gives nothing back after an act that went through", async () => {
    render(<Form />);
    const host = screen.getByRole("textbox", { name: "Host" });
    await userEvent.click(host);
    await userEvent.keyboard("{Enter}");
    dropped();
    act(() => goThrough());
    await waitFor(() => expect(host).toBeEnabled());
    expect(document.activeElement).toBe(document.body);
  });

  it("gives at once when no act was at work, and keeps nothing for a later one", async () => {
    render(<AtOnce />);
    const name = screen.getByRole("textbox", { name: "Name" });
    await userEvent.click(name);
    await userEvent.keyboard("{Enter}");
    expect(name).toHaveFocus();
    const toggle = screen.getByRole("button", { name: "Toggle" });
    await userEvent.click(toggle);
    await userEvent.click(toggle);
    expect(toggle).toHaveFocus();
  });
});

/** A refusal said before anything is at work: Return in the box hands the keyboard to the box,
 *  and Toggle runs an act's start and end later on. */
function AtOnce() {
  const [working, setWorking] = useState(false);
  const box = useRef<HTMLInputElement>(null);
  const keyboard = useRefusalFocus(working);
  return (
    <div>
      <input
        aria-label="Name"
        ref={box}
        onKeyDown={(event) => {
          if (event.key !== "Enter") return;
          keyboard.hold();
          keyboard.give(box.current);
        }}
      />
      <button type="button" onClick={() => setWorking((now) => !now)}>
        Toggle
      </button>
    </div>
  );
}
