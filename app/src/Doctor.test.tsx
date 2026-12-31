// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { boxReached, useAskedVault } from "./vaultBoxAsk";
import { answersOf } from "./ui/dialog/dialog.testkit";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import {
  DoctorNotices,
  FINDINGS_AS_NOTICES,
  Health,
  onTheLine,
  useDoctor,
  type DoctorState,
} from "./Doctor";
import {
  commands,
  type DoctorFix,
  type DoctorReport,
  type DoctorRow,
  type MoveIntoReposPlan,
} from "./bindings";
import { tipOf } from "./ui/tooltip/tooltip.testkit";

/**
 * **The doctor on the status line**: what the button says, and what opening it asks the core.
 *
 * The rows themselves are the core's and are compared with `charter doctor --json` in
 * `app/src-tauri/src/doctor.rs`; what is here is the window's half — which rows are counted,
 * which are not, and which depth of doctor each gesture asks for.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";

function row(name: string, status: DoctorRow["status"], over: Partial<DoctorRow> = {}): DoctorRow {
  return {
    name,
    status,
    detail: `${name} said`,
    hint: `${name} fix`,
    checked: true,
    settings: null,
    fix: null,
    ...over,
  };
}

/** A row this build does not run — a WARN with `checked: false`, as `Row::deferred` marks it. */
const deferred = (name: string) =>
  row(name, "warn", { detail: "not checked (not ported)", checked: false });

function report(rows: DoctorRow[], over: Partial<DoctorReport> = {}): DoctorReport {
  return {
    rows,
    app_rows: [],
    full: false,
    path: "/usr/bin:/bin:/usr/sbin:/sbin",
    ...over,
  };
}

/** The app's own row — the one `charter doctor` does not print. */
const footerRow = (status: DoctorRow["status"] = "warn"): DoctorRow =>
  row("chat footer", status, {
    detail: "their settings.json fills Claude Code's status line, so the gauge stays dark",
  });

function state(over: Partial<DoctorState> = {}): DoctorState {
  return { running: false, run: () => {}, ...over };
}

const button = () => screen.getByTestId("status-doctor");

describe("the doctor's button", () => {
  it("counts the blockers", () => {
    render(<Health doctor={state({ report: report([row("git", "fail"), row("a", "fail")]) })} />);

    expect(button().textContent).toContain("2 blockers");
    expect(button()).toHaveAccessibleName(/2 blockers/);
  });

  it("does not count a row this build never runs as a warning", () => {
    // About twenty of these on every plane. Counted, the button would say "20 warnings" for
    // ever and the one real warning would never stand out. Measured by deleting the
    // `row.checked` filter: this goes red with "21 warnings".
    const rows = [row("git", "warn"), ...Array.from({ length: 20 }, (_, i) => deferred(`d${i}`))];

    render(<Health doctor={state({ report: report(rows) })} />);

    expect(button().textContent).toContain("1 warning");
    expect(button().textContent).not.toContain("21");
    expect(button()).toHaveAccessibleName(/20 not checked by this build/);
  });

  it("draws no number and no tick when nothing is wrong among what was checked", () => {
    // The footer's rule — zero draws nothing — and ADR 0013's: twenty checks did not run, so
    // "all clear" is a claim this line cannot make.
    render(<Health doctor={state({ report: report([row("git", "ok"), deferred("vaults")]) })} />);

    expect(button().textContent?.trim()).toBe("Doctor");
    expect(button().textContent).not.toContain("✓");
    expect(button()).toHaveAccessibleName(/nothing wrong among the checks this build runs/);
  });

  it("says a blocker before any warning", () => {
    const said = onTheLine(state({ report: report([row("a", "warn"), row("b", "fail")]) }));

    expect(said.said).toBe("1 blocker");
    expect(said.tone).toBe("fail");
  });

  it("spins only while it is checking", () => {
    const { rerender } = render(<Health doctor={state({ running: true })} />);
    expect(button().querySelector(".spinning")).not.toBeNull();

    rerender(<Health doctor={state({ report: report([row("git", "ok")]) })} />);
    expect(button().querySelector(".spinning")).toBeNull();
  });

  it("says it could not run rather than drawing a verdict", () => {
    render(<Health doctor={state({ trouble: "no plane /x is open" })} />);

    expect(button()).toHaveAccessibleName(/could not run: no plane \/x is open/);
    expect(button().textContent).not.toMatch(/blocker|warning/);
  });
});

