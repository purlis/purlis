// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * PROTOTYPE, throwaway, never merged (docs/building-ui.md).
 *
 * The question: how does a person add a pool, when a new pool is a draft in the list from the
 * moment it is started? Three structures of the draft's page, on Settings › Pools:
 *   ?variant=A|B|C  &scene=new|named|two|…  &place=cluster|here|remote|native  &look=dark|light
 *
 * Drawn with the app's own families, tokens and stylesheet. All data is made up and in memory.
 */
/// <reference path="../../.storybook/virtual.d.ts" />
import "../../.storybook/handed";
import "../styles.css";
import "./prototype.css";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { ChevronLeft, ChevronRight, CircleAlert, Clock, Loader2, PencilLine } from "lucide-react";
import { themes } from "virtual:purlis-handed";
import { drawIn, type Theme } from "../theme/theme";
import { SettingsLayout } from "../settings/components";
import {
  PoolDetail,
  PoolGroup,
  PoolInList,
  PoolsBeside,
  type PoolTabId,
} from "../settings/PoolCard";
import { Badge } from "../ui/badge/Badge";
import { Button, ButtonRow, IconButton } from "../ui/button/Button";
import { CardButton } from "../ui/card/CardButton";
import { Fact, Facts } from "../ui/card/Facts";
import { CodeBlock } from "../ui/code/CodeBlock";
import { AlertDialog } from "../ui/dialog/Dialog";
import { Select } from "../ui/select/Select";
import { Does, Fields, HeldContext, Say, UndoAsk, type Asked, type Held } from "./fields";
import {
  KEY,
  PLACES,
  PROFILES,
  TITLES,
  WORK_AT,
  begin,
  blank,
  clearedAfter,
  currentOf,
  fail,
  finish,
  leftOn,
  needsKey,
  poolsOf,
  stored,
  suggested,
  undoes,
  whereOf,
  workSaid,
  type Draft,
  type Place,
  type Pool,
  type SectionId,
} from "./model";
import { SCENES, startOf, type Scene, type Start } from "./scenes";
import { OneForm, PlanThenRun, Steps, type View } from "./structures";

const VARIANTS = { A: "One form", B: "Steps", C: "Plan, then run" } as const;
type Variant = keyof typeof VARIANTS;
const inUrl = new URLSearchParams(location.search);
const one = <T extends string>(key: string, of: readonly string[], or: T): T => {
  const asked = inUrl.get(key);
  return (asked !== null && of.includes(asked) ? asked : or) as T;
};

const nameOf = (d: Draft): string => d.named || d.suggest || "New pool";

/** What a draft's line in the list says, and its mark. */
function lineOf(d: Draft): { says: string; mark: React.ReactNode } {
  if (d.work)
    return {
      says: workSaid(d, d.work.kind).doing,
      mark: <Loader2 size={16} className="spinning" />,
    };
  if (d.failed) return { says: d.failed.title, mark: <CircleAlert size={16} /> };
  if (d.admin && !d.admin.ready)
    return { says: "Waiting for your admin", mark: <Clock size={16} /> };
  return { says: `Next: ${TITLES[currentOf(d)].toLowerCase()}`, mark: <PencilLine size={16} /> };
}

