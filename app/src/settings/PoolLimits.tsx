// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useId, useRef, useState } from "react";
import type { PoolCodeFile, PoolCodeSettingRow, PoolLimitGroup, PoolLimitRow } from "../bindings";
import { Notice } from "../Notice";
import {
  KEPT,
  askLimits,
  checkLimit,
  namesSaid,
  replaceRunner,
  rereadPools,
  resetPoolCode,
  saveLimits,
  setPoolCode,
  signedInThere,
  useKept,
  usePools,
} from "../pools";
import { Badge } from "../ui/badge/Badge";
import { Button } from "../ui/button/Button";
import { AlertDialog } from "../ui/dialog/Dialog";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { TextField } from "../ui/field/Field";
import { Choice, SettingRow } from "./components";

/** What the page says of limits, over its groups (A1, Q11). */
const ABOUT =
  "Every default is already the best value, so most people never change these. A limit left empty follows the default as it improves. One you set stays, and is marked.";

/**
 * What Replace does, said before it does it (#4286, Q13): running chats carry on where they are,
 * and nothing stops them. Its sign-ins follow only once the old runner has drained.
 */
const REPLACE_SAID =
  "purlis makes a new runner held to this pool's limits, and new chats start there. Chats running now carry on on the old runner until they end: this interrupts none of them. If the old runner stops first, its chats end with it, and purlis keeps it until you bring their conversations back or discard them in Devices. Once the last one ends, purlis removes the old runner with what chats left in it, and its sign-ins follow to the new one. Until then a profile signs in again on the new runner, and both runners use this machine.";

/** A value as the box holds it: CPUs are held in thousandths, and written as a person writes them. */
const typedOf = (row: PoolLimitRow, value: number): string =>
  String(row.unit === "CPUs" ? value / 1000 : value);

/** **Replace pool {pool}'s runner?**, asked before it is: what happens to its running chats. */
export function ReplaceRunner({
  pool,
  onCurrentImage = false,
  onCancel,
  onReplace,
}: {
  pool: string;
  /** The new runner is on the current image, which the old one is not (#5175). */
  onCurrentImage?: boolean;
  onCancel: () => void;
  onReplace: () => void;
}) {
  const signedIn = signedInThere(usePools().profiles[pool]);
  return (
    <AlertDialog
      onClose={onCancel}
      title={`Replace pool ${pool}'s runner?`}
      description={
        <p className="came-back ui-text-secondary">
          {onCurrentImage
            ? REPLACE_SAID.replace("a new runner held", "a new runner on the current image, held")
            : REPLACE_SAID}
          {signedIn.length > 0 && ` Signed in there now: ${namesSaid(signedIn)}.`}
        </p>
      }
      main={{ children: "Replace the runner", onPress: onReplace }}
    />
  );
}

/**
 * **A change waiting for the runner to be replaced** (#4286): what changed, and Replace, drawn only
 * while one waits. Nothing is interrupted unless the person presses it, and it asks first.
 */
function ChangeWaits({
  pool,
  plane,
  waiting,
}: {
  pool: string;
  plane?: string;
  waiting: readonly string[];
}) {
  const [asking, setAsking] = useState(false);
  const [replacing, setReplacing] = useKept(pool, KEPT.replacing, false);
  const [why, setWhy] = useKept<string | undefined>(pool, KEPT.replaceRefused, undefined);
  const replace = async () => {
    setAsking(false);
    setReplacing(true);
    setWhy(undefined);
    setWhy(await replaceRunner(pool, plane));
    setReplacing(false);
  };
  return (
    <>
      <Notice
        cause={`pool-limit-waits:${pool}`}
        tone="attention"
        fixes={[
          {
            label: replacing ? "Replacing…" : "Replace the runner…",
            onPress: () => setAsking(true),
            busy: replacing,
          },
        ]}
      >
        {`Waiting for this runner to be replaced: ${waiting.join(", ")}. Until then it runs as it was made.`}
      </Notice>
      {why !== undefined && (
        <Notice
          cause={`pool-replace-failed:${pool}`}
          tone="trouble"
          fixes={[{ label: "Try again", onPress: () => void replace(), busy: replacing }]}
          onDismiss={() => setWhy(undefined)}
        >
          {`The runner was not replaced, and nothing changed for its chats: ${why}`}
        </Notice>
      )}
      {asking && (
        <ReplaceRunner
          pool={pool}
          onCancel={() => setAsking(false)}
          onReplace={() => void replace()}
        />
      )}
    </>
  );
}

