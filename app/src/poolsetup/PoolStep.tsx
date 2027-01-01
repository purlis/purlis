// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useRef, useState } from "react";
import { Loader2 } from "lucide-react";
import {
  commands,
  type PlaneId,
  type PoolAdding,
  type PoolSetupShown,
  type PoolSetupStep,
  type StartStep,
} from "../bindings";
import { Notice } from "../Notice";
import {
  makeRunnerAgain,
  readReleaseImage,
  rereadPools,
  usePools,
  type ReleaseImage,
} from "../pools";
import { PoolLimits } from "../settings/PoolLimits";
import { mintStartId } from "../startId";
import { Button } from "../ui/button/Button";
import { CheckLine, CheckList } from "../ui/checks/Checks";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Radio, RadioGroup } from "../ui/choice/Radio";
import { TextField } from "../ui/field/Field";
import { useStepUnderWay } from "../useStepUnderWay";
import { Action, Options, Recommended, Say, SeeWhat, StepHead } from "./parts";
import { stepSaid } from "./stepWords";

/** How long typing rests before the name is kept. */
const KEEP_NAME_MS = 400;

const IMAGE_NOT_NAMED = "This build of purlis names no runner image, so give one by its digest.";

/** What the Options hold, as typed. */
export type Chosen = {
  /** purlis's image that runs chats, its image that builds code too (#9610), or a team's own. */
  image: "ours" | "builds" | "team";
  team: string;
  cpus: string;
  memory: string;
  processes: string;
  tmp: string;
  after: string;
  frames: string;
  width: string;
};

export const NOTHING_CHOSEN: Chosen = {
  image: "ours",
  team: "",
  cpus: "",
  memory: "",
  processes: "",
  tmp: "",
  after: "",
  frames: "",
  width: "",
};

/** A pool being made, held above the step so leaving it loses nothing. */
export type Adding = {
  making: boolean;
  refused?: string;
  /** What a team's image breaks, where the last Create stopped on it. */
  breaks?: readonly string[];
  /** Says it of draft `of`, the one shown where none is named. */
  set: (
    to: { making: boolean; refused?: string; breaks?: readonly string[] },
    of?: string | null,
  ) => void;
  /** The name typed started draft `draft`, where none was shown. */
  started?: (draft: string) => void;
  /** The name typed, undefined until something is typed. */
  typed: string | undefined;
  type: (to: string) => void;
  chosen: Chosen;
  choose: (to: Chosen) => void;
};

/** A count typed: `null` for the default, `undefined` where it isn't a whole number. */
function count(typed: string): number | null | undefined {
  const trimmed = typed.trim();
  if (trimmed === "") return null;
  return /^\d+$/.test(trimmed) ? Number(trimmed) : undefined;
}

/** A box of the Options: empty is the recommended value, which it shows and says. */
function Limit({
  label,
  value,
  onChange,
  recommended,
  unit,
  numeric = true,
}: {
  label: string;
  value: string;
  onChange: (to: string) => void;
  recommended: string | number | undefined;
  unit?: string;
  numeric?: boolean;
}) {
  const shown = recommended === undefined ? undefined : String(recommended);
  const wrong = numeric && value.trim() !== "" && count(value) === undefined;
  return (
    <TextField
      label={label}
      value={value}
      onChange={onChange}
      inputMode={numeric ? "numeric" : undefined}
      placeholder={shown}
      help={shown === undefined ? unit : `${unit ? `${unit}. ` : ""}Recommended: ${shown}.`}
      error={wrong ? "Give a whole number, or leave it empty." : undefined}
    />
  );
}

