// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The button family's lint** (`lint.js` beside this file, #2904): what it refuses and what it
 * lets through, on code a screen would really write.
 */
import { rules, tester } from "../lint.testkit";

tester.run("purlis/button-family", rules["button-family"], {
  valid: [
    { code: `<Button variant="primary" className="notice-go">Go</Button>` },
    { code: `<div className="answer">x</div>` },
    { code: `<li className="ui-row">x</li>` },
  ],
  invalid: [
    {
      code: `<button className="ui-button">Save</button>`,
      errors: [{ messageId: "raw" }, { messageId: "oldClass" }],
    },
    {
      code: `<Button className="ui-button-primary">Save</Button>`,
      errors: [{ messageId: "oldClass" }],
    },
    {
      code: "<a className={`go ${on ? 'ui-button-ghost' : ''}`}>Go</a>",
      errors: [{ messageId: "oldClass" }],
    },
    {
      code: `<div className={clsx("x", on && "ui-button-sm")}>Go</div>`,
      errors: [{ messageId: "oldClass" }],
    },
    {
      code: `<div className={["ui-button-row", "x"].join(" ")}>Go</div>`,
      errors: [{ messageId: "oldClass" }],
    },
    // An action drawn by hand is an error now the button family has moved.
    { code: `<button onClick={go}>Delete</button>`, errors: [{ messageId: "raw" }] },
    {
      code: `<button className="tab-close" onClick={go}>×</button>`,
      errors: [{ messageId: "raw" }],
    },
    // No role or class lets a raw button through any more (#2930), not even a family's own.
    { code: `<button role="tab" aria-selected>Chats</button>`, errors: [{ messageId: "raw" }] },
    {
      code: `<button className={clsx("ui-tabs-control closer", { keeps })}>×</button>`,
      errors: [{ messageId: "raw" }],
    },
    { code: `<button className="bare">x</button>`, errors: [{ messageId: "raw" }] },
    { code: `<button className="closer">×</button>`, errors: [{ messageId: "raw" }] },
  ],
});

tester.run("purlis/button-at-work", rules["button-at-work"], {
  valid: [
    { code: `<Button pending={busy} pendingSays="Pushing…" onPress={push}>Push</Button>` },
    { code: `<Button unavailable={busy} onPress={cancel}>Cancel</Button>` },
    { code: `<Button isDisabled={name === ""} onPress={add}>Add</Button>` },
    // What a function in the expression does is not what disables the button.
    { code: `<Button isDisabled={rows.some((row) => row.busy)} onPress={add}>Add</Button>` },
    // Nor is what a call is given, a hook's name, or how many something is.
    { code: `<Button isDisabled={!savable(saving)} onPress={save}>Save</Button>` },
    { code: `const now = useSaving(); <Button isDisabled={now === undefined}>Save</Button>` },
    { code: `<Button isDisabled={adding.length === 0} onPress={apply}>Apply</Button>` },
    { code: `<Button isDisabled={editing.stale !== undefined}>Save</Button>` },
    // Off exactly while its tooltip says why, it keeps the focus (#3116).
    {
      code: `const why = busy ? "Wait." : undefined;
             <Button isDisabled={why !== undefined} tooltip={why}>Install all</Button>`,
    },
    // A word in -ing that names no act under way.
    { code: `<Button isDisabled={missing || setting === undefined}>Add</Button>` },
    // Another element's own busy state is no button's.
    { code: `<p aria-busy="true">Reading…</p>` },
    { code: `<Row aria-disabled={busy}>x</Row>` },
  ],
  invalid: [
    {
      code: `<Button aria-busy={busy} aria-disabled={busy || undefined}>Allow</Button>`,
      errors: [{ messageId: "byHand" }, { messageId: "byHand" }],
    },
    {
      code: `<IconButton icon={<Send />} aria-label="Send" aria-disabled={empty} />`,
      errors: [{ messageId: "byHand", data: { name: "aria-disabled" } }],
    },
    {
      code: `<Button isDisabled={busy} onPress={push}>Push the branch</Button>`,
      errors: [{ messageId: "disabled", data: { name: "busy" } }],
    },
    {
      code: `<Button isDisabled={now.busy || name.trim() === ""}>Add</Button>`,
      errors: [{ messageId: "disabled" }],
    },
    { code: `<Button isDisabled={!saving}>Save</Button>`, errors: [{ messageId: "disabled" }] },
    // Any act under way, whatever it is called (#10844's review): by its name's form, not a list.
    ...[
      "raising",
      "recording",
      "skipping",
      "trying",
      "reading",
      "restoring",
      "savingLimit",
      "askBusy",
    ].map((name) => ({
      code: `<Button isDisabled={${name}}>Go</Button>`,
      errors: [{ messageId: "disabled", data: { name } }],
    })),
    // A tooltip that is there for another reason keeps no focus while it works.
    {
      code: `<Button isDisabled={off !== undefined || saving} tooltip={off}>Save</Button>`,
      errors: [{ messageId: "disabled", data: { name: "saving" } }],
    },
    // Folded into a const, one level down.
    {
      code: `const ready = named && !making; <Button isDisabled={!ready}>Make</Button>`,
      errors: [{ messageId: "disabled", data: { name: "making" } }],
    },
    // And a phase that says it in a word.
    {
      code: `<Button isDisabled={at.at === "recording"}>Go</Button>`,
      errors: [{ messageId: "disabled", data: { name: "recording" } }],
    },
  ],
});

