// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState, type ReactNode } from "react";
import { Notice, NoticePaneRow } from "./Notice";
import { PaneHead } from "./LayoutPanes";
import { drawnWith } from "./cascade.testkit";

/**
 * **A chat's pane: the header, the band, then the terminal** (#3142, #4754, the operator's variant A of
 * 2026-10-24). The prototype's numbered rules are the acceptance lines; what jsdom can hold is
 * held here (the keyboard, the shape, the rules as the cascade draws them), and what needs a
 * layout is measured in `pane-warnings.e2e.ts`.
 */

afterEach(cleanup);

const noop = () => undefined;

/** A pane as `PaneFrame` draws one: the header and the band under it at its top, the terminal
 *  under them (#4754). */
function Pane({ children, minimised }: { children: ReactNode; minimised?: boolean }) {
  return (
    <div className="pane-frame pane-headed" data-testid="frame">
      <div className="pane-top">
        <PaneHead
          doing={
            <div className="pane-actions">
              <div className="pane-doing" />
            </div>
          }
        >
          <div className="pane-chips">
            <span className="pane-harness">Claude Code</span>
          </div>
        </PaneHead>
        <NoticePaneRow
          bell={
            minimised === undefined
              ? undefined
              : { minimised, minimise: noop, expand: noop, onHolds: noop, focus: noop }
          }
        >
          {children}
        </NoticePaneRow>
      </div>
      <div className="pane-body">
        <div className="pane" data-testid="pane">
          <textarea className="xterm-helper-textarea" aria-label="Terminal input" />
        </div>
      </div>
    </div>
  );
}

/** Warnings a person can put away, as `ChatNotices` draws them, each gone once dismissed. */
function Warnings({
  causes,
  consent = false,
  consentLast = false,
}: {
  causes: string[];
  consent?: boolean;
  /** The consent under the others, as a refusal that arrived after them. */
  consentLast?: boolean;
}) {
  const [left, setLeft] = useState(causes);
  const vault = consent && (
    <Notice
      cause="vault-refused:7:forge"
      at="pane"
      tone="trouble"
      label="Vault"
      fixes={[
        { label: "Allow steward to use this vault", onPress: () => undefined, allows: true },
        { label: "Keep blocked", onPress: () => undefined },
      ]}
    >
      This chat runs as steward, and vault forge is tagged for devops.
    </Notice>
  );
  return (
    <Pane>
      {!consentLast && vault}
      {left.map((cause) => (
        <Notice
          key={cause}
          cause={cause}
          at="pane"
          label={cause}
          fixes={[{ label: `Fix ${cause}`, onPress: () => undefined }]}
          onDismiss={() => setLeft((was) => was.filter((one) => one !== cause))}
        >
          {cause} says something.
        </Notice>
      ))}
      {consentLast && vault}
    </Pane>
  );
}

const shown = () => screen.queryAllByRole("status").map((line) => line.getAttribute("aria-label"));