/**
 * **A pool's limits** (#4285, spec #4275, the person's choice of variant B): folded under the
 * pool's row, grouped by what they affect, with the uncommon ones under Advanced.
 *
 * **It draws whatever the core's list holds** (`purlis_core::poollimits`), and names no limit
 * here: a limit added there reaches this page as it is, and a group with none isn't drawn.
 *
 * **Each limit** ({@link LimitRow}) shows its plain name, its unit, its default, a mark on a value
 * the person set, and Reset. Its box is empty while it follows purlis's default, which it shows
 * greyed. What is typed is checked by the core as it is typed, and saved on leaving the box or on
 * Enter, never on the window losing the focus. A refused value stays in the box, unsaved, with why
 * under it, and Reset clears it. An emptied box is a reset, and Escape puts back what is held.
 *
 * **A limit shaping the runner** (#4286) waits for it to be replaced ({@link ChangeWaits}): chats
 * running now carry on on the old runner.
 *
 * **One row's saves run in order** ({@link LimitRow}), so a Reset pressed just after typing, whose
 * press leaves the box and so saves what was typed, is what holds at the end.
 */
export function PoolLimits({ pool, plane }: { pool: string; plane?: string }) {
  const read = usePools().limits[pool];
  useEffect(() => {
    void askLimits(pool);
  }, [pool]);
  const shown = read !== undefined && "groups" in read ? read : undefined;
  // Left open, it is open as the person comes back, over a value refused there.
  const [open, setOpen] = useKept(pool, "limits.open", false);
  // The pool's row says its limits in a line: a value changed here reaches it.
  const values = shown
    ? [...shown.groups.flatMap((group) => group.limits), ...shown.advanced]
        .map((row) => `${row.key}=${row.set ?? ""}`)
        .join()
    : undefined;
  const valuesRead = useRef(values);
  useEffect(() => {
    if (valuesRead.current !== undefined && valuesRead.current !== values) void rereadPools();
    valuesRead.current = values;
  }, [values]);
  const set = shown
    ? [...shown.groups.flatMap((group) => group.limits), ...shown.advanced].filter(
        (row) => row.set !== null,
      ).length
    : 0;
  return (
    <Disclosure
      className="pool-limits"
      label={`Limits of pool ${pool}`}
      level={4}
      isExpanded={open}
      trail={set > 0 ? <Badge variant="accent">{`${set} set by you`}</Badge> : undefined}
      // Saved elsewhere meanwhile, say from a refused start in another window.
      onExpandedChange={(to) => {
        setOpen(to);
        if (to) void askLimits(pool);
      }}
    >
      {read === undefined && <p className="ui-setting-help ui-text-secondary">Reading…</p>}
      {read !== undefined && "trouble" in read && (
        <>
          <p className="ui-setting-help ui-text-secondary" role="alert">
            {read.trouble}
          </p>
          <Button size="sm" onPress={() => void askLimits(pool)}>
            Read again
          </Button>
        </>
      )}
      {shown && (
        <div className="pool-limits-body">
          <p className="ui-setting-help ui-text-secondary">{ABOUT}</p>
          {shown.waiting.length > 0 && (
            <ChangeWaits pool={pool} plane={plane} waiting={shown.waiting} />
          )}
          {shown.groups.map((group) => (
            <Group key={group.label} pool={pool} group={group} />
          ))}
          {shown.advanced.length > 0 && (
            <Disclosure className="pool-limits-advanced" label="Advanced" level={5}>
              {shown.advanced.map((row) => (
                <LimitRow key={row.key} pool={pool} row={row} />
              ))}
            </Disclosure>
          )}
        </div>
      )}
    </Disclosure>
  );
}

/**
 * **The file of every pool's code settings, where it can't all be used** (#9343, D3): the Code
 * group's alone. One that can't be read is said with Reset, which writes it anew with every pool
 * on its defaults; one a newer purlis wrote is said, and never reset.
 */
function CodeFile({ pool, file }: { pool: string; file: PoolCodeFile }) {
  const [resetting, setResetting] = useState(false);
  const [why, setWhy] = useState<string>();
  const [put, setPut] = useState(false);
  const reset = async () => {
    setResetting(true);
    setWhy(undefined);
    setWhy(await resetPoolCode(pool));
    setResetting(false);
  };
  if (file.state === "newer") {
    return put ? null : (
      <Notice cause={`pool-code-file-newer:${pool}`} tone="news" onDismiss={() => setPut(true)}>
        A newer purlis wrote this machine's code settings, so this one uses the settings it knows
        and leaves the rest as they are. It never resets them: update purlis to use them all.
      </Notice>
    );
  }
  return (
    <>
      <Notice
        cause={`pool-code-file-unreadable:${pool}`}
        tone="trouble"
        fixes={[
          {
            label: resetting ? "Resetting…" : "Reset code settings",
            onPress: () => void reset(),
            busy: resetting,
          },
        ]}
      >
        {`purlis could not read pool-code.json: ${file.why}. Every pool sends code on its safe values until Reset writes the file anew, with every pool on its defaults.`}
      </Notice>
      {why !== undefined && (
        <Notice
          cause={`pool-code-reset-failed:${pool}`}
          tone="trouble"
          fixes={[{ label: "Try again", onPress: () => void reset(), busy: resetting }]}
          onDismiss={() => setWhy(undefined)}
        >
          {`The code settings were not reset, and nothing changed: ${why}`}
        </Notice>
      )}
    </>
  );
}