function App() {
  const [variant, setVariant] = useState<Variant>(() => one("variant", Object.keys(VARIANTS), "A"));
  const [scene, setScene] = useState<Scene>(() => one("scene", Object.keys(SCENES), "new"));
  const [place, setPlace] = useState<Place>(() => one("place", Object.keys(PLACES), "cluster"));
  const [look, setLook] = useState<"dark" | "light">(() => one("look", ["dark", "light"], "dark"));
  const first = useMemo<Start>(() => startOf(scene, place), []); // eslint-disable-line react-hooks/exhaustive-deps
  const [drafts, setDrafts] = useState<Draft[]>(first.drafts);
  const [pools, setPools] = useState<Pool[]>(first.pools);
  const [shown, setShown] = useState(first.shown);
  const [closed, setClosed] = useState(first.closed === true);
  const [discarding, setDiscarding] = useState(first.discarding === true);
  const [asked, setAsked] = useState<Asked | undefined>(first.asked);
  const [views, setViews] = useState<Record<string, View>>(
    first.opened ? { [first.shown]: { opened: first.opened, page: first.opened } } : {},
  );
  const [tab, setTab] = useState<PoolTabId>("overview");
  const [now, setNow] = useState(() => Date.now());
  const [heard, hear] = useState("");
  const [state, showState] = useState(false);
  const [runsOn, setRunsOn] = useState("This machine");

  const draft = drafts.find((d) => d.id === shown);
  const pool = pools.find((p) => p.name === shown) ?? (draft ? undefined : pools[0]);

  const jump = (to: Scene, at: Place) => {
    const start = startOf(to, at);
    setScene(to);
    setPlace(at);
    setDrafts(start.drafts);
    setPools(start.pools);
    setShown(start.shown);
    setClosed(start.closed === true);
    setDiscarding(start.discarding === true);
    setAsked(start.asked);
    setViews(start.opened ? { [start.shown]: { opened: start.opened, page: start.opened } } : {});
    setTab("overview");
  };

  useEffect(() => {
    drawIn(themes.purlis?.[look] as unknown as Theme);
  }, [look]);
  useEffect(() => {
    const to = new URLSearchParams({ variant, scene, place, look });
    // A file opened from disk may refuse this in some browsers; the page works without it.
    try {
      history.replaceState(null, "", `?${to.toString()}`);
    } catch {
      /* the address stays as it was */
    }
  }, [variant, scene, place, look]);
  const cycle = useCallback((by: number) => {
    const all = Object.keys(VARIANTS) as Variant[];
    setVariant((was) => all[(all.indexOf(was) + by + all.length) % all.length] ?? "A");
  }, []);
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      const on = event.target as HTMLElement;
      if (on !== document.body && !on.closest(".pd-bar-variant")) return;
      if (event.key === "ArrowLeft") cycle(-1);
      if (event.key === "ArrowRight") cycle(1);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [cycle]);

  /** Every name taken but `d`'s own. */
  const takenBut = useCallback(
    (id: string) => [...pools.map((p) => p.name), ...drafts.filter((d) => d.id !== id).map(nameOf)],
    [pools, drafts],
  );
  /** Keeps a draft, its suggested name made again only where the place it comes from changed. */
  const put = (was: Draft, next: Draft) => {
    const moved =
      was.place !== next.place || was.context !== next.context || was.machine !== next.machine;
    const kept = moved ? { ...next, suggest: suggested(next, takenBut(was.id)) } : next;
    setDrafts((all) => all.map((d) => (d.id === was.id ? kept : d)));
  };

  // Work is a timer: each half second, what ran long enough ends.
  const anyWork = drafts.some((d) => d.work);
  useEffect(() => {
    if (!anyWork) return;
    const every = setInterval(() => {
      const at = Date.now();
      setNow(at);
      for (const d of drafts) {
        if (!d.work || at - d.work.since < d.work.lasts) continue;
        const done = finish(d, at);
        if (done === "pool") {
          const name = nameOf(d);
          setPools((all) => [
            ...all.filter((p) => p.name !== d.replaces && p.name !== name),
            { name, from: { ...d, work: undefined }, fresh: true },
          ]);
          setDrafts((all) => all.filter((x) => x.id !== d.id));
          if (shown === d.id) {
            setShown(name);
            setTab("overview");
          }
          hear(`${name} is a pool now. You can run chats on it.`);
        } else {
          setDrafts((all) => all.map((x) => (x.id === d.id ? done : x)));
          hear(
            done.work
              ? workSaid(done, done.work.kind).doing
              : `${nameOf(d)}. Next: ${TITLES[currentOf(done)].toLowerCase()}.`,
          );
        }
      }
    }, 500);
    return () => clearInterval(every);
  }, [anyWork, drafts, shown]);

  const heading = useRef<HTMLHeadingElement>(null);
  const start = (from: Partial<Draft> = {}) => {
    const d: Draft = {
      ...blank(),
      ...(variant === "C" ? { place: "here" as const } : {}),
      ...from,
    };
    d.suggest = suggested(d, takenBut(d.id));
    setDrafts((all) => [...all, d]);
    setShown(d.id);
    setAsked(undefined);
    hear(`${nameOf(d)} is in the list, as a draft.`);
    requestAnimationFrame(() => heading.current?.focus());
  };
  const goneFrom = (d: Draft) => {
    setDrafts((all) => all.filter((x) => x.id !== d.id));
    setDiscarding(false);
    setShown(pools[0]?.name ?? "");
    hear(`Draft ${nameOf(d)} was discarded.`);
  };
  const untouched = (d: Draft) =>
    !d.work && !d.made && !d.trusted && !d.admin && leftOn(d).length === 0;

  const held: Held | undefined = draft && {
    d: draft,
    name: nameOf(draft),
    now,
    asked,
    set: (patch) => put(draft, { ...draft, ...patch }),
    change: (at, patch) => {
      const same = Object.entries(patch).every(([k, v]) => draft[k as keyof Draft] === v);
      if (same) return setAsked(undefined);
      const u = undoes(draft, at);
      if (u.gone.length > 0 || u.stays.length > 0) return setAsked({ at, patch, undoes: u });
      apply(draft, at, patch);
    },
    answer: (yes) => {
      if (yes && asked) apply(draft, asked.at, asked.patch);
      setAsked(undefined);
      requestAnimationFrame(() => {
        if (document.activeElement === document.body) heading.current?.focus();
      });
    },
    begin: (kind) => {
      setNow(Date.now());
      setDrafts((all) => all.map((d) => (d.id === draft.id ? begin(d, kind, Date.now()) : d)));
      hear(workSaid(draft, kind).doing);
    },
    stop: () => {
      if (!draft.work) return;
      const { kind } = draft.work;
      const { stop } = workSaid(draft, kind);
      put(draft, {
        ...draft,
        work: undefined,
        running: false,
        stopped: stop,
        stoppedAt: WORK_AT[kind],
      });
      hear(stop);
    },
    open: (at) => setViews((all) => ({ ...all, [draft.id]: { opened: at, page: at } })),
    taken: (name) => takenBut(draft.id).includes(name),
  };
  const apply = (d: Draft, at: SectionId, patch: Partial<Draft>) => {
    const own = at === "runner" || at === "claim";
    let next: Draft =
      own && !d.made
        ? { ...d, ...patch, failed: undefined, stopped: undefined }
        : { ...clearedAfter(d, at), ...patch };
    if (own && d.made) next = begin(next, at, Date.now());
    if (next.place === "cluster" && next.context && next.checked !== next.context)
      next = begin(next, "check", Date.now());
    if (
      (next.place === "remote" || next.place === "native") &&
      next.machine &&
      next.met !== next.machine
    )
      next = begin(next, "meet", Date.now());
    setNow(Date.now());
    put(d, next);
  };

  const Structure = variant === "A" ? OneForm : variant === "B" ? Steps : PlanThenRun;
  const list = (
    <>
      {pools.map((p) => (
        <PoolInList
          key={p.name}
          name={p.name}
          state={{ tone: "ok", says: "Ready" }}
          current={p === pool}
          onPick={() => {
            setShown(p.name);
            setAsked(undefined);
          }}
        />
      ))}
      {drafts.map((d) => {
        const { says, mark } = lineOf(d);
        return (
          <li key={d.id}>
            <CardButton
              variant="row"
              title={nameOf(d)}
              line={says}
              mark={mark}
              current={d.id === shown}
              onPress={() => {
                setShown(d.id);
                setAsked(undefined);
              }}
            >
              <Badge>Draft</Badge>
            </CardButton>
          </li>
        );
      })}
    </>
  );

  return (
    <div className="pd-window">
      <header className="pd-title">
        <span>{closed ? "purlis" : "Settings"}</span>
        <Button size="sm" onPress={() => setClosed(!closed)}>
          {closed ? "Open Settings" : "Close Settings"}
        </Button>
      </header>
      {closed ? (
        <main className="pd-elsewhere">
          <h2 className="ui-text-title">New chat</h2>
          <div className="pd-labelled pd-field">
            <span id="pd-runs-on">Runs on</span>
            <Select
              aria-labelledby="pd-runs-on"
              value={runsOn}
              options={["This machine", ...pools.map((p) => p.name)].map((value) => ({
                value,
                label: value,
              }))}
              onValueChange={setRunsOn}
            />
          </div>
          <Does>
            {drafts.length > 0
              ? "Only pools are offered here. A draft is not one, so no chat can start on it."
              : "Every pool is offered here."}
          </Does>
        </main>
      ) : (
        <SettingsLayout
          levels={[
            { id: "you", label: "You" },
            { id: "project", label: "Project" },
            { id: "workspace", label: "Workspace" },
          ]}
          level="you"
          onLevelChange={() => undefined}
          about="Kept on this machine, for you alone."
          groups={[
            { id: "appearance", label: "Appearance" },
            { id: "chats", label: "Chats" },
            { id: "machine", label: "This machine" },
            { id: "pools", label: "Pools", sub: true },
            { id: "disk", label: "Disk", sub: true },
            { id: "accounts", label: "Accounts" },
          ]}
          group="pools"
          onGroupChange={() => undefined}
          filter=""
          onFilterChange={() => undefined}
        >
          <h2 className="ui-text-title pd-h">Pools</h2>
          <PoolsBeside list={list}>
            {draft && held ? (
              <HeldContext.Provider value={held}>
                <section className="pool-detail" aria-labelledby="pd-draft" key={draft.id}>
                  <header className="pool-detail-head">
                    <div>
                      <h3
                        id="pd-draft"
                        ref={heading}
                        tabIndex={-1}
                        className="ui-text-title pd-name"
                      >
                        {nameOf(draft)} <Badge>Draft</Badge>
                      </h3>
                      <p className="ui-text-secondary">
                        {draft.replaces
                          ? `Takes ${draft.replaces}'s place once it is ready. ${draft.replaces} works until then.`
                          : "Saved as you go. Chats can't run on it until it is a pool."}
                      </p>
                    </div>
                    <Button
                      size="sm"
                      onPress={() => (untouched(draft) ? goneFrom(draft) : setDiscarding(true))}
                    >
                      {untouched(draft) ? "Discard draft" : "Discard draft…"}
                    </Button>
                  </header>
                  <Structure
                    view={views[draft.id] ?? {}}
                    onView={(view) => setViews((all) => ({ ...all, [draft.id]: view }))}
                  />
                </section>
              </HeldContext.Provider>
            ) : (
              pool && (
                <PoolPage
                  key={pool.name}
                  pool={pool}
                  tab={tab}
                  onTab={setTab}
                  onChange={(from) =>
                    setPools((all) => all.map((p) => (p.name === pool.name ? { ...p, from } : p)))
                  }
                  onChat={() => {
                    setRunsOn(pool.name);
                    setClosed(true);
                  }}
                  onMove={() =>
                    start({
                      place: undefined,
                      named: pool.name,
                      replaces: pool.name,
                      runs: pool.from.runs,
                      cpus: pool.from.cpus,
                      memory: pool.from.memory,
                      profiles: pool.from.profiles,
                    })
                  }
                />
              )
            )}
          </PoolsBeside>
          <ButtonRow>
            <Button onPress={() => start()}>Add a pool</Button>
          </ButtonRow>
        </SettingsLayout>
      )}
      <p className="sr-only" role="status">
        {heard}
      </p>
      {discarding && draft && (
        <Discard
          draft={draft}
          onKeep={() => setDiscarding(false)}
          onDiscard={() => goneFrom(draft)}
        />
      )}
      {state && (
        <aside className="pd-stored" aria-label="What is stored">
          <CodeBlock
            label="pool-drafts.json, as proposed"
            text={JSON.stringify(
              { version: 1, drafts: drafts.map((d) => stored(d, nameOf(d))) },
              null,
              2,
            )}
          />
        </aside>
      )}
      <nav className="pd-bar" aria-label="Prototype controls">
        <div className="pd-bar-variant">
          <IconButton
            aria-label="Previous structure"
            icon={<ChevronLeft size={16} />}
            onPress={() => cycle(-1)}
          />
          <strong>
            {variant}: {VARIANTS[variant]}
          </strong>
          <IconButton
            aria-label="Next structure"
            icon={<ChevronRight size={16} />}
            onPress={() => cycle(1)}
          />
        </div>
        <Select
          size="sm"
          aria-label="State to show"
          filtered={false}
          value={scene}
          options={Object.entries(SCENES).map(([value, label]) => ({ value, label }))}
          onValueChange={(to) => jump(to as Scene, to === "admin" ? "cluster" : place)}
        />
        <Select
          size="sm"
          aria-label="Place to show"
          value={place}
          options={Object.entries(PLACES).map(([value, { title }]) => ({ value, label: title }))}
          onValueChange={(to) => jump(scene, to as Place)}
        />
        <Button size="sm" onPress={() => setLook(look === "dark" ? "light" : "dark")}>
          {look === "dark" ? "Light" : "Dark"}
        </Button>
        <Button size="sm" onPress={() => showState(!state)}>
          {state ? "Hide stored state" : "Stored state"}
        </Button>
        {draft?.work && (
          <Button size="sm" onPress={() => put(draft, fail(draft))}>
            Make this fail
          </Button>
        )}
        {draft?.work?.lasts === Number.POSITIVE_INFINITY && (
          <Button
            size="sm"
            onPress={() =>
              put(draft, { ...draft, work: draft.work && { ...draft.work, lasts: 0 } })
            }
          >
            Let it finish
          </Button>
        )}
        {draft?.admin && !draft.admin.ready && (
          <Button
            size="sm"
            onPress={() => {
              const next = { ...draft, admin: { ready: true } };
              put(draft, { ...next, poolThere: poolsOf(next)[0] });
              hear(`${draft.context} is ready. Your admin finished.`);
            }}
          >
            Admin finishes
          </Button>
        )}
        {draft && needsKey(draft) && draft.key !== KEY && (
          <Button size="sm" onPress={() => put(draft, { ...draft, key: KEY })}>
            Paste the admin&apos;s key
          </Button>
        )}
      </nav>
    </div>
  );
}