/** An answer's object, as a dialog or a review page is given it. */
const answer = (name: string) => ({ messageId: "answer", data: { name } });

// #9835: what a dialog's main action says while it works, read from the object it is given as.
tester.run("purlis/button-at-work, a dialog's answers", rules["button-at-work"], {
  valid: [
    `<Dialog main={{ isDisabled: missing, "aria-disabled": busy || undefined }} />`,
    // Always tipped, it keeps the focus (#3116).
    `<Dialog main={{ isDisabled: busy, tooltip: BUSY }} />`,
    `<Dialog main={{ isDisabled: busy, tooltip: "Wait for the check" }} />`,
    `<Dialog main={{ isDisabled: busy, tooltip: tipOf(busy) }} />`,
    `<Dialog main={{ isDisabled: same(a, b), onPress: () => go(busy) }} />`,
    `const ready = name !== ""; <Dialog main={{ isDisabled: !ready, "aria-busy": making }} />`,
    // Its tooltip is there exactly when it is disabled.
    `<Dialog main={{ isDisabled: busy, tooltip: busy ? BUSY : undefined }} />`,
    `const why = sending ? "Opening." : undefined;
     <Dialog main={{ isDisabled: why !== undefined || none, tooltip: why }} />`,
    // Built elsewhere: not read.
    `<Dialog main={make({ isDisabled: busy })} />`,
  ],
  invalid: [
    { code: `<Dialog main={{ isDisabled: busy, onPress: go }} />`, errors: [answer("busy")] },
    { code: `<Dialog alternative={{ isDisabled: busy }} />`, errors: [answer("busy")] },
    { code: `const page = { main: { isDisabled: deleting } };`, errors: [answer("deleting")] },
    {
      code: `<Dialog main={{ isDisabled: same(a, b) || busy, onPress: go }} />`,
      errors: [answer("busy")],
    },
    // A tooltip that may be left out keeps no focus.
    ...["why ? WHY : undefined", "shown && WHY", "hint", "props.hint"].map((tip) => ({
      code: `<Dialog main={{ isDisabled: busy, tooltip: ${tip} }} />`,
      errors: [answer("busy")],
    })),
    {
      code: `const why = sending ? "Opening." : undefined;
             <Dialog main={{ isDisabled: why !== undefined || saving, tooltip: why }} />`,
      errors: [answer("saving")],
    },
    // Folded into a const, one level down (#9953): the nearest of its name.
    {
      code: `const ready = name !== "" && !making; <Dialog main={{ isDisabled: !ready }} />`,
      errors: [answer("making")],
    },
    {
      code: `function One() { const ready = a && !writing; return <Dialog main={{ isDisabled: !ready }} />; }
             function Two() { const ready = b; return <Dialog main={{ isDisabled: !ready }} />; }`,
      errors: [answer("writing")],
    },
    // Each branch of a condition.
    {
      code: `<Dialog main={a ? { isDisabled: sending } : { isDisabled: saving }} />`,
      errors: [answer("sending"), answer("saving")],
    },
    {
      code: `const page = { alternative: shown ? { isDisabled: comparing } : undefined };`,
      errors: [answer("comparing")],
    },
  ],
});
