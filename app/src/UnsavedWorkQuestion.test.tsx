// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The window's question about the unsaved work a close would lose** (#3929): Keep editing,
 * Discard and leave, or Save and leave, about every work the close names.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { DialogsInFront } from "./DialogEdges";
import { ProjectShownProvider } from "./projectShown";
import { UnsavedWorkQuestion, type UnsavedAsk } from "./UnsavedWorkQuestion";
import { keepUnsaved, unsavedNow, type UnsavedWork } from "./unsavedWork";

afterEach(() => {
  cleanup();
  for (const one of unsavedNow()) keepUnsaved(one.key, undefined);
});

/** A work registered under `name`, whose save answers `refused` (once each) before it saves. */
function work(name: string, refused: (string | undefined)[] = []): UnsavedWork {
  const one: UnsavedWork = {
    key: name,
    plane: "p",
    view: { from: null, view: "skill-studio", key: "" },
    name,
    save: vi.fn(() => {
      const said = refused.shift();
      if (said === undefined) keepUnsaved(name, undefined);
      return Promise.resolve(said);
    }),
    discard: vi.fn(() => keepUnsaved(name, undefined)),
    kind: "test",
    handOver: () => null,
  };
  keepUnsaved(name, one);
  return one;
}

/** The question about `work`, drawn as the window draws it, and what it was answered with. */
function ask(work: UnsavedWork[]) {
  const asked: UnsavedAsk = { work, then: vi.fn(), kept: vi.fn() };
  const answered = vi.fn();
  render(<UnsavedWorkQuestion asked={asked} onAnswered={answered} />);
  return { asked, answered, question: () => screen.getByRole("alertdialog") };
}

