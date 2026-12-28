// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import {
  addProfileToPool,
  askProfiles,
  profilesHeld,
  removeProfileFromPool,
  usePools,
} from "../pools";
import { Button } from "../ui/button/Button";
import { Card } from "../ui/card/Card";
import { Checkbox } from "../ui/choice/Checkbox";
import { askProfileSignIn } from "./links";
import { DRIVEN, PoolProfiles } from "./PoolProfiles";
import { PoolSignIn, approvesIn } from "./PoolSignIn";

/** Where choosing a new pool's profiles is: choosing, signing the chosen in, or done. */
type At =
  | { at: "choose" }
  | { at: "recording" }
  | { at: "walk"; names: { name: string; kind: string; harness: string }[]; now: number }
  | { at: "lines" };

/** "1 profile", "2 profiles". */
const profiles = (n: number) => `${n} profile${n === 1 ? "" : "s"}`;

/**
 * **What adding pool `pool` ends with: the profiles that sign in on it** (#4048, spec #4023 Q4,
 * Q12, prototype Variant A). A strip lists this machine's profiles, the one the pool keeps
 * already ticked: on a pool just added, that is the project's default, the profile a new chat in
 * the open project `plane` gets. **Sign in N profiles** records the ticked ones on the pool (the
 * core's Add a profile… and Remove, so its runner keeps exactly them) and then signs each in, one
 * after another, in the same strip ({@link PoolSignIn}); each one's end, signed in or not, goes on
 * to the next. A profile whose harness's sign-in the window does not drive is recorded and left
 * to its line's own Sign in: that is opencode's too, whose line asks which plan first, so a walked
 * profile has no plan to know. **Not now** records nothing. Either ends on the pool's lines
 * ({@link PoolProfiles}), each not signed in offering Sign in.
 */
export function ChooseProfiles({ pool, plane }: { pool: string; plane: string | undefined }) {
  const asked = usePools().profiles[pool];
  const [at, setAt] = useState<At>({ at: "choose" });
  const [ticked, setTicked] = useState<ReadonlySet<string>>();
  // What the core said of the changes: why one was refused, or a note on what it left.
  const [said, setSaid] = useState<string>();
  // Asked afresh as the strip opens, and ticked only from that answer, which is what the pool
  // keeps: its default. What the window held of a pool of the same name before is not this one's.
  const [read, setRead] = useState(false);
  useEffect(() => {
    let gone = false;
    void askProfiles(pool, plane).then(() => {
      if (gone) return;
      const now = profilesHeld(pool);
      if (now !== undefined && now !== "asking" && "kept" in now)
        setTicked(new Set(now.kept.map((row) => row.name)));
      setRead(true);
    });
    return () => {
      gone = true;
    };
  }, [pool, plane]);
  const rows =
    read && asked !== undefined && asked !== "asking" && "kept" in asked ? asked : undefined;

  const told = said !== undefined && (
    <p className="ui-setting-help ui-text-secondary" role="status">
      {said}
    </p>
  );
  if (at.at === "lines")
    return (
      <>
        {told}
        <PoolProfiles pool={pool} plane={plane} />
      </>
    );
  if (at.at === "walk") {
    const one = at.names[at.now];
    const next = () => {
      if (at.now + 1 < at.names.length) setAt({ ...at, now: at.now + 1 });
      else {
        setAt({ at: "lines" });
        void askProfiles(pool, plane);
      }
    };
    return (
      <>
        {told}
        <p className="ui-setting-help ui-text-secondary">{`Profile ${at.now + 1} of ${at.names.length}: ${one.name}`}</p>
        <PoolSignIn
          key={one.name}
          pool={pool}
          profile={one.name}
          kind={one.kind}
          harness={one.harness}
          onEnd={next}
          onTerminal={
            plane === undefined
              ? undefined
              : () => {
                  // The strip's login ends as it closes, so only one runs.
                  next();
                  askProfileSignIn(
                    plane,
                    one.name,
                    undefined,
                    pool,
                    approvesIn(one.kind) || undefined,
                  );
                }
          }
        />
      </>
    );
  }
  if (read && asked !== undefined && asked !== "asking" && !("kept" in asked)) {
    // The pool's lines say why, with Check sign-ins again.
    return <PoolProfiles pool={pool} plane={plane} />;
  }
  if (rows === undefined || ticked === undefined) {
    return (
      <p className="ui-setting-help ui-text-secondary">
        Asking the runner about this machine&apos;s profiles…
      </p>
    );
  }
  // On a pool just added, what it keeps is the project's default: one profile, or none.
  const byDefault = rows.kept.length === 1 ? rows.kept[0]?.name : undefined;
  const all = [
    ...rows.kept.map((row) => ({ name: row.name, harness: row.harness, kept: true })),
    ...rows.addable.map((one) => ({ name: one.name, harness: one.harness, kept: false })),
  ];
  const tick = (name: string, on: boolean) => {
    const now = new Set(ticked);
    if (on) now.add(name);
    else now.delete(name);
    setTicked(now);
  };
  const signIn = async () => {
    setAt({ at: "recording" });
    const notes: string[] = [];
    for (const one of all.filter((one) => ticked.has(one.name) && !one.kept)) {
      const why = await addProfileToPool(pool, one.name, plane);
      if (why !== undefined) notes.push(why);
    }
    for (const one of all.filter((one) => !ticked.has(one.name) && one.kept)) {
      const why = await removeProfileFromPool(pool, one.name, plane);
      if (why !== undefined) notes.push(why);
    }
    if (notes.length > 0) setSaid(notes.join(" "));
    // The lines as the core keeps them now: only those it keeps and could sign in are walked.
    const now = profilesHeld(pool);
    const walked =
      now !== undefined && now !== "asking" && "kept" in now
        ? now.kept
            .filter(
              (row) =>
                ticked.has(row.name) &&
                row.not_kept === null &&
                row.standing !== "signed-in" &&
                DRIVEN.has(row.kind),
            )
            .map((row) => ({
              name: row.name,
              kind: row.kind,
              harness: row.harness,
            }))
        : [];
    setAt(walked.length === 0 ? { at: "lines" } : { at: "walk", names: walked, now: 0 });
  };
  const n = ticked.size;
  return (
    <Card
      className="pool-sign-in"
      role="group"
      aria-label={`Profiles that sign in on pool ${pool}`}
    >
      <p className="ui-setting-help ui-text-secondary">
        Which of your profiles should chats on {pool} use? Each one you pick signs in on its runner
        once, there; nothing of this machine&apos;s sign-in goes there.
      </p>
      {all.map((one) => (
        <Checkbox
          key={one.name}
          isSelected={ticked.has(one.name)}
          onChange={(on) => tick(one.name, on)}
          isDisabled={at.at === "recording"}
          description={
            one.name === byDefault
              ? `${one.harness}, the project's default: the profile a new chat in it gets`
              : one.harness
          }
        >
          {one.name}
        </Checkbox>
      ))}
      <div className="pool-sign-in-foot">
        <Button
          variant="primary"
          pending={at.at === "recording"}
          isDisabled={n === 0}
          onPress={() => void signIn()}
        >
          {`Sign in ${profiles(n)}`}
        </Button>
        <Button
          variant="ghost"
          unavailable={at.at === "recording"}
          onPress={() => setAt({ at: "lines" })}
        >
          Not now
        </Button>
      </div>
    </Card>
  );
}