/** Everything a new pool can be given, with the recommended value marked (Q30, story 26). */
function NewPoolOptions({
  chosen,
  choose,
  named,
  ours,
  builds,
  version,
  refused,
}: {
  chosen: Chosen;
  choose: (to: Chosen) => void;
  /** The image the pool would be made from, where this build names one. */
  named: string | undefined;
  /** purlis's image of this version that runs chats, where this build names one. */
  ours: string | undefined;
  /** Its image that builds code too (#9610), where this build names one. */
  builds: string | undefined;
  version: string | undefined;
  refused: boolean;
}) {
  const shown = usePools().read;
  const read = shown.state === "read" ? shown.shown : undefined;
  const set = (key: keyof Chosen) => (to: string) => choose({ ...chosen, [key]: to });
  const team = chosen.image === "team" || named === undefined;
  const of = version ? `purlis's image, ${version}` : "purlis's image, this version";
  return (
    <Options open={refused || (named === undefined && chosen.team === "")}>
      {ours !== undefined && (
        <RadioGroup
          aria-label="Runner image"
          value={chosen.image === "builds" && builds === undefined ? "ours" : chosen.image}
          onChange={(to) =>
            choose({
              ...chosen,
              image: to === "team" ? "team" : to === "builds" ? "builds" : "ours",
            })
          }
        >
          <Radio value="ours" description={`${of}, with git, gh and glab. About 0.5 GB.`}>
            <span className="pool-setup-choice">
              Runs chats
              <Recommended />
            </span>
          </Radio>
          <Radio
            value="builds"
            isDisabled={builds === undefined}
            description={
              builds === undefined
                ? "This release has no image that builds code."
                : `${of}, with Rust, Node and a C compiler too. About 2 GB.`
            }
          >
            Runs chats and builds code
          </Radio>
          <Radio
            value="team"
            description="An image your team built that keeps the runner image contract."
          >
            My team's own image
          </Radio>
        </RadioGroup>
      )}
      {named !== undefined && !team && (
        // Beside the radio, not in it: a control inside a radio's words is one a reader can't
        // reach (#6206).
        <CodeBlock label="purlis's image, by its digest" text={named} copy="Copy digest" />
      )}
      {team && (
        <TextField
          label="Image, by digest"
          value={chosen.team}
          onChange={set("team")}
          help="purlis checks it keeps the contract before it makes anything."
        />
      )}
      <h5 className="pool-setup-h2">Limits of its runner</h5>
      <p className="pool-setup-does">
        Each is set to what purlis recommends. The limits on what's sent to a runner are under
        Options once the pool exists.
      </p>
      <div className="pool-setup-grid">
        <Limit
          label="CPUs"
          value={chosen.cpus}
          onChange={set("cpus")}
          recommended={read?.defaults.cpus}
          numeric={false}
        />
        <Limit
          label="Memory"
          value={chosen.memory}
          onChange={set("memory")}
          recommended={read?.defaults.memory_mib}
          unit="MiB"
        />
        <Limit
          label="Processes"
          value={chosen.processes}
          onChange={set("processes")}
          recommended={read?.defaults.processes}
        />
        <Limit
          label="/tmp"
          value={chosen.tmp}
          onChange={set("tmp")}
          recommended={read?.defaults.tmp_mib}
          unit="MiB"
        />
        <Limit
          label="Suspends after no link for"
          value={chosen.after}
          onChange={set("after")}
          recommended={read?.suspend_after}
          numeric={false}
        />
        <Limit
          label="Browser frames a second"
          value={chosen.frames}
          onChange={set("frames")}
          recommended={read?.frames ?? undefined}
        />
        <Limit
          label="Browser width"
          value={chosen.width}
          onChange={set("width")}
          recommended={read?.width ?? undefined}
          unit="Pixels"
        />
      </div>
    </Options>
  );
}

/** What `chosen` asks for, or `undefined` while a box holds what no pool could have. */
export function asked(name: string, image: string, chosen: Chosen): PoolAdding | undefined {
  const [memory, processes, tmp] = [
    count(chosen.memory),
    count(chosen.processes),
    count(chosen.tmp),
  ];
  const [frames, width] = [count(chosen.frames), count(chosen.width)];
  if ([memory, processes, tmp, frames, width].includes(undefined)) return undefined;
  const text = (typed: string) => (typed.trim() === "" ? null : typed.trim());
  return {
    name: name.trim(),
    image,
    cpus: text(chosen.cpus),
    memory_mib: memory ?? null,
    processes: processes ?? null,
    tmp_mib: tmp ?? null,
    suspend_after: text(chosen.after),
    frames: frames ?? null,
    width: width ?? null,
    image_kind: chosen.image === "builds" ? "dev_lane" : null,
  };
}