function Discard({
  draft,
  onKeep,
  onDiscard,
}: {
  draft: Draft;
  onKeep: () => void;
  onDiscard: () => void;
}) {
  const stays = leftOn(draft);
  const goes = [
    ...(draft.work ? [`${workSaid(draft, draft.work.kind).doing} is stopped.`] : []),
    ...(draft.made
      ? [
          draft.place === "native"
            ? `purlis is stopped and removed on ${draft.machine}. Files chats left there stay.`
            : `Its runner on ${whereOf(draft)} is deleted${draft.signed.length > 0 ? ", with the sign-ins on it" : ""}.`,
        ]
      : []),
    ...(draft.trusted ? [`${draft.machine}'s key is no longer trusted for it.`] : []),
    ...(draft.admin && !draft.admin.ready ? ["purlis stops waiting for your admin."] : []),
    "Its answers are forgotten.",
  ];
  const undo = [
    ...Object.entries(draft.madeThere).map(
      ([on, name]) => `kubectl --context ${on} delete runnerpool ${name}`,
    ),
    ...Object.keys(draft.installed).map(
      (on) => `kubectl --context ${on} delete -f operator.yaml -f crds.yaml -f policy.yaml`,
    ),
  ];
  return (
    <AlertDialog
      onClose={onKeep}
      title={`Discard draft ${nameOf(draft)}?`}
      description={
        <>
          <ul className="pd-list ui-text-secondary">
            {goes.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
          {stays.length > 0 ? (
            <>
              <p className="pd-flat ui-text-secondary">What stays, and purlis won&apos;t remove:</p>
              <ul className="pd-list ui-text-secondary">
                {stays.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
              <CodeBlock label="To remove it yourself" text={undo.join("\n")} />
            </>
          ) : (
            <p className="pd-flat ui-text-secondary">
              Nothing of it stays on {whereOf(draft)}. There is no undo.
            </p>
          )}
        </>
      }
      cancel={{ children: "Keep draft" }}
      main={{ children: "Discard draft", variant: "danger", onPress: onDiscard }}
    />
  );
}

/** **The pool a draft became**: the same questions, on its Settings, by the same fields. */
function PoolPage({
  pool,
  tab,
  onTab,
  onChange,
  onChat,
  onMove,
}: {
  pool: Pool;
  tab: PoolTabId;
  onTab: (tab: PoolTabId) => void;
  onChange: (from: Draft) => void;
  onChat: () => void;
  onMove: () => void;
}) {
  const [asked, setAsked] = useState<Asked>();
  const [saved, setSaved] = useState(false);
  const d = pool.from;
  const on = whereOf(d);
  const section: SectionId | undefined =
    d.place === "cluster" ? "claim" : d.place === "native" ? undefined : "runner";
  const held: Held = {
    d,
    name: pool.name,
    now: 0,
    asked,
    set: (patch) => onChange({ ...d, ...patch }),
    change: (at, patch) => {
      setSaved(false);
      setAsked({ at, patch, undoes: undoes(d, at) });
    },
    answer: (yes) => {
      if (yes && asked) {
        onChange({ ...d, ...asked.patch });
        setSaved(true);
      }
      setAsked(undefined);
    },
    begin: () => undefined,
    stop: () => undefined,
    open: () => undefined,
    taken: () => false,
  };
  const signed = d.signed.map((id) => PROFILES.find((p) => p.id === id)?.name).join(" and ");
  return (
    <HeldContext.Provider value={held}>
      <PoolDetail
        name={pool.name}
        where={
          d.place === "cluster"
            ? `Cluster pool in ${d.context}, namespace purlis-${d.poolThere ?? "team"}`
            : d.place === "native"
              ? `purlis on ${on}, without Docker`
              : `Docker on ${on}`
        }
        tab={tab}
        onTab={onTab}
        tabs={[
          { id: "overview", label: "Overview" },
          { id: "settings", label: "Settings" },
          { id: "profiles", label: "Profiles" },
        ]}
        standing={
          pool.fresh && (
            <Say
              tone="news"
              title={`${pool.name} is ready`}
              actions={
                <Button variant="primary" onPress={onChat}>
                  Start a chat…
                </Button>
              }
            >
              A test chat answered on it in 6 seconds. It is offered wherever you choose where a
              chat runs.
            </Say>
          )
        }
      >
        {(id) =>
          id === "overview" ? (
            <Facts aria-label={`About pool ${pool.name}`}>
              <Fact label="Link">Linked</Fact>
              <Fact label="Runner">
                0.4.2 <Badge variant="ok">Up to date</Badge>
              </Fact>
              {d.place === "cluster" && (
                <Fact label="Cluster">{`${d.context}, from ${d.file}`}</Fact>
              )}
              {d.place === "cluster" && <Fact label="Claimed from">{d.poolThere ?? "team"}</Fact>}
              {section === "runner" && (
                <Fact label="Runs">{d.runs === "chats" ? "Chats" : "Chats and code builds"}</Fact>
              )}
              {section === "runner" && (
                <Fact label="Resources">{`${d.cpus} CPUs · ${d.memory} of memory`}</Fact>
              )}
              <Fact label="Profiles">
                {d.place === "native"
                  ? `The sign-ins in your account on ${on}`
                  : signed || "None signed in"}
              </Fact>
            </Facts>
          ) : id === "settings" ? (
            <>
              <PoolGroup title={TITLES.place}>
                <p className="ui-text-secondary">
                  {d.place && PLACES[d.place].title}
                  {d.place === "cluster" && `: ${d.context}, from ${d.file}`}
                  {(d.place === "remote" || d.place === "native") && `: ${d.machine}`}
                </p>
                <Does>
                  Moving starts a draft with this pool&apos;s settings. {pool.name} works until the
                  draft is ready, and then the draft takes its place.
                </Does>
                <Button onPress={onMove}>Move to another place</Button>
              </PoolGroup>
              {section && (
                <PoolGroup title={TITLES[section]}>
                  <Fields id={section} />
                  {asked && <UndoAsk key={JSON.stringify(asked.patch)} />}
                  {saved && <Does>Saved. The runner was made again.</Does>}
                </PoolGroup>
              )}
            </>
          ) : (
            <p className="ui-text-secondary">
              {d.place === "native"
                ? `Chats use the sign-ins in your account on ${on}.`
                : signed
                  ? `Signed in: ${signed}.`
                  : "No profile is signed in on it yet."}
            </p>
          )
        }
      </PoolDetail>
    </HeldContext.Provider>
  );
}

createRoot(document.getElementById("root") as HTMLElement).render(<App />);