describe("the question about unsaved work", () => {
  it("names the work, and Keep editing keeps it and goes nowhere", async () => {
    const deploy = work("deploy");
    const { asked, answered, question } = ask([deploy]);
    expect(question()).toHaveAccessibleName("Save your changes to deploy?");

    await userEvent.click(within(question()).getByRole("button", { name: "Keep editing" }));
    expect(answered).toHaveBeenCalledOnce();
    expect(asked.kept).toHaveBeenCalledOnce();
    expect(asked.then).not.toHaveBeenCalled();
    expect(deploy.discard).not.toHaveBeenCalled();
    expect(unsavedNow()).toEqual([deploy]);
  });

  it("Discard and leave goes on, and leaves the work to go with what holds it", async () => {
    const deploy = work("deploy");
    const review = work("review");
    const { asked, question } = ask([deploy, review]);
    expect(question()).toHaveAccessibleName("Save your changes to deploy and review?");

    await userEvent.click(within(question()).getByRole("button", { name: "Discard and leave" }));
    expect(asked.then).toHaveBeenCalledOnce();
    // A close whose own question is then cancelled loses nothing.
    expect(deploy.discard).not.toHaveBeenCalled();
    expect(unsavedNow()).toEqual([deploy, review]);
  });

  it("offers no Save and leave while a view finds its work can't be saved as it is", async () => {
    let checked: (can: boolean) => void = () => undefined;
    const deploy = work("deploy");
    deploy.check = () => new Promise<boolean>((answer) => (checked = answer));
    const { question } = ask([deploy]);
    const saveAndLeave = within(question()).getByRole("button", { name: "Save and leave" });
    // Still checking: it waits.
    expect(saveAndLeave).toBeDisabled();

    act(() => checked(false));
    await waitFor(() => expect(question()).toHaveTextContent("it can't be saved as it is"));
    expect(saveAndLeave).toBeDisabled();
    expect(within(question()).getByRole("button", { name: "Discard and leave" })).toBeEnabled();
  });

  it("waits for a save under way: Keep editing can't be pressed meanwhile", async () => {
    let saved: (said: string | undefined) => void = () => undefined;
    const deploy = work("deploy");
    deploy.save = () => new Promise((answer) => (saved = answer));
    const { asked, question } = ask([deploy]);

    await userEvent.click(within(question()).getByRole("button", { name: "Save and leave" }));
    expect(within(question()).getByRole("button", { name: "Keep editing" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await userEvent.keyboard("{Escape}");
    expect(asked.kept).not.toHaveBeenCalled();

    act(() => {
      keepUnsaved("deploy", undefined);
      saved(undefined);
    });
    await waitFor(() => expect(asked.then).toHaveBeenCalledOnce());
    expect(asked.kept).not.toHaveBeenCalled();
  });

  it("Save and leave saves every work, then goes on", async () => {
    const deploy = work("deploy");
    const review = work("review");
    const { asked, answered, question } = ask([deploy, review]);

    await userEvent.click(within(question()).getByRole("button", { name: "Save and leave" }));
    await waitFor(() => expect(asked.then).toHaveBeenCalledOnce());
    expect(deploy.save).toHaveBeenCalledOnce();
    expect(review.save).toHaveBeenCalledOnce();
    expect(answered).toHaveBeenCalledOnce();
    expect(deploy.discard).not.toHaveBeenCalled();
  });

  it("goes nowhere when it was taken away while it saved, as an error in it does (#11011)", async () => {
    let saved: () => void = () => undefined;
    const deploy = work("deploy");
    deploy.save = () => new Promise((done) => (saved = () => done(undefined)));
    const asked: UnsavedAsk = { work: [deploy], then: vi.fn(), kept: vi.fn() };
    const answered = vi.fn();
    const drawn = render(<UnsavedWorkQuestion asked={asked} onAnswered={answered} />);
    await userEvent.click(screen.getByRole("button", { name: "Save and leave" }));
    drawn.unmount();

    await act(async () => {
      saved();
      await Promise.resolve();
    });

    expect(asked.then).not.toHaveBeenCalled();
    expect(answered).not.toHaveBeenCalled();
  });

  it("says why a save was refused when its project went behind meanwhile and is back (#11035)", async () => {
    let refuse: () => void = () => undefined;
    const deploy = work("deploy");
    deploy.save = () => new Promise((done) => (refuse = () => done("the disk is full")));
    const asked: UnsavedAsk = { work: [deploy], then: vi.fn(), kept: vi.fn() };
    const question = (inFront: boolean) => (
      <ProjectShownProvider value={inFront}>
        <DialogsInFront>
          <UnsavedWorkQuestion asked={asked} onAnswered={vi.fn()} />
        </DialogsInFront>
      </ProjectShownProvider>
    );
    const { rerender } = render(question(true));
    await userEvent.click(screen.getByRole("button", { name: "Save and leave" }));
    rerender(question(false));
    expect(screen.queryByRole("alertdialog")).toBeNull();

    // Back while it still saves: it waits, as it did.
    rerender(question(true));
    expect(screen.getByRole("button", { name: "Keep editing" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    rerender(question(false));
    await act(async () => {
      refuse();
      await Promise.resolve();
    });
    rerender(question(true));

    expect(await screen.findByRole("alert")).toHaveTextContent("the disk is full");
    expect(asked.then).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Keep editing" })).not.toHaveAttribute(
      "aria-disabled",
    );
  });

  it("says it is saved where the save lands once its project is back, and waits for a press (#11035)", async () => {
    let saved: () => void = () => undefined;
    const deploy = work("deploy");
    deploy.save = () =>
      new Promise((done) => {
        saved = () => {
          keepUnsaved("deploy", undefined);
          done(undefined);
        };
      });
    const asked: UnsavedAsk = { work: [deploy], then: vi.fn(), kept: vi.fn() };
    const answered = vi.fn();
    const question = (inFront: boolean) => (
      <ProjectShownProvider value={inFront}>
        <DialogsInFront>
          <UnsavedWorkQuestion asked={asked} onAnswered={answered} />
        </DialogsInFront>
      </ProjectShownProvider>
    );
    const { rerender } = render(question(true));
    await userEvent.click(screen.getByRole("button", { name: "Save and leave" }));
    rerender(question(false));
    rerender(question(true));
    await act(async () => {
      saved();
      await Promise.resolve();
    });

    const said = await screen.findByRole("alertdialog", {
      name: "Your changes to deploy are saved",
    });
    expect(said).toHaveAccessibleDescription("If you leave now, nothing is lost.");
    expect(within(said).queryByRole("button", { name: "Discard and leave" })).toBeNull();
    expect(asked.then).not.toHaveBeenCalled();

    await userEvent.click(within(said).getByRole("button", { name: "Leave" }));
    expect(asked.then).toHaveBeenCalledOnce();
    expect(answered).toHaveBeenCalledOnce();
  });

  it("stays asked where a save is refused, says why, and names only what is left", async () => {
    const deploy = work("deploy");
    const review = work("review", ["nothing was saved: its frontmatter names no description:"]);
    const { asked, answered, question } = ask([deploy, review]);

    await userEvent.click(within(question()).getByRole("button", { name: "Save and leave" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "review: nothing was saved: its frontmatter names no description:",
    );
    expect(asked.then).not.toHaveBeenCalled();
    expect(answered).not.toHaveBeenCalled();
    expect(question()).toHaveAccessibleName("Save your changes to review?");

    // Asked again, only what is left is saved.
    await userEvent.click(within(question()).getByRole("button", { name: "Save and leave" }));
    await waitFor(() => expect(asked.then).toHaveBeenCalledOnce());
    expect(deploy.save).toHaveBeenCalledOnce();
    expect(review.save).toHaveBeenCalledTimes(2);
  });
});