/** The pool that stands: what it is, a change to it, and on to the next step. */
function MadePool({
  step,
  pool,
  machine,
  noticed,
  draft,
  plane,
  adding,
  changed,
  onNext,
}: {
  step: PoolSetupStep;
  pool: string;
  /** The machine its runner is on, as the core names it: this Mac, or another machine's host. */
  machine: string;
  noticed: boolean;
  /** The draft whose name it was made under, where one is shown (ADR 0144). */
  draft: string | null;
  plane: PlaneId;
  adding: Adding;
  changed: () => void;
  onNext: () => void;
}) {
  const action = step.next;
  return (
    <>
      <StepHead
        title={noticed ? "Your pool is ready" : `Pool ${pool}`}
        lead={noticed ? "You ran this one yourself, and purlis noticed." : undefined}
      />
      {step.state === "attention" ? (
        step.findings.map((finding) => (
          <p key={finding} className="pool-setup-p">
            {finding}
          </p>
        ))
      ) : noticed ? (
        <Say tone="news" title={`Found pool ${pool}`}>
          Your setup follows what you did.
        </Say>
      ) : (
        <p className="pool-setup-p">
          {`Pool ${pool} is made, and its runner is in Docker on ${machine}.`}
        </p>
      )}
      {adding.refused && (
        <Notice
          cause="pool-setup.pool"
          tone="trouble"
          title="That didn't work"
          onDismiss={() => adding.set({ making: false })}
        >
          {adding.refused}
        </Notice>
      )}
      <Options>
        <PoolLimits pool={pool} plane={plane} />
      </Options>
      {step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
      {action?.id === "make-runner-again" ? (
        <Action
          does={action.does}
          main={action.label}
          pressing={adding.making}
          onMain={() => {
            adding.set({ making: true });
            void makeRunnerAgain(pool).then((why) => {
              adding.set({ making: false, refused: why });
              changed();
            });
          }}
        />
      ) : action?.id === "check-again" ? (
        <Action does={action.does} main={action.label} onMain={changed} />
      ) : action ? (
        <Action does={action.does} />
      ) : (
        <Action
          main={noticed ? "Continue to sign-ins" : "Continue"}
          onMain={() => {
            if (!noticed) return onNext();
            void commands.poolSetupPool(draft, pool).then(changed);
          }}
        />
      )}
    </>
  );
}

/** What Create says where another window started another setup in the place of the one pressed in. */
const SETUP_REPLACED =
  "Another window changed this setup, so no pool was made. Check it, then create the pool.";

/** The Pool step: a name and its own button, with image and limits under Options (#4481). */
export function PoolStep({
  step,
  shown,
  plane,
  adding,
  changed,
  onNext,
}: {
  step: PoolSetupStep;
  shown: PoolSetupShown;
  plane: PlaneId;
  adding: Adding;
  changed: () => void;
  onNext: () => void;
}) {
  const name = adding.typed ?? shown.name ?? "";
  const keeping = useRef<ReturnType<typeof setTimeout>>(undefined);
  // Kept as it is typed, so a tab closed mid-word comes back with it. A step left before the
  // wait ends keeps the name then, so no wait outlives it (#4823).
  const unkept = useRef<string>(undefined);
  // The draft shown and the name it holds, which each keeping names (ADR 0144): the first name
  // starts a draft, and the next is of that one before the setup is read again.
  const shownDraft = shown.draft ?? null;
  const holds = useRef({ draft: shownDraft, name: shown.name });
  // The draft a name typed here started, where none was shown.
  const started = useRef<string | null>(null);
  const startedDraft = useRef(adding.started);
  useEffect(() => {
    startedDraft.current = adding.started;
  }, [adding.started]);
  useEffect(() => {
    if (holds.current.draft !== shownDraft) holds.current = { draft: shownDraft, name: shown.name };
  }, [shownDraft, shown.name]);
  // One after another, so each names what the last one left. With none under way it is asked for
  // at once, as the tab may be closing.
  const kept = useRef<Promise<void>>(undefined);
  const keep = useCallback(() => {
    clearTimeout(keeping.current);
    const to = unkept.current;
    if (to === undefined) return;
    unkept.current = undefined;
    const name = to.trim() === "" ? null : to.trim();
    const ask = async () => {
      try {
        const { draft, name: was } = holds.current;
        const answer = await commands.poolSetupName(draft, was, name);
        if (answer.status === "ok") {
          if (draft === null && answer.data !== null) {
            started.current = answer.data;
            startedDraft.current?.(answer.data);
          }
          holds.current = { draft: answer.data, name };
          return;
        }
        // Another window changed it: the next word typed is held to what is there now.
        const now = await commands.poolSetup(plane);
        if (now.status === "ok")
          holds.current = { draft: now.data.draft ?? null, name: now.data.name };
      } catch {
        // It never reached purlis, so nothing changed there: the next one is held to the same, and
        // Create sends this one again.
      }
    };
    const mine: Promise<void> = (kept.current?.then(ask) ?? ask()).then(() => {
      if (kept.current === mine) kept.current = undefined;
    });
    kept.current = mine;
  }, [plane]);
  useEffect(() => keep, [keep]);
  // The Start the last Create named (#8489), and the step its make is on.
  const pressed = useRef<string>(undefined);
  const readStep = useCallback(
    () =>
      pressed.current === undefined
        ? Promise.resolve(null)
        : commands.startChatStep(pressed.current),
    [],
  );
  const [offered, setOffered] = useState<ReleaseImage>();
  // The image that builds code too (#9610), read beside it.
  const [offeredBuilds, setOfferedBuilds] = useState<ReleaseImage>();
  const [command, setCommand] = useState<string>();
  useEffect(() => {
    if (shown.pool !== null) return;
    let live = true;
    void Promise.all([readReleaseImage(), readReleaseImage("dev_lane")]).then(([read, builds]) => {
      if (!live) return;
      setOffered(read);
      setOfferedBuilds(builds);
    });
    return () => {
      live = false;
    };
  }, [shown.pool]);

  const ours = offered && "image" in offered ? offered.image : undefined;
  const builds = offeredBuilds && "image" in offeredBuilds ? offeredBuilds.image : undefined;
  // Code is built only on an image the release names: a choice of one it doesn't is purlis's own.
  const chosen: Chosen =
    adding.chosen.image === "builds" && builds === undefined
      ? { ...adding.chosen, image: "ours" }
      : adding.chosen;
  const building = chosen.image === "builds";
  const of = building ? offeredBuilds : offered;
  const named = building ? builds : ours;
  const reading = offered === undefined || offeredBuilds === undefined;
  const newer = of?.state === "newer" ? of : undefined;
  const trouble = offered?.state === "trouble" ? offered.trouble : undefined;
  const team = chosen.image === "team" || named === undefined;
  const using = team ? chosen.team.trim() : (named ?? "");
  // An empty box is the recommended name, one no pool here has (#6256), as an empty limit is its own.
  const recommended = shown.recommended ?? "";
  const naming = name.trim() === "" ? recommended : name;
  // A pool on another machine is made there, with the key, or over TLS the authority, trusted at
  // Connect (#6266, #6267). The machine is always named: with none the pool would be made on this
  // one, and the core refuses one that isn't trusted.
  const machine = shown.steps.find((one) => one.id === "connect")?.machine;
  const plain = asked(naming, using, chosen);
  const wanted =
    plain && machine?.route
      ? {
          ...plain,
          on: machine.route,
          trust: machine.trusted?.fingerprint ?? machine.trusted_ca,
        }
      : plain;
  const wantedKey = JSON.stringify(wanted);

  // What See what this does shows is the core's spelling of what Create would send (Q30).
  useEffect(() => {
    if (shown.pool !== null) return;
    const sent: PoolAdding | undefined = JSON.parse(wantedKey ?? "null") ?? undefined;
    let live = true;
    // A box that holds what no pool could have shows no command: never one for what was before.
    if (sent === undefined) {
      queueMicrotask(() => {
        if (live) setCommand(undefined);
      });
      return () => {
        live = false;
      };
    }
    void commands.poolSetupCommand(sent).then((said) => {
      if (live) setCommand(said.status === "ok" ? said.data : undefined);
    });
    return () => {
      live = false;
    };
  }, [shown.pool, wantedKey]);

  if (shown.pool !== null)
    return (
      <MadePool
        step={step}
        pool={shown.pool}
        // A core that names no machine is an older one, which made pools on this one alone.
        machine={shown.machine ?? "this machine"}
        noticed={shown.noticed}
        draft={shownDraft}
        plane={plane}
        adding={adding}
        changed={changed}
        onNext={onNext}
      />
    );

  // A name no pool could have yet is left unkept, and Create says why.
  const typing = (to: string) => {
    adding.type(to);
    unkept.current = to;
    clearTimeout(keeping.current);
    keeping.current = setTimeout(keep, KEEP_NAME_MS);
  };
  const taken = shown.others.includes(naming.trim());

  const create = async () => {
    if (naming.trim() === "")
      return adding.set({ making: false, refused: "Give the pool a name first." });
    if (using === "") return adding.set({ making: false, refused: IMAGE_NOT_NAMED });
    if (wanted === undefined)
      return adding.set({ making: false, refused: "A limit under Options isn't a whole number." });
    const from = holds.current.draft;
    keep();
    // This press's Start (#8489): the steps its make takes are read by it while it waits.
    const start = mintStartId();
    pressed.current = start;
    adding.set({ making: true }, from);
    // Docker may have changed since this step was read: what is made is held to now.
    const now = await commands.poolSetup(plane);
    // The draft pressed in, or the one its name has started since.
    const mine = () => from ?? started.current;
    if (now.status === "error") return adding.set({ making: false, refused: now.error }, mine());
    const where = now.data.steps.find((one) => one.id === "where");
    if (where?.state !== "done") {
      adding.set({ making: false }, mine());
      changed();
      return;
    }
    // The draft it is made from is the one the name just typed went to, and never one another
    // window put in its place since the press: that one is shown first.
    const replaced = () => {
      const { draft } = holds.current;
      if (draft === from || (from === null && draft === started.current)) return false;
      adding.set({ making: false }, mine());
      // Of the one in its place, which is shown next.
      adding.set({ making: false, refused: SETUP_REPLACED }, draft);
      changed();
      return true;
    };
    await kept.current;
    if (replaced()) return;
    // A name refused or lost on its way is sent once more.
    if (adding.typed !== undefined && (adding.typed.trim() || null) !== holds.current.name) {
      unkept.current = adding.typed;
      keep();
      await kept.current;
      if (replaced()) return;
    }
    // What it answers is said of the draft it was asked of, whichever is shown by then.
    const { draft } = holds.current;
    const answer = await commands.poolSetupCreate(draft, wanted, start);
    if (answer.status === "error")
      return adding.set({ making: false, refused: answer.error }, draft);
    if (answer.data.breaks.length > 0)
      return adding.set({ making: false, breaks: answer.data.breaks }, draft);
    adding.set({ making: false }, draft);
    // The rest of the window lists the new pool too.
    await rereadPools();
    changed();
  };

  const breaks = adding.breaks ?? [];
  return (
    <NewPool
      readStep={readStep}
      step={step}
      adding={adding}
      breaks={breaks}
      named={named}
      ours={ours}
      builds={builds}
      building={building}
      name={name}
      recommended={recommended}
      typing={typing}
      taken={taken}
      chosen={chosen}
      team={team}
      newer={newer?.version}
      trouble={trouble}
      reading={reading}
      command={command}
      create={() => void create()}
    />
  );
}

/**
 * **What a pool's make is doing, from its first second** (#8489): the runner image's download
 * where it is under way, else the make as a whole, with the seconds since Create, read as Start
 * chat reads a start's step (`useStepUnderWay`). Only the words are in the live region. No bytes:
 * `docker pull` does not say how far it has got.
 */
export function MakingLine({
  pool,
  readStep,
  says = "Making the pool and its runner. The first time, this downloads the runner.",
}: {
  /** The pool being made, by the name it is given. */
  pool: string;
  readStep: () => Promise<StartStep | null>;
  /** What the make does as a whole, said while no step of it is named. */
  says?: string;
}) {
  const { step, seconds } = useStepUnderWay(true, readStep, false);
  return (
    <p className="pool-setup-busy">
      <Loader2 aria-hidden size={18} className="spinning" />
      <span role="status">
        {step?.name === "image_pull" ? `${stepSaid(step.name, pool)}…` : says}
      </span>{" "}
      <span className="pool-setup-seconds">{seconds ?? 0} s</span>
    </p>
  );
}

/** What a create said went wrong, moved to as it is said: Create is at the page's foot. */
function useShownWhenSaid(said: unknown) {
  const ref = useRef<HTMLDivElement>(null);
  // What was said before the step was drawn again isn't said again: only a change is.
  const before = useRef(said);
  useEffect(() => {
    if (said && said !== before.current) ref.current?.focus();
    before.current = said;
  }, [said]);
  return ref;
}

function NewPool({
  step,
  adding,
  breaks,
  named,
  ours,
  builds,
  building,
  name,
  recommended,
  typing,
  taken,
  chosen,
  team,
  newer,
  trouble,
  reading,
  command,
  create,
  readStep,
}: {
  step: PoolSetupStep;
  adding: Adding;
  breaks: readonly string[];
  named: string | undefined;
  ours: string | undefined;
  builds: string | undefined;
  /** The pool would be of purlis's image that builds code (#9610). */
  building: boolean;
  name: string;
  /** The name an empty box gives the pool. */
  recommended: string;
  typing: (to: string) => void;
  taken: boolean;
  chosen: Chosen;
  team: boolean;
  newer: string | undefined;
  trouble: string | undefined;
  reading: boolean;
  command: string | undefined;
  create: () => void;
  /** The step the last Create's make is on, where one is under way (#8489). */
  readStep: () => Promise<StartStep | null>;
}) {
  const said = useShownWhenSaid(breaks.length > 0 ? breaks.join("\n") : adding.refused);
  return (
    <>
      <StepHead
        title="Name your pool"
        lead={
          breaks.length > 0
            ? "Your team's image can't be used yet. Nothing was created."
            : "Pick any short name you'll recognise. The rest is already set to what we recommend."
        }
      />
      {/* The first says there is no pool yet, which this page is for. */}
      {step.findings.slice(1).map((finding) => (
        <p key={finding} className="pool-setup-p">
          {finding}
        </p>
      ))}
      {adding.making ? (
        <MakingLine pool={name.trim() === "" ? recommended : name.trim()} readStep={readStep} />
      ) : (
        <>
          {breaks.length > 0 && (
            <div ref={said} tabIndex={-1} className="pool-setup-said">
              <Say
                tone="trouble"
                title={`This image is missing ${breaks.length === 1 ? "1 thing" : `${breaks.length} things`} a runner needs`}
                actions={
                  named !== undefined && (
                    <Button
                      onPress={() => {
                        adding.choose({ ...chosen, image: "ours" });
                        adding.set({ making: false });
                      }}
                    >
                      Use purlis's image instead
                    </Button>
                  )
                }
              >
                Ask whoever builds it to fix these, or use purlis's image for now.
              </Say>
              <CheckList aria-label="What the image is missing">
                {breaks.map((problem) => (
                  <CheckLine key={problem} verdict="missing" title={problem} />
                ))}
              </CheckList>
            </div>
          )}
          <TextField
            label="Name"
            value={name}
            onChange={typing}
            placeholder={recommended || undefined}
            help={
              recommended
                ? `Small letters, digits and dashes. Recommended: ${recommended}.`
                : "Small letters, digits and dashes."
            }
            error={
              taken ? `You already have a pool called ${name.trim() || recommended}.` : undefined
            }
          />
          <dl className="pool-setup-facts" aria-label="What purlis chose for you">
            <div>
              <dt>Image</dt>
              <dd>
                {team ? "Your team's own" : building ? "Runs chats and builds code" : "Runs chats"}
              </dd>
            </div>
            <div>
              <dt>Limits</dt>
              <dd>Recommended, for one person's chats</dd>
            </div>
          </dl>
          {newer && (
            <p className="pool-setup-does">
              {`The image is from purlis ${newer}. An update to it is waiting.`}
            </p>
          )}
          {!reading && named === undefined && (
            <p className="pool-setup-does">{trouble ?? IMAGE_NOT_NAMED}</p>
          )}
          {adding.refused && (
            <div ref={said} tabIndex={-1} className="pool-setup-said">
              <Notice
                cause="pool-setup.pool"
                tone="trouble"
                title="The pool wasn't made"
                onDismiss={() => adding.set({ making: false })}
              >
                {adding.refused}
              </Notice>
            </div>
          )}
          {!reading && (
            <NewPoolOptions
              chosen={chosen}
              choose={adding.choose}
              named={named}
              ours={ours}
              builds={builds}
              version={newer}
              refused={breaks.length > 0}
            />
          )}
          {command && <SeeWhat text={command} />}
        </>
      )}
      <Action
        does={step.next?.does}
        main={step.next?.label ?? "Create the pool"}
        lacks={reading}
        pressing={adding.making}
        pressingSays="Creating the pool…"
        onMain={create}
      />
    </>
  );
}