describe("the app's own rows", () => {
  it("counts a warning about this app's own chats, beside the table's", () => {
    render(
      <Health
        doctor={state({ report: report([row("git", "ok")], { app_rows: [footerRow()] }) })}
      />,
    );

    expect(button().textContent).toContain("1 warning");
  });

  it("draws them under their own heading, because charter doctor does not print them", async () => {
    render(
      <Health
        doctor={state({ report: report([row("git", "ok")], { app_rows: [footerRow()] }) })}
      />,
    );

    await userEvent.click(button());

    const dialog = await screen.findByRole("dialog");
    const ours = within(dialog).getByRole("region", { name: "This app" });
    expect(within(ours).getByText("chat footer")).toBeInTheDocument();
    expect(within(ours).getByText(/gauge stays dark/)).toBeInTheDocument();
    // And it is not counted twice, in the table's own sections.
    expect(within(dialog).getAllByText("chat footer")).toHaveLength(1);
  });

  it("writes the command it names in code font, not in backticks (#630)", async () => {
    render(
      <Health
        doctor={state({ report: report([row("git", "ok")], { app_rows: [footerRow()] }) })}
      />,
    );

    await userEvent.click(button());

    const ours = within(await screen.findByRole("dialog")).getByRole("region", {
      name: "This app",
    });
    expect(within(ours).getByText("purlis doctor", { selector: "code" })).toBeInTheDocument();
    expect(ours.textContent).not.toContain("`");
  });

  it("draws no heading for a core that sends none", async () => {
    render(<Health doctor={state({ report: report([row("git", "ok")]) })} />);

    await userEvent.click(button());

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("region", { name: "This app" })).toBeNull();
  });
});

describe("the doctor's dialog", () => {
  it("asks for the full doctor when the operator opens it, and lists every row by verdict", async () => {
    const run = vi.fn();
    const rows = [
      row("schema", "fail"),
      row("git", "warn"),
      row("identity", "ok"),
      deferred("vaults"),
    ];
    render(<Health doctor={state({ run, report: report(rows) })} />);

    await userEvent.click(button());

    // Opening it is the asking: the one gesture that may probe a harness.
    expect(run).toHaveBeenCalledWith(true);
    const dialog = await screen.findByRole("dialog");
    expect(
      within(within(dialog).getByRole("region", { name: "Blockers" })).getByText("schema"),
    ).toBeInTheDocument();
    expect(
      within(within(dialog).getByRole("region", { name: "Warnings" })).getByText("git"),
    ).toBeInTheDocument();
    expect(
      within(within(dialog).getByRole("region", { name: "Passed" })).getByText("identity"),
    ).toBeInTheDocument();
    // Drawn, never dropped — but under their own heading and not among the warnings.
    expect(within(dialog).getByText(/Not checked by this build \(1\)/)).toBeInTheDocument();
    expect(
      within(within(dialog).getByRole("region", { name: "Warnings" })).queryByText("vaults"),
    ).toBeNull();
    // A green row's hint is not drawn, as the CLI's table does not draw it.
    expect(within(dialog).queryByText("identity fix")).toBeNull();
    expect(within(dialog).getByText("schema fix")).toBeInTheDocument();
  });

  it("offers to open each vault the vault tokens row names, and closes as it asks (#1528)", async () => {
    const rows = [row("vault tokens", "warn", { vaults: ["team", "edge"] })];
    render(<Health doctor={state({ plane: PLANE, report: report(rows) })} />);
    const Asked = () => <output>{useAskedVault(PLANE) ?? ""}</output>;
    render(<Asked />);

    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("button", { name: "Open edge" })).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Open team" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(document.querySelector("output")).toHaveTextContent("team");
    act(() => boxReached());
  });

  it("says the unported rows' shared hint once, not once a row", async () => {
    // Seen on the real app: twenty-four rows each repeating the same two sentences.
    const same = { hint: "This purlis does not run this check yet." };
    const rows = [
      row("vaults", "warn", { ...same, checked: false }),
      row("mcp", "warn", { ...same, checked: false }),
      row("plugin", "warn", { ...same, checked: false }),
    ];
    render(<Health doctor={state({ report: report(rows) })} />);

    await userEvent.click(button());

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getAllByText("This purlis does not run this check yet.")).toHaveLength(1);
  });

  it("shows the PATH the app was answered with, which is what a Finder launch gets wrong", async () => {
    render(<Health doctor={state({ report: report([row("git", "ok")]) })} />);

    await userEvent.click(button());

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("/usr/bin:/bin:/usr/sbin:/sbin")).toBeInTheDocument();
  });

  it("says it is running the doctor until the first report comes back (#630)", async () => {
    render(<Health doctor={state({ running: true })} />);

    await userEvent.click(button());

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Running the doctor…")).toBeInTheDocument();
  });

  it("says what a chat start runs, in the window's word for it (#630)", async () => {
    render(<Health doctor={state({ report: report([row("git", "ok")]) })} />);

    await userEvent.click(button());

    expect(
      await screen.findByText(
        /^The preflight every chat start runs\. The harness profiles are not probed\./,
      ),
    ).toBeInTheDocument();
  });

  it("says which depth it is showing", async () => {
    const { rerender } = render(<Health doctor={state({ report: report([row("git", "ok")]) })} />);
    await userEvent.click(button());
    expect(await screen.findByText(/harness profiles are not probed/)).toBeInTheDocument();

    rerender(<Health doctor={state({ report: report([row("git", "ok")], { full: true }) })} />);
    expect(screen.getByText(/each harness profile probed/)).toBeInTheDocument();
  });
});