describe("the band's keyboard", () => {
  it("puts away the warning Esc is pressed on, and goes on to the next one (rule 14)", async () => {
    const user = userEvent.setup();
    render(<Warnings causes={["first", "second"]} />);
    await waitFor(() => expect(shown()).toEqual(["first", "second"]));

    screen.getByRole("button", { name: "Fix first" }).focus();
    await user.keyboard("{Escape}");

    await waitFor(() => expect(shown()).toEqual(["second"]));
    await waitFor(() => expect(screen.getByRole("button", { name: "Fix second" })).toHaveFocus());
  });

  it("gives the keyboard to the pane's terminal once the last warning is put away", async () => {
    const user = userEvent.setup();
    render(<Warnings causes={["only"]} />);
    await waitFor(() => expect(shown()).toEqual(["only"]));

    screen.getByRole("button", { name: "Dismiss" }).focus();
    await user.keyboard("{Escape}");

    await waitFor(() => expect(shown()).toEqual([]));
    await waitFor(() => expect(screen.getByLabelText("Terminal input")).toHaveFocus());
  });

  it("goes on from a warning put away by its Dismiss as well", async () => {
    const user = userEvent.setup();
    render(<Warnings causes={["first", "second"]} />);
    await waitFor(() => expect(shown()).toEqual(["first", "second"]));

    const first = screen.getByRole("status", { name: "first" });
    await user.click(within(first).getByRole("button", { name: "Dismiss" }));

    await waitFor(() => expect(shown()).toEqual(["second"]));
    await waitFor(() => expect(screen.getByRole("button", { name: "Fix second" })).toHaveFocus());
  });

  it("leaves a consent standing: it has no Dismiss, and Esc answers nothing (rule 9)", async () => {
    const user = userEvent.setup();
    render(<Warnings causes={["later"]} consent />);
    await waitFor(() => expect(shown()).toEqual(["Vault", "later"]));
    const vault = screen.getByRole("status", { name: "Vault" });
    expect(within(vault).queryByRole("button", { name: "Dismiss" })).toBeNull();

    const keep = within(vault).getByRole("button", { name: "Keep blocked" });
    keep.focus();
    await user.keyboard("{Escape}");

    expect(shown()).toEqual(["Vault", "later"]);
    expect(keep).toHaveFocus();
  });

  it("leaves Esc in what a way out opened to that field", async () => {
    const user = userEvent.setup();
    render(
      <Pane>
        <Notice
          cause="sandbox-blocked:2:report"
          at="pane"
          label="Report"
          fixes={[{ label: "Report…", onPress: () => undefined }]}
          onDismiss={() => undefined}
          under={<input aria-label="What happened" />}
        >
          The sandbox blocked a host.
        </Notice>
      </Pane>,
    );
    const field = await screen.findByLabelText("What happened");
    field.focus();
    await user.keyboard("{Escape}");
    expect(shown()).toEqual(["Report"]);
    expect(field).toHaveFocus();
  });

  it("never lands the keyboard on an Allow: a consent next is landed on by its line", async () => {
    const user = userEvent.setup();
    render(<Warnings causes={["first"]} consent consentLast />);
    await waitFor(() => expect(shown()).toEqual(["first", "Vault"]));

    screen.getByRole("button", { name: "Fix first" }).focus();
    await user.keyboard("{Escape}");

    await waitFor(() => expect(shown()).toEqual(["Vault"]));
    await waitFor(() => expect(screen.getByRole("status", { name: "Vault" })).toHaveFocus());
  });

  it("names the band as the pane's notices while it has any", async () => {
    render(<Warnings causes={["first"]} />);
    expect(await screen.findByRole("region", { name: "Pane notices" })).toBeTruthy();
  });

  it("shows every warning, with no cap and no +N more (#4754)", async () => {
    render(<Warnings causes={["a", "b", "c", "d"]} />);
    await waitFor(() => expect(shown()).toEqual(["a", "b", "c", "d"]));
    expect(screen.queryByRole("button", { name: /more/ })).toBeNull();
  });
});

describe("the band put away (#3437)", () => {
  /** The band's root, its Notices, and whether it is put away, as each moment leaves them. */
  const watched = (row: Element) => {
    const moments: string[] = [];
    const watching = new MutationObserver(() => {
      const boxes = row.querySelectorAll('[data-scope="notice"][data-part="root"]').length;
      moments.push(`${boxes} ${row.hasAttribute("data-empty") ? "away" : "drawn"}`);
    });
    watching.observe(row, { subtree: true, childList: true, attributes: true });
    return { moments, stop: () => watching.disconnect() };
  };

  it("goes in the same task as its last warning, so no frame draws an empty band", async () => {
    // A microtask runs before the next frame is laid out: what one sees is what a frame would.
    const user = userEvent.setup();
    render(<Warnings causes={["only"]} />);
    await waitFor(() => expect(shown()).toEqual(["only"]));
    const row = document.querySelector('[data-scope="notice-row"][data-part="root"]');
    if (row === null) throw new Error("no band drawn");
    const { moments, stop } = watched(row);

    await user.click(screen.getByRole("button", { name: "Dismiss" }));

    await waitFor(() => expect(row).toHaveAttribute("data-empty"));
    stop();
    expect(moments).not.toContain("0 drawn");
  });

  it("goes in the same task as an ask closed in it, which stays drawn and draws nothing", async () => {
    const user = userEvent.setup();
    const bell = {
      minimised: false,
      minimise: () => undefined,
      expand: () => undefined,
      onHolds: () => undefined,
      focus: () => undefined,
    };
    render(
      <NoticePaneRow band="pane-3437" bell={bell}>
        <Notice
          cause="vault-refused:7:forge"
          at="pane"
          tone="trouble"
          label="Vault"
          fixes={[
            { label: "Allow steward to use this vault", onPress: () => undefined, allows: true },
            { label: "Keep blocked", onPress: () => undefined },
          ]}
        >
          This chat runs as steward, and vault forge is tagged for devops.
        </Notice>
      </NoticePaneRow>,
    );
    await waitFor(() => expect(shown()).toEqual(["Vault"]));
    const row = document.querySelector('[data-scope="notice-row"][data-part="root"]');
    if (row === null) throw new Error("no band drawn");
    const { moments, stop } = watched(row);

    await user.click(screen.getByRole("button", { name: "Close" }));

    await waitFor(() => expect(row).toHaveAttribute("data-empty"));
    stop();
    expect(moments).not.toContain("0 drawn");
  });

  it("comes in the same task as its first warning", async () => {
    const user = userEvent.setup();
    function Arrives() {
      const [shown, setShown] = useState(false);
      return (
        <>
          <button onClick={() => setShown(true)}>Raise</button>
          <Pane>
            {shown && (
              <Notice cause="fresh" at="pane" label="fresh" onDismiss={() => undefined}>
                fresh says something.
              </Notice>
            )}
          </Pane>
        </>
      );
    }
    render(<Arrives />);
    const row = document.querySelector('[data-scope="notice-row"][data-part="root"]');
    if (row === null) throw new Error("no band drawn");
    await waitFor(() => expect(row).toHaveAttribute("data-empty"));
    const { moments, stop } = watched(row);

    await user.click(screen.getByRole("button", { name: "Raise" }));

    await waitFor(() => expect(row).not.toHaveAttribute("data-empty"));
    stop();
    expect(moments).not.toContain("1 away");
  });
});