/** One group: what its limits affect, when a change applies if that is the same for them all. */
function Group({ pool, group }: { pool: string; group: PoolLimitGroup }) {
  const heading = useId();
  return (
    <section className="pool-limits-group" aria-labelledby={heading}>
      <header className="pool-limits-head">
        <h5 id={heading} className="ui-text-heading">
          {group.label}
        </h5>
        <p className="ui-setting-help ui-text-secondary">
          {group.help}
          {group.applies !== null && ` ${group.applies}`}
        </p>
      </header>
      {group.code_file !== null && <CodeFile pool={pool} file={group.code_file} />}
      {group.settings.map((setting) => (
        <CodeSettingRow key={setting.key} pool={pool} setting={setting} />
      ))}
      {group.limits.map((row) => (
        <LimitRow key={row.key} pool={pool} row={row} />
      ))}
    </section>
  );
}

/**
 * **Where a code setting's value comes from**, in a sentence (#9346): nothing more for the default
 * or the person's own, which the badge marks; where it could not be read, what purlis uses.
 */
function originSaid(setting: PoolCodeSettingRow): string | undefined {
  switch (setting.origin) {
    case "default":
    case "you":
      return undefined;
    case "unread":
      return `Its value could not be read, so purlis uses ${setting.value_said}.`;
    case "file_unreadable":
      return `The file of code settings could not be read, so purlis uses ${setting.value_said}.`;
  }
}

/**
 * **One of the pool's code settings** (#9346, design §2): every value it takes in a list, saved as
 * it is picked; what it does; where its value comes from; and Reset to its default, on for a value
 * the person set or one that could not be read. A refused save says why under it, in the core's
 * words, and the list shows what is held. Where the whole file could not be read, the list is out
 * of reach: the Code group's own Reset writes the file anew.
 */
function CodeSettingRow({ pool, setting }: { pool: string; setting: PoolCodeSettingRow }) {
  const [why, setWhy] = useKept<string | undefined>(pool, `code.why.${setting.key}`, undefined);
  // One save after another, and only the newest pick's answer is shown.
  const saves = useRef<Promise<unknown>>(Promise.resolve());
  const picking = useRef(0);
  const save = (typed: string | null) => {
    const mine = ++picking.current;
    setWhy(undefined);
    saves.current = saves.current.then(async () => {
      const refused = await setPoolCode(pool, setting.key, typed);
      if (mine === picking.current) setWhy(refused);
    });
  };
  const set = setting.origin === "you";
  const unread = setting.origin === "unread";
  const said = originSaid(setting);
  return (
    <div className="pool-limit">
      <SettingRow
        label={setting.plain}
        help={setting.help}
        origin={
          said ??
          (set
            ? `${setting.value_said}, set by you. Default ${setting.default_said}.`
            : `${setting.value_said}, the default.`)
        }
        modified={set}
        error={why === undefined ? undefined : [why]}
        reset={{
          label: `Reset to ${setting.default_said}`,
          name: `Reset to ${setting.default_said}: ${setting.plain} on pool ${pool}`,
          disabled: !(set || unread),
          onReset: () => save(null),
        }}
        control={(ids) => (
          <Choice
            ids={ids}
            kind="select"
            value={setting.value}
            disabled={setting.origin === "file_unreadable"}
            options={setting.choices.map((choice, at) => ({
              value: choice,
              label: setting.choices_said[at] ?? choice,
            }))}
            onValueChange={(to) => {
              // A value that could not be read is written even where the safe value is picked.
              if (to !== setting.value || unread) save(to);
            }}
          />
        )}
      />
      <p className="ui-setting-help ui-text-secondary pool-limit-says">
        {set && <Badge variant="accent">You set this</Badge>}
        <span>
          Default {setting.default_said}.{said !== undefined && ` ${said}`}
        </span>
      </p>
    </div>
  );
}