describe("useDoctor", () => {
  it("runs the preflight once when the project opens", async () => {
    const asked: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "plane_doctor") {
        asked.push(args);
        return report([row("git", "ok")]);
      }
      return null;
    });

    const { result, rerender } = renderHook(() => useDoctor(PLANE));
    await waitFor(() => expect(result.current.report).toBeDefined());
    rerender();
    rerender();

    expect(asked).toEqual([{ plane: PLANE, full: false }]);
  });

  it("makes no report out of a core that answered nothing", async () => {
    // Every whole-window test in this repo mocks the core with `return null` for a command it
    // does not care about. A verdict drawn out of that null would be a doctor made of nothing.
    mockIPC(() => null);

    const { result } = renderHook(() => useDoctor(PLANE));
    await waitFor(() => expect(result.current.running).toBe(false));

    expect(result.current.report).toBeUndefined();
  });

  it("makes no report out of an answer that is not one", async () => {
    // `App.test.tsx` answers every command it does not care about with `[]`. That reached the
    // verdict as a report with no rows and took the window down on CI (and not locally —
    // it lost a race there).
    mockIPC(() => []);

    const { result } = renderHook(() => useDoctor(PLANE));
    await waitFor(() => expect(result.current.running).toBe(false));

    expect(result.current.report).toBeUndefined();
  });

  it("keeps the newest answer when an older ask comes back after it", async () => {
    // The preflight asked at open and the full doctor asked by opening the dialog can come
    // back in either order. The full one must not be overwritten by a preflight that started
    // first and finished second.
    const answers: Record<string, (value: DoctorReport) => void> = {};
    mockIPC((cmd, args) => {
      if (cmd !== "plane_doctor") return null;
      const full = (args as { full: boolean }).full;
      return new Promise<DoctorReport>((resolve) => {
        answers[String(full)] = resolve;
      });
    });

    const { result } = renderHook(() => useDoctor(PLANE));
    await waitFor(() => expect(answers.false).toBeDefined());
    result.current.run(true);
    await waitFor(() => expect(answers.true).toBeDefined());

    answers.true(report([row("git", "ok")], { full: true }));
    await waitFor(() => expect(result.current.report?.full).toBe(true));
    answers.false(report([row("git", "fail")], { full: false }));
    // Give the late answer every chance to land.
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(result.current.report?.full).toBe(true);
    expect(result.current.running).toBe(false);
  });
});

