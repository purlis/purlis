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
    { code: `<Button pending={busy} pendingSays="Pushing…" onPress={push}>Push it</Button>` },
    { code: `<Button unavailable={busy} onPress={cancel}>Cancel</Button>` },
    { code: `<Button isDisabled={name === ""} onPress={add}>Add</Button>` },
    // What a function in the expression does is not what disables the button.
    { code: `<Button isDisabled={rows.some((row) => row.busy)} onPress={add}>Add</Button>` },
    // Nor is a hook's name, or how many something is.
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
    // A component's own `disabled` told apart from what it lacks, or a file's own const.
    { code: `function Go({ disabled, name }) { return <Button isDisabled={name === ""} />; }` },
    { code: `const disabled = name === ""; <Button isDisabled={disabled}>Go</Button>` },
    { code: `<StatusItem pending={busy} isDisabled={off !== undefined}>Save</StatusItem>` },
    { code: `<CardButton unavailable={busy} title="acme/app" />` },
    // Words of more than one keep their room at rest, and words not written out are not read.
    { code: `<Button pending={busy} pendingSays="Pushing…">Push the branch</Button>` },
    { code: `<Button pending={busy} pendingSays="Merging…">{merge.label}</Button>` },
    {
      code: `<Button pending={busy} pendingSays="Trying…">{done ? "Try again" : "Try it"}</Button>`,
    },
    // `disabled` the file worked out, or a hook said, is not handed on.
    { code: `const { disabled } = useRow(); <Button isDisabled={disabled}>Go</Button>` },
    {
      code: `const off = { disabled: name === "" }; <Button isDisabled={off.disabled}>Go</Button>`,
    },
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
    // Handed to a call, or looked up in what is under way (#10877's review).
    ...["Boolean(saving)", "!savable(saving)", "saving[id]", "saving.has(id)"].map((flag) => ({
      code: `<Button isDisabled={${flag}}>Go</Button>`,
      errors: [{ messageId: "disabled", data: { name: "saving" } }],
    })),
    // Every family that is pressed.
    ...["StatusItem", "CardButton", "IconButton"].map((family) => ({
      code: `<${family} isDisabled={busy} onPress={go} />`,
      errors: [{ messageId: "disabled", data: { name: "busy" } }],
    })),
    // A component's own `disabled` handed on: what it is given is in another file.
    ...["disabled", "isDisabled"].map((name) => ({
      code: `function Go({ ${name} }) { return <Button isDisabled={${name}}>Go</Button>; }`,
      errors: [{ messageId: "handedOn", data: { name } }],
    })),
    // However it is taken, and beside what else.
    ...[
      `function Go(props) { return <Button isDisabled={props.disabled} />; }`,
      `function Go({ disabled, x }) { return <Button isDisabled={disabled || x} />; }`,
      `function Go(props) { const { disabled } = props; return <Button isDisabled={disabled} />; }`,
      `function Go({ disabled: off }) { return <Button isDisabled={off} />; }`,
      `function Go({ disabled: off = false }) { return <Button isDisabled={!!off} />; }`,
      `function Go({ reset }) { return <Button isDisabled={reset.disabled} />; }`,
      `function Go({ disabled, x }) { const off = disabled || x; return <Button isDisabled={off} />; }`,
      `const go = (one) => <Button isDisabled={one.disabled} />;`,
    ].map((code) => ({
      code,
      errors: [{ messageId: "handedOn", data: { name: "disabled" } }],
    })),
    // A one-word button is as wide as its word, whichever of its words it says.
    ...["Save", '{"Save"}', '{done ? "Save" : "Saved"}', '{done ? "Save all" : "Save"}'].map(
      (words) => ({
        code: `<Button pending={saving} pendingSays="Saving…">${words}</Button>`,
        errors: [{ messageId: "oneWord", data: { word: "Save" } }],
      }),
    ),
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
    // Its own word stands over what it spreads.
    `const atWork = () => ({ isDisabled: busy }); <Dialog main={{ ...atWork(), isDisabled: none }} />`,
    // Built elsewhere: not read.
    `<Dialog main={{ onPress: go, ...props.main }} />`,
    `<Dialog main={make({ isDisabled: busy })} />`,
  ],
  invalid: [
    { code: `<Dialog main={{ isDisabled: busy, onPress: go }} />`, errors: [answer("busy")] },
    { code: `<Dialog alternative={{ isDisabled: busy }} />`, errors: [answer("busy")] },
    { code: `<Dialog cancel={{ isDisabled: busy }} />`, errors: [answer("busy")] },
    // Given back by a function of the file, each of its returns, however it is written.
    {
      code: `const main = () => { switch (step) {
               case "key": return { isDisabled: at === "making" };
               default: return { isDisabled: at === "checking" }; } };
             <Dialog main={main()} />`,
      errors: [answer("making"), answer("checking")],
    },
    {
      code: `function main() { return { isDisabled: busy }; } <Dialog main={main()} />`,
      errors: [answer("busy")],
    },
    {
      code: `const main = () => ({ isDisabled: busy }); <Dialog main={main()} />`,
      errors: [answer("busy")],
    },
    { code: `const page = { main: { isDisabled: deleting } };`, errors: [answer("deleting")] },
    // What it spreads, where the file says it.
    {
      code: `const atWork = () => ({ isDisabled: busy }); <Dialog main={{ onPress: go, ...atWork() }} />`,
      errors: [answer("busy")],
    },
    {
      code: `<Dialog main={{ ...(slow && { isDisabled: busy }) }} />`,
      errors: [answer("busy")],
    },
    // A `disabled` it was given.
    {
      code: `function Ask({ disabled }) { return <Dialog main={{ isDisabled: disabled }} />; }`,
      errors: [{ messageId: "handedOn", data: { name: "disabled" } }],
    },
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