describe("the band, the header and the terminal, in a pane", () => {
  it("draws the header, then the band under it, at the top of the pane, before the terminal", async () => {
    render(<Warnings causes={["first"]} />);
    await waitFor(() => expect(shown()).toEqual(["first"]));
    const frame = screen.getByTestId("frame");
    expect([...frame.children].map((one) => one.className)).toEqual(["pane-top", "pane-body"]);
    const top = frame.firstElementChild as Element;
    expect([...top.children].map((one) => one.getAttribute("data-scope") ?? one.className)).toEqual(
      ["pane-head", "notice-row"],
    );
    const head = top.firstElementChild as Element;
    expect([...head.children].map((one) => one.className)).toEqual(["pane-chips", "pane-actions"]);
  });

  it("joins the tab: the pane is the terminal's fill, and the band stands apart from its edges", async () => {
    render(<Warnings causes={["first"]} />);
    await waitFor(() => expect(shown()).toEqual(["first"]));
    const frame = screen.getByTestId("frame");
    expect(drawnWith(frame, "background-color")).toBe("var(--terminal-background)");
    const band = frame.querySelector('[data-scope="notice-row"][data-part="root"]') as Element;
    // The runway is the header's, at the pane's top (rule 2): the band starts under it.
    expect(drawnWith(band, "margin")).toMatch(/^0 /);
    const head = frame.querySelector(".pane-head") as Element;
    expect(drawnWith(head, "margin-block-start")).toBe("var(--space-2)");
  });

  it("draws a warning as a wash with no edge, in the warnings' corner (rules 7 and 8)", async () => {
    render(<Warnings causes={["first"]} consent />);
    await waitFor(() => expect(shown()).toEqual(["Vault", "first"]));
    const box = (name: string) => screen.getByRole("status", { name }).parentElement as HTMLElement;
    expect(drawnWith(box("first"), "background-color")).toBe("var(--wash-warning)");
    expect(drawnWith(box("first"), "border")).toBe("0");
    expect(drawnWith(box("first"), "border-radius")).toBe("var(--radius-lg)");
    // A consent is a question, not trouble, though its Notice's tone is trouble.
    expect(drawnWith(box("Vault"), "background-color")).toBe("var(--wash-warning)");
  });

  it("never shrinks a warning in the band: the stack scrolls instead (rule 6)", async () => {
    render(<Warnings causes={["first"]} />);
    await waitFor(() => expect(shown()).toEqual(["first"]));
    const box = screen.getByRole("status", { name: "first" }).parentElement as HTMLElement;
    expect(drawnWith(box, "flex")).toBe("none");
    expect(drawnWith(box.parentElement as Element, "overflow-y")).toBe("auto");
  });

  it("draws a warning's plain ways out without an edge, and keeps a grant's", async () => {
    render(<Warnings causes={["first"]} consent />);
    const keep = await screen.findByRole("button", { name: "Keep blocked" });
    expect(drawnWith(keep, "border-color")).toBe("transparent");
    const allow = screen.getByRole("button", { name: "Allow steward to use this vault" });
    expect(drawnWith(allow, "border-color")).toBe("var(--accent-base)");
  });

  it("puts the words above their ways out (variant A)", async () => {
    render(<Warnings causes={["first"]} />);
    await waitFor(() => expect(shown()).toEqual(["first"]));
    const says = screen.getByRole("status", { name: "first" }).firstElementChild as Element;
    expect(drawnWith(says, "flex")).toBe("1 1 100%");
  });

  it("sets a consent's Allow apart from Keep blocked (rule 9)", async () => {
    render(<Warnings causes={[]} consent />);
    const keep = await screen.findByRole("button", { name: "Keep blocked" });
    expect(drawnWith(keep, "margin-inline-start")).toBe("var(--space-6)");
    const allow = screen.getByRole("button", { name: "Allow steward to use this vault" });
    expect(drawnWith(allow, "margin-inline-start")).not.toBe("var(--space-6)");
  });

  it("pins the terminal to its bottom (rule 4)", () => {
    render(<Warnings causes={[]} />);
    expect(drawnWith(screen.getByTestId("pane"), "justify-content")).toBe("flex-end");
  });
});