describe("the Fix button", () => {
  /** The dialog as the window wires it: the real hook, over a mocked core. */
  function Wired() {
    return <Health doctor={useDoctor(PLANE)} />;
  }

  const missing = row("schema", "warn", {
    detail: "1 issue: missing directory: personas/",
    fix: "reinit",
  });
  const clean = row("schema", "ok", { detail: "up to date (schema 1)" });

  it("can send only a fix the doctor has: an unknown id is a type error (#3138)", () => {
    const known: DoctorFix = "rename-plane";
    // @ts-expect-error -- no fix has this id, so the window cannot ask for it.
    const unknown: DoctorFix = "no-such-fix";
    const send = (fix: string) =>
      // @ts-expect-error -- nor can it pass on a string it was handed.
      commands.planeDoctorFix(PLANE, fix);
    expect([known, unknown, send]).toHaveLength(3);
  });

  it("applies the row's fix by its id, says what changed and checks again", async () => {
    const asked: Array<[string, unknown]> = [];
    let fixed = false;
    mockIPC((cmd, args) => {
      asked.push([cmd, args]);
      if (cmd === "plane_doctor") return report([fixed ? clean : missing, row("git", "ok")]);
      if (cmd === "plane_doctor_fix") {
        fixed = true;
        return {
          fix: "reinit",
          refused: null,
          said: ["✓ Reinitialized: created personas/"],
          complete: true,
        };
      }
      return null;
    });
    render(<Wired />);
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");
    const warnings = await within(dialog).findByRole("region", { name: "Warnings" });
    const before = asked.filter(([cmd]) => cmd === "plane_doctor").length;

    await userEvent.click(within(warnings).getByRole("button", { name: /^Fix schema$/ }));

    expect(asked).toContainEqual(["plane_doctor_fix", { plane: PLANE, fix: "reinit" }]);
    expect(await within(dialog).findByText("✓ Reinitialized: created personas/")).toBeVisible();
    // The button it was pressed on goes once the row is clean, so the keyboard lands on what
    // the fix said rather than on the page.
    await waitFor(() => expect(within(dialog).getByRole("status", { name: "Fix" })).toHaveFocus());
    // Checked again, at the depth the open dialog shows, and the row has moved.
    await waitFor(() =>
      expect(
        within(within(dialog).getByRole("region", { name: "Passed" })).getByText("schema"),
      ).toBeInTheDocument(),
    );
    const after = asked.filter(([cmd]) => cmd === "plane_doctor").slice(before);
    expect(after).toContainEqual(["plane_doctor", { plane: PLANE, full: true }]);
    expect(within(dialog).queryByRole("button", { name: /^Fix schema$/ })).toBeNull();
  });

  it("names the row it fixes, and keeps the id where a mouse can read it", async () => {
    mockIPC((cmd) => (cmd === "plane_doctor" ? report([missing]) : null));
    render(<Wired />);
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");

    const fix = await within(dialog).findByRole("button", { name: /^Fix schema$/ });
    expect(tipOf(fix)).toEqual("purlis doctor --fix reinit");
  });

  it("draws Fix on each row the first wave of fixes covers", async () => {
    // FX-2: the rows and the ids the core gives them.
    const fixable: Array<[string, DoctorFix]> = [
      ["plugin install", "plugin-install"],
      ["plugin", "plugin-install"],
      ["plugin files", "plugin-install"],
      ["harness profiles", "local-ignore"],
      ["memory indexes", "memory-optimize"],
      ["inventory", "discover"],
    ];
    mockIPC((cmd) =>
      cmd === "plane_doctor"
        ? report(fixable.map(([name, fix]) => row(name, "warn", { fix })))
        : null,
    );
    render(<Wired />);
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");

    for (const [name, fix] of fixable) {
      const pressable = await within(dialog).findByRole("button", { name: `Fix ${name}` });
      expect(tipOf(pressable)).toEqual(`purlis doctor --fix ${fix}`);
    }
  });

  it("forgets what the last fix said once the dialog closes", async () => {
    mockIPC((cmd) => {
      if (cmd === "plane_doctor") return report([missing]);
      if (cmd === "plane_doctor_fix")
        return { fix: "reinit", refused: null, said: ["✓ created personas/"], complete: true };
      return null;
    });
    render(<Wired />);
    await userEvent.click(button());
    let dialog = await screen.findByRole("dialog");
    await userEvent.click(await within(dialog).findByRole("button", { name: /^Fix schema$/ }));
    expect(await within(dialog).findByText("✓ created personas/")).toBeVisible();

    await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    await userEvent.click(button());

    dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByText("✓ created personas/")).toBeNull();
  });

  it("drops a fix that answers after the project changed", async () => {
    // The plane a fix was asked of is not the one on screen any more: its answer is about
    // another project and must not be drawn over this one.
    let answer: ((value: unknown) => void) | undefined;
    mockIPC((cmd) => {
      if (cmd === "plane_doctor") return report([missing]);
      if (cmd === "plane_doctor_fix")
        return new Promise((resolve) => {
          answer = resolve;
        });
      return null;
    });
    const { result, rerender } = renderHook(({ plane }) => useDoctor(plane), {
      initialProps: { plane: PLANE },
    });
    await waitFor(() => expect(result.current.report).toBeDefined());
    result.current.fix?.("reinit");
    // Waited for, not assumed: the IPC call can be made before React has drawn the state
    // that says a fix is on its way.
    await waitFor(() => expect(answer).toBeDefined());
    await waitFor(() => expect(result.current.fixing).toBe("reinit"));

    rerender({ plane: "/home/dev/other" });
    // Answered inside `act`, which returns once the answer's promise chain has run and every
    // state update it made has been drawn: a macrotask after the resolve runs only once all
    // the microtasks the answer queued have.
    await act(async () => {
      answer?.({ fix: "reinit", refused: null, said: ["✓ created personas/"], complete: true });
      await new Promise((resolve) => setTimeout(resolve, 0));
    });

    expect(result.current.fixed).toBeUndefined();
    expect(result.current.fixing).toBeUndefined();
    // Nor is it waiting for the window to come back to the project it was about.
    rerender({ plane: PLANE });
    expect(result.current.fixed).toBeUndefined();
  });

  it("forgets the last fix when the project changes", async () => {
    mockIPC((cmd) => {
      if (cmd === "plane_doctor") return report([missing]);
      if (cmd === "plane_doctor_fix")
        return { fix: "reinit", refused: null, said: ["✓ created personas/"], complete: true };
      return null;
    });
    const { result, rerender } = renderHook(({ plane }) => useDoctor(plane), {
      initialProps: { plane: PLANE },
    });
    await waitFor(() => expect(result.current.report).toBeDefined());
    result.current.fix?.("reinit");
    await waitFor(() => expect(result.current.fixed).toBeDefined());

    rerender({ plane: "/home/dev/other" });

    await waitFor(() => expect(result.current.fixed).toBeUndefined());
  });

  it("says why a fix was refused", async () => {
    mockIPC((cmd) => {
      if (cmd === "plane_doctor") return report([missing]);
      if (cmd === "plane_doctor_fix")
        return {
          fix: "reinit",
          refused: "this project requires the feature memory-proposals",
          said: [],
          complete: false,
        };
      return null;
    });
    render(<Wired />);
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(await within(dialog).findByRole("button", { name: /^Fix schema$/ }));

    expect(await within(dialog).findByText(/requires the feature memory-proposals/)).toBeVisible();
  });

  it("draws no Fix button on a row charter cannot fix", async () => {
    render(<Health doctor={state({ report: report([row("index lock", "warn")]) })} />);
    await userEvent.click(button());

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("button", { name: /^Fix index lock$/ })).toBeNull();
  });
});