/** One limit: its box and unit, its default, the mark of a value set, and Reset. */
function LimitRow({ pool, row }: { pool: string; row: PoolLimitRow }) {
  const unit = useId();
  const says = useId();
  const refusal = useId();
  // What is typed, until what the core holds replaces it.
  const [typed, setTyped] = useKept<string | undefined>(pool, `limit.typed.${row.key}`, undefined);
  const [why, setWhy] = useKept<string | undefined>(pool, `limit.why.${row.key}`, undefined);
  // The newest typing: an answer about older words is dropped.
  const typing = useRef(0);
  const isSet = row.set !== null;
  const held = row.set === null ? "" : typedOf(row, row.set);
  const type = (to: string) => {
    setTyped(to);
    const mine = ++typing.current;
    if (to.trim() === "") {
      setWhy(undefined);
      return;
    }
    void checkLimit(pool, row.key, to).then((said) => {
      if (mine === typing.current) setWhy(said.status === "error" ? said.error : undefined);
    });
  };
  // One save after another; how many are still to answer, which the last draw can't know of.
  const saves = useRef<Promise<unknown>>(Promise.resolve());
  const saving = useRef(0);
  const save = (value: number | null, mine: number) => {
    saving.current += 1;
    saves.current = saves.current.then(async () => {
      const refused = await saveLimits(pool, [[row.key, value]]);
      saving.current -= 1;
      if (mine !== typing.current) return;
      setWhy(refused);
      if (refused === undefined) setTyped(undefined);
    });
  };
  const commit = async () => {
    if (typed === undefined) return;
    const mine = typing.current;
    if (typed.trim() === "") {
      if (isSet || row.refused !== null || saving.current > 0) save(null, mine);
      else setTyped(undefined);
      return;
    }
    const checked = await checkLimit(pool, row.key, typed);
    if (mine !== typing.current) return;
    if (checked.status === "error") setWhy(checked.error);
    else if (checked.data === row.set && saving.current === 0) setTyped(undefined);
    else save(checked.data, mine);
  };
  const refused = why !== undefined;
  const whole = useRef<HTMLDivElement>(null);
  return (
    <div className="pool-limit" ref={whole}>
      <SettingRow
        label={row.plain}
        reset={{
          label: `Reset to ${row.default_said}`,
          name: `Reset to ${row.default_said}: ${row.plain} on pool ${pool}`,
          // A refused value on a limit never set still has to be clearable.
          disabled: !isSet && !refused && row.refused === null && (typed ?? "") === "",
          onReset: () => {
            const mine = ++typing.current;
            setWhy(undefined);
            setTyped(undefined);
            if (isSet || row.refused !== null || saving.current > 0) save(null, mine);
          },
        }}
        control={(ids) => (
          <span className="pool-limit-edit">
            <TextField
              id={ids.id}
              aria-labelledby={`${ids.labelledBy} ${unit}`}
              aria-describedby={[ids.describedBy, refusal, says].filter(Boolean).join(" ")}
              inputMode="numeric"
              columns={8}
              placeholder={typedOf(row, row.default)}
              value={typed ?? held}
              isInvalid={why !== undefined}
              onChange={type}
              onBlur={(event) => {
                // Still the focused box: it is the window that lost the focus, mid-typing.
                if (document.activeElement !== event.target) void commit();
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void commit();
                } else if (event.key === "Escape" && typed !== undefined) {
                  event.preventDefault();
                  typing.current += 1;
                  setWhy(undefined);
                  setTyped(undefined);
                }
              }}
            />
            <span className="ui-setting-help ui-text-secondary" id={unit}>
              {row.unit}
            </span>
          </span>
        )}
      />
      {/* There from the start, so its words are heard as they land, politely, under the typing:
        empty, it takes no room, so the box stays where it is. */}
      <div className="ui-setting-error" id={refusal} aria-live="polite" aria-atomic="true">
        {why !== undefined ? <p>{why}</p> : row.refused !== null && <p>{row.refused}</p>}
      </div>
      <p className="ui-setting-help ui-text-secondary pool-limit-says" id={says}>
        {isSet && <Badge variant="accent">You set this</Badge>}
        <span>
          Default {row.default_said}
          {row.default_by_team && ", set by the team"}.
        </span>
        {row.highest_said !== null && <span>{row.highest_said}</span>}
        {row.applies !== null && <span>{row.applies}</span>}
      </p>
      {row.suggested !== null && row.suggested_said !== null && (
        <p className="ui-setting-help ui-text-secondary pool-limit-says">
          <span>The team suggests {row.suggested_said}.</span>
          <Button
            size="sm"
            aria-label={`Use ${row.suggested_said}: ${row.plain} on pool ${pool}`}
            onPress={() => {
              const mine = ++typing.current;
              setWhy(undefined);
              setTyped(undefined);
              save(row.suggested, mine);
              // The button goes with the save: the person is left on the value it set.
              void saves.current.then(() => whole.current?.querySelector("input")?.focus());
            }}
          >
            Use {row.suggested_said}
          </Button>
        </p>
      )}
    </div>
  );
}