/** The rules a layout needs, as written: each is named for what breaks without it. */
describe("the pane's rules", () => {
  const css = readFileSync(join(process.cwd(), "src/paneFrame.css"), "utf8").replace(
    /\/\*[\s\S]*?\*\//g,
    "",
  );
  const rule = (selector: string) =>
    new RegExp(`(^|[},])\\s*${selector}\\s*\\{([^}]*)\\}`).exec(css)?.[2] ?? "";

  it("lets the top give way, and the terminal never past its three lines (#5215)", () => {
    const top = rule("\\.pane-top");
    expect(top).toMatch(/flex:\s*0 1 auto/);
    expect(top).toMatch(/flex-direction:\s*column/);
    expect(top).not.toMatch(/max-block-size/);
    expect(rule("\\.pane-frame\\.pane-headed > \\.pane-body")).toMatch(/--terminal-row/);
  });

  /** A pane whose chat waits on a decision, its band folded to its line or open. */
  const waiting = async (minimised: boolean) => {
    render(
      <Pane minimised={minimised}>
        <Notice
          cause="vault-refused:7:forge"
          at="pane"
          tone="trouble"
          label="Vault"
          fixes={[
            { label: "Allow steward to use this vault", onPress: noop, allows: true },
            { label: "Keep blocked", onPress: noop },
          ]}
        >
          This chat runs as steward, and vault forge is tagged for devops.
        </Notice>
      </Pane>,
    );
    await screen.findByRole("button", {
      name: minimised ? /^1 waiting · Vault/ : "Fold the band",
    });
    const frame = screen.getByTestId("frame");
    const top = frame.querySelector(".pane-top") as Element;
    return {
      top,
      band: top.querySelector('[data-scope="notice-row"][data-part="root"]') as Element,
      body: frame.querySelector(".pane-body") as Element,
    };
  };

  it("never takes room from the folded line: the terminal gives way to it (#10933)", async () => {
    const { top, band, body } = await waiting(true);

    expect(drawnWith(top, "flex")).toBe("none");
    expect(drawnWith(band, "flex")).toBe("none");
    expect(drawnWith(body, "min-block-size")).toBe("0");
  });

  it("lets an open band give way and scroll, and the terminal keep its lines (#5215)", async () => {
    const { top, band, body } = await waiting(false);

    expect(drawnWith(top, "flex")).toBe("0 1 auto");
    expect(drawnWith(band, "flex")).toBe("0 1 auto");
    expect(drawnWith(body, "min-block-size")).toMatch(/--terminal-row/);
  });

  it("scrolls the warnings inside the band past its room", () => {
    expect(css).toMatch(/:is\(\.pane-notices,[^)]*\)\s*\{[^}]*overflow-y:\s*auto/);
  });

  it("keeps the bell's count on its top corner, off Split right, taking no pointer (#5189)", () => {
    const slot = rule("\\.pane-actions > \\.pane-bell-slot");
    expect(slot).toMatch(/position:\s*relative/);
    const pill = rule("\\.pane-bell-slot > \\.pane-bell-count");
    expect(pill).toMatch(/position:\s*absolute/);
    expect(pill).toMatch(/inset-block-start:\s*calc\(var\(--space-1\) \* -1\)/);
    expect(pill).toMatch(/inset-inline-end:\s*0/);
    expect(pill).toMatch(/pointer-events:\s*none/);
  });

  it("keeps a small gap between the head's buttons (the person's ruling, #5191)", () => {
    expect(rule("\\.pane-actions")).toMatch(/gap:\s*var\(--space-1\)/);
    expect(rule("\\.pane-actions > \\.pane-doing")).toMatch(/gap:\s*var\(--space-1\)/);
  });

  it("keeps a card shorter than its pane less the header and the band's box above it (#4754, #5215)", () => {
    expect(css).toMatch(
      /max-block-size:\s*calc\(100cqb - var\(--size-chrome\) - var\(--space-8\) - var\(--pane-band-box\)\)/,
    );
  });

  it("takes the band's box off what a way out opened, before anything else gives way (#5215)", () => {
    expect(css).toMatch(
      /max-block-size:\s*max\(var\(--size-control\), calc\(33cqb - var\(--pane-band-box\)\)\)/,
    );
  });

  it("keeps the header one row that never gives way", () => {
    expect(rule("\\.pane-head")).toMatch(/flex:\s*none/);
  });
});