describe("the git identity form (FX-3)", () => {
  function Wired() {
    return <Health doctor={useDoctor(PLANE)} />;
  }

  const unset = row("git identity", "fail", {
    detail: "not set: user.name, user.email",
    fix: "git-identity",
  });
  const set = row("git identity", "ok", { detail: "Ann Example <ann@example.invalid>" });

  async function openForm() {
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");
    const blockers = await within(dialog).findByRole("region", { name: "Blockers" });
    await userEvent.click(within(blockers).getByRole("button", { name: /^Fix git identity$/ }));
    const form = await within(dialog).findByRole("form", { name: "Git identity" });
    return { dialog, form };
  }

  it("opens a form for the name and the email, writes them, says so and checks again", async () => {
    const asked: Array<[string, unknown]> = [];
    let fixed = false;
    mockIPC((cmd, args) => {
      asked.push([cmd, args]);
      if (cmd === "plane_doctor") return report([fixed ? set : unset]);
      if (cmd === "plane_doctor_fix_identity") {
        fixed = true;
        return {
          kind: "fixed",
          fixed: {
            fix: "git-identity",
            refused: null,
            said: ["✓ set user.name = Ann Example (global git config)"],
            complete: true,
          },
        };
      }
      return null;
    });
    render(<Wired />);
    const { dialog, form } = await openForm();
    // A fix that takes input is not applied by the button alone.
    expect(asked.map(([cmd]) => cmd)).not.toContain("plane_doctor_fix");

    await userEvent.type(within(form).getByLabelText("Name"), "Ann Example");
    await userEvent.type(within(form).getByLabelText("Email"), "ann@example.invalid");
    await userEvent.click(within(dialog).getByRole("button", { name: "Set identity" }));

    expect(asked).toContainEqual([
      "plane_doctor_fix_identity",
      { plane: PLANE, name: "Ann Example", email: "ann@example.invalid" },
    ]);
    expect(
      await within(dialog).findByText("✓ set user.name = Ann Example (global git config)"),
    ).toBeVisible();
    await waitFor(() =>
      expect(
        within(within(dialog).getByRole("region", { name: "Passed" })).getByText("git identity"),
      ).toBeInTheDocument(),
    );
    expect(within(dialog).queryByRole("form", { name: "Git identity" })).toBeNull();
  });

  it("shows the core's refusal under the field it is about, and keeps what was typed", async () => {
    mockIPC((cmd) => {
      if (cmd === "plane_doctor") return report([unset]);
      if (cmd === "plane_doctor_fix_identity")
        return {
          kind: "invalid",
          name: [],
          email: ["That does not look like an email."],
        };
      return null;
    });
    render(<Wired />);
    const { dialog, form } = await openForm();
    await userEvent.type(within(form).getByLabelText("Name"), "Ann");
    await userEvent.type(within(form).getByLabelText("Email"), "nope");
    await userEvent.click(within(dialog).getByRole("button", { name: "Set identity" }));

    const email = within(form).getByLabelText("Email");
    await waitFor(() => expect(email).toHaveAccessibleDescription(/does not look like an email/));
    // The keyboard goes back to the field the core refused.
    expect(email).toHaveFocus();
    // Heard once, as the dialog's form says a refused send (#3291); the words are the field's.
    expect(within(dialog).getByRole("alert")).toHaveTextContent(
      "Email: That does not look like an email.",
    );
    expect(within(form).getByLabelText("Name")).not.toHaveAccessibleDescription(/email/);
    expect(email).toHaveValue("nope");
    // Nothing was fixed, so nothing says it was.
    expect(within(dialog).queryByRole("status", { name: "Fix" })).toBeNull();
  });

  it("goes away on Cancel without asking the core", async () => {
    const asked: string[] = [];
    mockIPC((cmd) => {
      asked.push(cmd);
      return cmd === "plane_doctor" ? report([unset]) : null;
    });
    render(<Wired />);
    const { dialog } = await openForm();

    // The form's answers are the dialog's while it is open, in its footer: Cancel first and the
    // main action last, where it is in every dialog (#2910).
    expect(answersOf(dialog)).toEqual(["Cancel", "Set identity"]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(within(dialog).queryByRole("form", { name: "Git identity" })).toBeNull();
    expect(answersOf(dialog)).toEqual(["Close", "Check again"]);
    expect(asked).not.toContain("plane_doctor_fix_identity");
  });
});

describe("the git identity form fills in, never replaces (FX-3, D-FX3-8)", () => {
  function Wired() {
    return <Health doctor={useDoctor(PLANE)} />;
  }
  const noEmail = row("git identity", "fail", {
    detail: "not set: user.email",
    fix: "git-identity",
  });

  it("opens on the first field to fill, from a Fix button that names it", async () => {
    mockIPC((cmd) => {
      if (cmd === "plane_doctor") return report([noEmail]);
      if (cmd === "plane_doctor_identity") return { name: "", email: "" };
      return null;
    });
    render(<Wired />);
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");
    const fix = await within(dialog).findByRole("button", { name: /^Fix git identity$/ });
    await userEvent.click(fix);
    const form = await within(dialog).findByRole("form", { name: "Git identity" });

    expect(fix).toHaveAttribute("aria-controls", form.id);
    expect(fix).toHaveAttribute("aria-expanded", "true");
    await waitFor(() => expect(within(form).getByLabelText("Name")).toHaveFocus());
  });

  it("shows a key that is set locked, starts on the other, and sends only what is missing", async () => {
    const asked: Array<[string, unknown]> = [];
    mockIPC((cmd, args) => {
      asked.push([cmd, args]);
      if (cmd === "plane_doctor") return report([noEmail]);
      if (cmd === "plane_doctor_identity") return { name: "Bea Terminal", email: "" };
      if (cmd === "plane_doctor_fix_identity")
        return {
          kind: "fixed",
          fixed: {
            fix: "git-identity",
            refused: null,
            said: ["✓ set user.email = bea@example.invalid (global git config)"],
            complete: true,
          },
        };
      return null;
    });
    render(<Wired />);
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(
      await within(dialog).findByRole("button", { name: /^Fix git identity$/ }),
    );
    const form = await within(dialog).findByRole("form", { name: "Git identity" });

    const name = within(form).getByLabelText("Name");
    expect(name).toHaveValue("Bea Terminal");
    expect(name).toBeDisabled();
    expect(name).toHaveAccessibleDescription(/Already set/);
    const email = within(form).getByLabelText("Email");
    await waitFor(() => expect(email).toHaveFocus());

    await userEvent.type(email, "bea@example.invalid");
    await userEvent.click(within(dialog).getByRole("button", { name: "Set identity" }));

    expect(asked).toContainEqual([
      "plane_doctor_fix_identity",
      { plane: PLANE, name: "", email: "bea@example.invalid" },
    ]);
  });
});

describe("which doctor findings stand as Notices (#1301, D-1301-1)", () => {
  /** Every fix the doctor offers, each on the row that offers it (core doctor/fix.rs). */
  const findings: Record<string, DoctorRow> = {
    "git-identity": row("git identity", "fail", {
      detail: "not set: user.email",
      fix: "git-identity",
    }),
    "memory-optimize": row("memory indexes", "warn", {
      detail: "0 dangling, 2 unindexed",
      fix: "memory-optimize",
    }),
    "plugin-install": row("plugin install", "warn", { fix: "plugin-install" }),
    reinit: row("schema", "warn", { fix: "reinit" }),
    "local-ignore": row("harness profiles", "warn", { fix: "local-ignore" }),
    discover: row("inventory", "warn", { fix: "discover" }),
    "persona-agents": row("personas", "warn", { fix: "persona-agents" }),
    "handoff-rule": row("handoff gate", "warn", { fix: "handoff-rule" }),
    "set-vouches-aside": row("vouches", "warn", { fix: "set-vouches-aside" }),
    // D-1301-2: the doctor's layout row (#1289) offers this fix now, and it still stays in the
    // dialog: the Inbox stands it as an alert, and a second standing place would say it twice.
    "workspace-reinit": row("workspace layout", "warn", {
      detail: "1 workspace behind: alpha",
      fix: "workspace-reinit",
    }),
  };

  function draw(rows: DoctorRow[], over: Partial<DoctorState> = {}, dismissed: string[] = []) {
    const fix = vi.fn();
    const settle = vi.fn();
    render(
      <DoctorNotices
        doctor={state({ report: report(rows), fix, ...over })}
        dismissed={new Set(dismissed)}
        dismiss={() => {}}
        settle={settle}
      />,
    );
    return { fix, settle };
  }

  const causes = () =>
    [...document.querySelectorAll("[data-cause]")].map((one) => one.getAttribute("data-cause"));

  /** Opens the doctor's one line to its list (#5645), and returns the list. */
  async function opened(): Promise<HTMLElement> {
    await userEvent.click(screen.getByRole("button", { name: "Show findings" }));
    return screen.getByRole("list", { name: "Doctor findings" });
  }

  it("lists an unindexed memory in the doctor's line, whose Fix links it, with no form", async () => {
    const { fix } = draw([findings["memory-optimize"]]);

    expect(screen.getByText("Doctor: 1 finding").closest("[data-cause]")).toHaveAttribute(
      "data-cause",
      "doctor-finding:*",
    );
    const list = await opened();
    await userEvent.click(within(list).getByRole("button", { name: "Fix memory indexes" }));
    expect(fix).toHaveBeenCalledWith("memory-optimize");
    expect(screen.queryByRole("form")).toBeNull();
  });

  it("stands every finding as one line, and fixes from it only the findings of D-1301-1 (#5645)", async () => {
    // A doctor that can send git identity's form, so its Fix is offered as the window's is.
    draw(Object.values(findings), { fixIdentity: () => Promise.resolve(undefined) });

    expect(causes()).toEqual(["doctor-finding:*"]);
    expect(screen.getByText("Doctor: 10 findings")).toBeInTheDocument();
    const list = await opened();
    expect(
      within(list)
        .getAllByRole("button", { name: /^Fix / })
        .map((one) => one.getAttribute("aria-label")),
    ).toEqual(["Fix git identity", "Fix memory indexes", "Fix personas"]);
  });

  it("stands no other fix that runs only by its name as a Notice", () => {
    // `by_name_only` in core doctor/fix.rs: the network, this machine's folders, or committed
    // files every teammate pulls, or every recorded vouch dropped. One press in the Inbox is not
    // how those are asked for. The one exception is `persona-agents` (#1990, Q67): the person is
    // the one who removes the files, and the Notice's Fix names it as the dialog's does.
    const byNameOnly = [
      "discover",
      "rename-plane",
      "rename-local",
      "handoff-rule",
      "set-vouches-aside",
    ];
    expect([...FINDINGS_AS_NOTICES.keys()].filter((id) => byNameOnly.includes(id))).toEqual([]);
  });

  it("names each finding by its row, so a clean row lets its dismissal go", () => {
    const { settle } = draw(
      [
        findings["git-identity"],
        row("memory indexes", "ok", { detail: "3 indexes, all linked" }),
        row("personas", "ok"),
      ],
      {},
      ["doctor-finding:memory-optimize"],
    );

    expect(settle).toHaveBeenLastCalledWith("doctor-finding", ["doctor-finding:git-identity"]);
  });

  it("keeps the dismissal of a finding that still stands", () => {
    const { settle } = draw(
      [row("git identity", "ok"), findings["memory-optimize"], row("personas", "ok")],
      {},
      ["doctor-finding:memory-optimize"],
    );

    expect(settle).toHaveBeenLastCalledWith("doctor-finding", ["doctor-finding:memory-optimize"]);
    expect(causes()).toEqual([]);
  });

  it("tells a personas row that warns of something else from the sub-agent files (#1990)", async () => {
    // A persona lint warning carries no fix: it is a finding of its own, with no Fix here, and
    // lets the sub-agent files' dismissal go.
    const { settle } = draw([row("personas", "warn", { detail: "1 draft: devops" })], {}, [
      "doctor-finding:persona-agents",
    ]);

    expect(screen.getByText("Doctor: 1 finding")).toBeInTheDocument();
    expect(within(await opened()).queryByRole("button", { name: /^Fix / })).toBeNull();
    expect(settle.mock.lastCall?.[1]).toEqual(["doctor-finding:personas"]);
  });
});

describe("Move into repos/ asks before anything moves (#5374)", () => {
  function Wired() {
    return <Health doctor={useDoctor(PLANE)} />;
  }
  const outside = row("repos outside repos/", "warn", {
    detail: "2 repos outside repos/: alpha/api, beta/web",
    fix: "move-into-repos",
  });
  const plans: MoveIntoReposPlan[] = [
    { workspace: "alpha", repos: ["api"], unresumable: ["In the clone"], open: [], finishing: [] },
    {
      workspace: "beta",
      repos: ["web"],
      unresumable: ["Held back"],
      open: ["steward 2"],
      finishing: [],
    },
  ];

  async function confirmation(asked: string[], shown: unknown[] = [], planned = plans) {
    mockIPC((cmd, args) => {
      asked.push(cmd);
      if (cmd === "plane_doctor") return report([outside]);
      if (cmd === "plane_doctor_move_into_repos_plan") return planned;
      if (cmd === "plane_doctor_move_into_repos") shown.push((args as { shown: unknown }).shown);
      if (cmd === "plane_doctor_move_into_repos" || cmd === "plane_doctor_fix")
        return {
          fix: "move-into-repos",
          refused: null,
          said: ["✓ alpha: moved api into repos/"],
          complete: true,
        };
      return null;
    });
    render(<Wired />);
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(
      await within(dialog).findByRole("button", { name: /^Fix repos outside repos\/$/ }),
    );
    return screen.findByRole("alertdialog", { name: "Move repos into repos/?" });
  }

  it("names what moves, the workspaces a chat holds back, and the chats started in a repo", async () => {
    const asked: string[] = [];
    const asking = await confirmation(asked);

    expect(within(asking).getByRole("list", { name: "What moves" })).toHaveTextContent(
      "alpha: api",
    );
    expect(within(asking).getByRole("region", { name: "Left as they are" })).toHaveTextContent(
      "beta: steward 2",
    );
    const chats = within(asking).getByRole("region", { name: "Chats that cannot be resumed" });
    expect(chats).toHaveTextContent("In the clone");
    // beta does not move, so its chats lose nothing.
    expect(chats).not.toHaveTextContent("Held back");
    expect(answersOf(asking)).toEqual(["Cancel", "Move repos"]);
    expect(asked).not.toContain("plane_doctor_fix");
  });

  it("moves nothing on Cancel, and on Move repos sends the plan it showed (#5569)", async () => {
    const asked: string[] = [];
    const shown: unknown[] = [];
    const asking = await confirmation(asked, shown);
    await userEvent.click(within(asking).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(asked).not.toContain("plane_doctor_move_into_repos");

    const dialog = screen.getByRole("dialog");
    await userEvent.click(
      within(dialog).getByRole("button", { name: /^Fix repos outside repos\/$/ }),
    );
    const again = await screen.findByRole("alertdialog", { name: "Move repos into repos/?" });
    await userEvent.click(within(again).getByRole("button", { name: "Move repos" }));

    await vi.waitFor(() => expect(asked).toContain("plane_doctor_move_into_repos"));
    expect(shown).toEqual([[plans[0]]]);
    expect(asked).not.toContain("plane_doctor_fix");
  });

  it("never sends a workspace it showed as left as they are, so closing its chat moves nothing there (#5569)", async () => {
    const asked: string[] = [];
    const shown: unknown[] = [];
    const finishing: MoveIntoReposPlan = {
      workspace: "gamma",
      repos: [],
      unresumable: [],
      open: [],
      finishing: ["lib"],
    };
    const asking = await confirmation(asked, shown, [...plans, finishing]);
    expect(within(asking).getByRole("region", { name: "Left as they are" })).toHaveTextContent(
      "beta",
    );

    await userEvent.click(within(asking).getByRole("button", { name: "Move repos" }));

    await vi.waitFor(() => expect(shown).toHaveLength(1));
    expect(shown).toEqual([[plans[0], finishing]]);
  });

  it("names a move cut short, and offers to finish it with nothing left to move (#5569)", async () => {
    const asked: string[] = [];
    const asking = await confirmation(
      asked,
      [],
      [{ workspace: "alpha", repos: [], unresumable: [], open: [], finishing: ["api"] }],
    );

    expect(within(asking).getByRole("region", { name: "Cut short" })).toHaveTextContent(
      "alpha: api",
    );
    expect(within(asking).queryByRole("list", { name: "What moves" })).toBeNull();
    expect(answersOf(asking)).toEqual(["Cancel", "Move repos"]);
  });
});

describe("Move into repos/ applies nothing when what it would do cannot be read (#5374)", () => {
  function Wired() {
    return <Health doctor={useDoctor(PLANE)} />;
  }

  it("says why, offers only Cancel, and never sends the fix", async () => {
    const asked: string[] = [];
    mockIPC((cmd) => {
      asked.push(cmd);
      if (cmd === "plane_doctor")
        return report([
          row("repos outside repos/", "warn", {
            detail: "1 repo outside repos/: alpha/api",
            fix: "move-into-repos",
          }),
        ]);
      if (cmd === "plane_doctor_move_into_repos_plan") throw new Error("the plane is locked");
      if (cmd === "plane_doctor_fix")
        return { fix: "move-into-repos", refused: null, said: [], complete: true };
      return null;
    });
    render(<Wired />);
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(
      await within(dialog).findByRole("button", { name: /^Fix repos outside repos\/$/ }),
    );

    const asking = await screen.findByRole("alertdialog", { name: "Move repos into repos/?" });
    expect(asking).toHaveTextContent("the plane is locked");
    expect(answersOf(asking)).toEqual(["Cancel"]);
    await userEvent.click(within(asking).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(asked).toContain("plane_doctor_move_into_repos_plan");
    expect(asked).not.toContain("plane_doctor_fix");
  });
});
