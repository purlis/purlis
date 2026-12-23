// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useState } from "react";
import { ApproveExtension } from "./ApproveExtension";
import {
  commands,
  type ExtensionAsk,
  type ExtensionTheme,
  type InstalledExtensions,
  type ThemeInForce,
  type ThemeReview,
  type ThemeTrouble,
  type WindowDraft,
  type WindowOption,
  type PlaneId,
} from "./bindings";
import { extensionsChanged } from "./extensionsOn";
import { offersFrom, useOffersOff } from "./offersPref";
import { emit } from "@tauri-apps/api/event";
import { listen, thisWindow } from "./here";
import { Choice, SettingActions } from "./settings/components";
import { plainLine } from "./settings/iconsPick";
import { iconThemeComplaints, offeredIconThemes, projectThemeChanged } from "./projectTheme";
import {
  BUILT_IN,
  CLASSIC,
  crossfadeIn,
  drawIn,
  inForce,
  PREFERS_LIGHT,
  PREFERS_MORE_CONTRAST,
  moreContrastAsked,
  onPersonLook,
  personAsked,
  personLook,
  sameTheme,
  systemIsLight,
  THEME_ALIASES,
  type Theme,
} from "./theme/theme";
import {
  atCreation,
  builtInMine,
  forgetTheirTheme,
  sayAboutThisMachine,
  sayTheFloors,
  sayYourColours,
  theirFloors,
  theirMine,
  theirThemeOnce,
} from "./windowprefs";
import { drawNatively, forgetNativeWindow } from "./theme/native";
import { keepUnderPreview } from "./theme/hoverPreview";
import { inForceAsked, inForceSettled } from "./theme/partsLater";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { yourEditor } from "./yourEditor";
import { setDraftHere } from "./themeDrafts";
import { Button } from "./ui/button/Button";
import { Dialog } from "./ui/dialog/Dialog";
import { ListFilter, noMatchSaid, useListFilter } from "./ui/list/ListFilter";

/**
 * What has contributed what to this window, and the question charter asks before anything new
 * contributes at all.
 *
 * **This is ADR 0041's registry, and the runtime is behind it, not in it.** An extension is a
 * directory the operator points at; charter reads its manifest, hashes its whole directory,
 * lists what it says it brings — each capability it asks for first (ADR 0053), then its themes,
 * panels, views and program — and puts none of it in force until it is approved. A declared
 * program is started by the core's executor when the operator opens one of its views, and
 * never from here: this dialog only reads, asks and records the answer. A manifest asking for a
 * capability this charter does not know is listed as refused, in the core's sentence naming it.
 *
 * **A built-in extension ships inside charter** (charter-app#339) and is trusted through the
 * app, so it has nothing to review. It is marked "built-in", and it is turned off on this
 * machine rather than removed — the app would bring a removed one back at the next read. A
 * project or a workspace turns it off as it turns off any extension (Project settings).
 *
 * **It is called an extension and not a plugin, everywhere, deliberately.** `enabledPlugins` in
 * the first-open dialog is Claude Code's plugin list, travelling in a project's committed
 * settings. Two things called "plugin" in two lists in one window is a consent surface that has
 * stopped being read (ADR 0041).
 *
 * **The honest sentence is not written here.** {@link ExtensionAsk.runs_as_you} comes out of
 * `purlis_core::extension::RUNS_AS_YOU` and is rendered as given. A dialog that composed its
 * own words about what an extension can reach would drift kinder than the truth one edit at a
 * time — and the truth is that a subprocess runs as the operator does, so what is listed is a
 * declaration and never a limit. A prompt that implied a cage would be worse than no prompt: it
 * would manufacture confidence charter cannot back.
 */
export function Extensions({
  onClose,
  plane,
}: {
  onClose: () => void;
  /** The project in front, which holds the shell tab a terminal editor opens the record in
   *  (#1894); none when the dialog is opened over no project. */
  plane?: PlaneId;
}) {
  const [listed, setListed] = useState<InstalledExtensions | null>(null);
  const [asking, setAsking] = useState<ExtensionAsk | null>(null);
  const [went, setWent] = useState<string | null>(null);
  const [iconTrouble, setIconTrouble] = useState<ReadonlyMap<string, IconTrouble[]>>(new Map());

  // What each approved extension's icon theme got wrong (#1145), read again with the list: an
  // approval or a removal changes which icon themes there are.
  useEffect(() => {
    let gone = false;
    void offeredIconThemes().then((offered) => {
      if (!gone) setIconTrouble(iconTroubleOf(offered));
    });
    return () => {
      gone = true;
    };
  }, [listed]);

  const reread = useCallback(async () => {
    const answered = await commands.installedExtensions();
    if (answered.status === "error") {
      setWent(answered.error);
      return;
    }
    setWent(null);
    setListed(answered.data);
    // An approval or a removal changes what every project has on, and which themes there are.
    extensionsChanged();
    projectThemeChanged();
    await drawWhatIsInForce({ reread: true });
  }, []);

  // The first read, written as `Opener`'s is: the command's own promise, a `gone` flag, and
  // the state set inside the callback. Not `void reread()` — `react-hooks/set-state-in-effect`
  // reads a call in an effect body as synchronous however far the setState is from it, and the
  // shape that satisfies it is also the one that stops a dialog closed mid-read from setting
  // state on nothing.
  useEffect(() => {
    let gone = false;
    void commands
      .installedExtensions()
      .then((answered) => {
        if (gone) return;
        if (answered.status === "error") setWent(answered.error);
        else setListed(answered.data);
      })
      // A call that never reached the core is said, as its refusal is (#630): a dialog left
      // reading for ever says nothing true.
      .catch((why: unknown) => {
        if (!gone) setWent(`purlis could not read the installed extensions: ${String(why)}`);
      });
    void drawWhatIsInForce({ reread: true });
    return () => {
      gone = true;
    };
  }, []);

  const add = async () => {
    const picked = await commands.pickExtension();
    if (picked.status === "error") return setWent(picked.error);
    if (picked.data === null) return;
    const read = await commands.installExtension(picked.data);
    if (read.status === "error") return setWent(read.error);
    // The core wrote it into the record, unapproved: listed as it is now, whatever the answer.
    // One that contributes only themes is a set of theme folders, and asks nothing (ADR 0098).
    await reread();
    if (read.data !== null) setAsking(read.data);
  };

  const approve = async (ask: ExtensionAsk) => {
    // The fingerprint that was on screen, handed straight back. What is recorded is what was
    // read out loud, so a write between the drawing and the click is not consented to — it
    // makes the next launch ask again (charter-app#123's shape).
    const said = await commands.approveExtension(ask.id, ask.path, ask.fingerprint);
    setAsking(null);
    if (said.status === "error") return setWent(said.error);
    await reread();
  };

  const forget = async (id: string) => {
    const said = await commands.forgetExtension(id);
    if (said.status === "error") return setWent(said.error);
    await reread();
  };

  /** The record, in your editor (#1296): the core opens this machine's own record and no
   *  other file, so the window names the project in front and the editor and nothing else. A
   *  terminal editor opens in a shell tab of that project (#1894); with none, the core says why. */
  const openRecord = async () => {
    const editor = yourEditor();
    if (editor === undefined)
      return setWent("Choose your editor in Settings › You › Editor first, then open it here.");
    const said = await commands.openExtensionRecord(plane ?? null, editor);
    setWent(said.status === "error" ? said.error : null);
  };

  const turn = async (id: string, on: boolean) => {
    const said = await commands.setExtensionOn(id, on);
    if (said.status === "error") return setWent(said.error);
    await reread();
  };

  // **No dialog opens another** (#2910): a Review asks in place of this dialog, which comes back
  // as it was once the question is answered.
  if (asking)
    return (
      <ApproveExtension
        ask={asking}
        onApprove={(ask) => void approve(ask)}
        onCancel={() => setAsking(null)}
      />
    );
  const installed = listed?.extensions ?? [];
  return (
    <Dialog
      onClose={onClose}
      title="Extensions"
      titleId="extensions"
      className="extensions"
      cancel={{ children: "Done" }}
    >
      {/* `tabIndex={0}` on every button in this dialog, per `docs/ui-primitives.md`
          (charter-app#186): reviewing or removing an extension is never a mouse-only act, on the
          one surface in the window that is about trust. */}
      <Button onPress={() => void add()}>Add an extension…</Button>

      {/* What went wrong, drawn as trouble (#630). Not yet a live region: `Notice.guard` counts
          every one by file. */}
      {went && <p className="trouble">{went}</p>}

      {listed === null && !went && <p className="pending">Reading the installed extensions…</p>}

      {listed?.unreadable && (
        <>
          <p className="came-back ui-text-secondary">
            purlis could not read this machine&rsquo;s extension record, so nothing an extension
            declares is in force: {listed.unreadable}
          </p>
          {/* The sentence names the file; once it is mended, one press reads it again rather
              than closing and reopening the dialog (NO-8, #1233). Approving writes nothing over
              a record purlis could not read, so reading is the only fix, and Open in your editor
              is where it is mended (#1296). A row of their own under the sentence, not two
              buttons inside it (#1719). */}
          <SettingActions>
            <Button onPress={() => void reread()}>Read again</Button>
            <Button onPress={() => void openRecord()}>Open in your editor</Button>
          </SettingActions>
        </>
      )}

      <h3 className="ui-text-heading">purlis&rsquo;s own themes</h3>
      <ul className="contributes">
        {(listed?.built_in_themes ?? []).map((name) => (
          <li key={name}>
            <code>{name}</code>
          </li>
        ))}
      </ul>

      <h3 className="ui-text-heading">Installed</h3>
      {/* A claim, then the way out as the window names it (`docs/ui-copy.md`, #630). */}
      {listed && installed.length === 0 && (
        <EmptyState
          variant="panel"
          headline="No extensions installed yet"
          body="Add an extension… points purlis at the directory that holds one."
        />
      )}
      <InstalledRows
        rows={installed}
        iconTrouble={iconTrouble}
        onReview={setAsking}
        onTurn={(id, on) => void turn(id, on)}
        onForget={(id) => void forget(id)}
      />

      {(listed?.dropped ?? []).length > 0 && (
        <>
          <h3 className="ui-text-heading">Dropped from the record</h3>
          <ul className="contributes">
            {listed?.dropped.map((why) => (
              <li key={why}>{why}</li>
            ))}
          </ul>
        </>
      )}
    </Dialog>
  );
}

/** What an extension is filtered by: its name. */
const extensionName = (row: InstalledExtensions["extensions"][number]) => row.name;

const EXTENSIONS = { one: "extension", many: "extensions" };

/**
 * **The installed extensions**, each with its standing and its answers; more than about seven
 * are filtered by name (#2910).
 */
function InstalledRows({
  rows,
  iconTrouble,
  onReview,
  onTurn,
  onForget,
}: {
  rows: InstalledExtensions["extensions"];
  iconTrouble: ReadonlyMap<string, readonly IconTrouble[]>;
  onReview: (ask: ExtensionAsk) => void;
  onTurn: (id: string, on: boolean) => void;
  onForget: (id: string) => void;
}) {
  const { query, setQuery, shown, filtered } = useListFilter(rows, extensionName);
  // **Stop offers from <extension>, undone here** (#4769): a row whose offers the person
  // stopped has a switch that turns them back on, kept while the dialog is open so turning it
  // back off is the same switch.
  const offersOff = useOffersOff();
  const [stoppedHere] = useState(() => new Set(offersOff));
  return (
    <>
      {filtered && (
        <ListFilter noun={EXTENSIONS} total={rows.length} query={query} onQuery={setQuery} />
      )}
      {filtered && shown.length === 0 && (
        <p className="came-back ui-text-secondary" role="status">
          {noMatchSaid(EXTENSIONS, query)}
        </p>
      )}
      <ul className="extension-rows">
        {shown.map((row) => (
          <li key={row.id} data-standing={row.standing} data-source={row.source}>
            <span className="name" id={`name-${row.id}`}>
              {row.name}
            </span>
            {row.source === "app" && <span className="built-in">built-in</span>}
            <code className="where">{row.path}</code>
            <span className="standing">
              {row.on ? standingReads(row.standing) : "off on this machine — contributing nothing"}
            </span>
            {/* Said as it arrives (#630): a row's trouble is read out, not only drawn. */}
            {row.refused && (
              <span className="came-back ui-text-secondary" role="status">
                {row.refused}
              </span>
            )}
            {row.themes_in_force.length > 0 && (
              <span className="in-force">Drawing: {row.themes_in_force.join(", ")}</span>
            )}
            {/* Why the theme engine refused each colour theme, or what it left out (#2321). */}
            {row.theme_trouble.map((trouble) => (
              <span
                key={trouble.name}
                className="came-back ui-text-secondary theme-trouble"
                role="status"
              >
                {themeTroubleSaid(trouble)}
              </span>
            ))}
            {(iconTrouble.get(row.id) ?? []).map((trouble) => (
              <span
                key={trouble.name}
                className="came-back ui-text-secondary icon-trouble"
                role="status"
              >
                {troubleSaid(trouble)}
              </span>
            ))}
            {(stoppedHere.has(row.id) || offersOff.includes(row.id)) && (
              <span className="extension-on">
                <Choice
                  ids={{
                    id: `offers-${row.id}`,
                    labelledBy: `name-${row.id} offers-${row.id}-said`,
                  }}
                  kind="switch"
                  checked={!offersOff.includes(row.id)}
                  onCheckedChange={(on) => offersFrom(row.id, on)}
                />
                <label htmlFor={`offers-${row.id}`} id={`offers-${row.id}-said`}>
                  Offers its views
                </label>
              </span>
            )}
            {row.ask && <Button onPress={() => onReview(row.ask as ExtensionAsk)}>Review</Button>}
            {row.source === "app" ? (
              // On or off the moment it is turned: the settings set's switch (#1860), named by
              // the extension and the words beside it, which turn it too.
              <span className="extension-on">
                <Choice
                  ids={{
                    id: `on-${row.id}`,
                    labelledBy: `name-${row.id} on-${row.id}-said`,
                  }}
                  kind="switch"
                  checked={row.on}
                  onCheckedChange={(on) => onTurn(row.id, on)}
                />
                <label htmlFor={`on-${row.id}`} id={`on-${row.id}-said`}>
                  On this machine
                </label>
              </span>
            ) : (
              <Button onPress={() => onForget(row.id)}>Remove</Button>
            )}
          </li>
        ))}
      </ul>
    </>
  );
}

/** One contributed icon theme that got something wrong, and what. */
type IconTrouble = { name: string; complaints: readonly string[] };

/** The most complaints said about one icon theme, and the longest one said whole: a theme
 *  that is wrong everywhere is said to be in a line, not a page. */
const MOST_COMPLAINTS = 3;
const LONGEST_COMPLAINT = 160;

/** Each extension's icon themes that got something wrong, by the extension's id. */
function iconTroubleOf(offered: readonly ExtensionTheme[]): Map<string, IconTrouble[]> {
  const by = new Map<string, IconTrouble[]>();
  for (const one of offered) {
    const complaints = iconThemeComplaints(one.text);
    if (complaints.length === 0) continue;
    by.set(one.extension, [...(by.get(one.extension) ?? []), { name: one.name, complaints }]);
  }
  return by;
}

/** At most {@link MOST_COMPLAINTS} complaints, each cut to a line, and how many more. */
function complaintsSaid(complaints: readonly string[]): string {
  const cut = (text: string) => plainLine(text, LONGEST_COMPLAINT);
  const said = complaints.slice(0, MOST_COMPLAINTS).map(cut).join("; ");
  const more = complaints.length - MOST_COMPLAINTS;
  return `${said}${more > 0 ? `; and ${more} more` : ""}`;
}

/** One icon theme's complaints as a sentence, bounded: its text is the extension's. */
export function troubleSaid({ name, complaints }: IconTrouble): string {
  return `Icon theme “${plainLine(name)}”, drawn as purlis’s own where it is wrong: ${complaintsSaid(complaints)}.`;
}

/**
 * One colour theme's trouble as a sentence, bounded as an icon theme's is: why the theme engine
 * refused it, so Purlis is drawn in its place, or what it left out of a theme it draws. The
 * words are the engine's; `purlis theme check` says them in full.
 */
export function themeTroubleSaid({ name, complaints, refused }: ThemeTrouble): string {
  const theme = `Theme “${plainLine(name)}”`;
  if (refused) return `${theme} is not drawn, and Purlis is: ${complaintsSaid(complaints)}.`;
  return `${theme} is drawn without what purlis left out: ${complaintsSaid(complaints)}.`;
}

/** What a standing says, in the words to put in front of the operator. */
function standingReads(standing: string): string {
  if (standing === "approved") return "approved";
  if (standing === "themes") return "themes only — needs no approval";
  if (standing === "changed") return "changed since you approved it — contributing nothing";
  return "not approved — contributing nothing";
}

/** Whose themes may be drawn: the project in front's extensions, or every approved one when no
 *  project is in front (charter-app#253, ADR 0048). */
let allowed: ReadonlySet<string> | "every" = "every";
/** What the project in front picked (charter-app#273), as its file holds it — `purlis-dark`,
 *  `purlis-light` (or an id they had before), `system` or `<extension>/<theme>` — or `null`
 *  when it picked nothing. */
let picked: string | null = null;
/** The project and workspace in front (#2323), whose theme levels and theme folders the engine
 *  reads; `null` with no project in front. A workspace of `null` is the plane root. */
let where: { plane: PlaneId; workspace: string | null } | null = null;
/** Whether the next theme drawn is a switch to another workspace's, which crossfades. */
let switching = false;
/** The projects and workspaces whose in-plane picks were mapped into the person's choices
 *  this launch, so each is asked once. */
const adopted = new Set<string>();
/** Whether the core is to survey the extensions' themes again: an approval or a removal changes
 *  which there are. */
let surveyAgain = false;
/** Bumped by every draw: a draw that waited on the core and was overtaken draws nothing. */
let drawing = 0;

/**
 * Draws the theme the project in front has — `on` is what that project has on
 * (`extensionsOn.ts`, the core's `extension::project::resolve`), or `"every"` with no project in
 * front; `pick` is what it picked (`projectTheme.ts`, the core's `extension::project::theme`).
 *
 * `unread` is why what the project has on could not be read (#4822): `on` is then none of its
 * extensions, so the window still asks what is in force and draws what it can, and a Notice says
 * why an extension's theme the project may be on is not drawn.
 */
export function drawThemeFor(
  on: ReadonlySet<string> | "every",
  pick: string | null = null,
  at?: { plane: PlaneId; workspace?: string },
  unread?: string,
) {
  sayTheUnread(unread, pick, at?.plane);
  return drawFor(on, pick, at);
}

/**
 * Draws your own theme over the window while Settings shows (#10007), as with no project in
 * front. `unread` is the project in front's, whose Notice stays said: Settings is where the
 * person puts it right.
 */
export function drawYourTheme(unread?: { plane: PlaneId; pick: string | null; why: string }) {
  sayTheUnread(unread?.why, unread?.pick ?? null, unread?.plane);
  const drawn = drawFor("every", null);
  // As it was last read, in this same frame: the ask just made draws over it only a change.
  if (yours !== undefined) drawTheAnswer(yours);
  return drawn;
}

/** What the core last answered for your own theme, with no project in front, once it was read. */
let yours: ThemeInForce | undefined;
/** How many reads of it were made: an answer to any but the newest is dropped. */
let yourReads = 0;
/** Whether the first read of it is out. */
let firstReadOut = false;

/**
 * **Reads your own theme ahead** (#10250), so that Settings, drawn in it, is never drawn in the
 * project's first while the core is asked ({@link drawYourTheme}). Read once at work in a project,
 * and again as what a theme is drawn from changes ({@link drawWhatIsInForce}).
 *
 * Asked with `theme_in_force_at`, which watches nothing: `theme_in_force` points the window's one
 * watch at the folders of what it was asked for, and the project's are the ones drawn.
 */
export function readYourThemeAhead(): void {
  if (yours !== undefined || firstReadOut) return;
  firstReadOut = true;
  void readYourTheme().finally(() => {
    firstReadOut = false;
  });
}

async function readYourTheme(): Promise<void> {
  const mine = ++yourReads;
  const again = surveyAgain;
  const given = await commands
    .themeInForceAt(null, null, systemIsLight(), moreContrastAsked(), again, null, personAsked())
    .then((answered) => answerOf(answered))
    .catch(() => null);
  if (given !== null && again) surveyAgain = false;
  if (mine !== yourReads || given === null) return;
  yours = given;
  if (given.follows_system === true) followSystem();
}

/** The answer in what the core sent, or `null` for one that is not one (a window outside the app,
 *  a test's core). */
function answerOf(
  answered: Awaited<ReturnType<typeof commands.themeInForce>>,
): ThemeInForce | null {
  const given = answered.status === "ok" ? (answered.data as ThemeInForce | null) : null;
  return typeof given === "object" ? given : null;
}

/** Draws the theme {@link drawThemeFor} and {@link drawYourTheme} ask for. */
function drawFor(
  on: ReadonlySet<string> | "every",
  pick: string | null,
  at?: { plane: PlaneId; workspace?: string },
) {
  const next = at === undefined ? null : { plane: at.plane, workspace: at.workspace ?? null };
  // A switch to another workspace (or project) repaints with a short crossfade; the first draw
  // of the launch is at once.
  if (where !== null && next !== null)
    switching ||= where.plane !== next.plane || where.workspace !== next.workspace;
  allowed = on;
  picked = pick;
  where = next;
  if (next !== null) adoptOnce(next.plane, next.workspace);
  return askAndDraw();
}

/** Says, or takes back, why the project in front's extensions were not read (#4822). Only a
 *  pick of an extension's theme (`<extension>/<theme>`) is surely not drawn; with any other pick,
 *  or none, an extension's theme is drawn only where the levels come to one, so it may not be. */
function sayTheUnread(unread: string | undefined, pick: string | null, plane?: PlaneId) {
  const surely = pick !== null && pick.includes("/");
  sayAboutThisMachine(
    "extensions unread",
    unread === undefined
      ? undefined
      : {
          severity: "warn",
          detail: `${surely ? "The extension's theme this project picked is not drawn" : "An extension's theme this project is on may not be drawn"}: purlis could not read which extensions it has on (${plainLine(unread)}).`,
          remedy:
            plane === undefined
              ? "save the project's settings, or turn an extension on or off, and purlis reads them again"
              : "Read again asks once more, as saving the project's settings or turning an extension on or off does",
          ...(plane === undefined ? {} : { readAgain: plane }),
        },
  );
}

/**
 * **The options of the theme the window draws** (#2325), each with the value it is drawn with
 * and whether a choice made it: the core's theme engine answers (`theme_in_force`), for what
 * the project in front picked and has on. Settings › Theme shows them; nothing is drawn.
 * An answer the core cannot give is no options.
 */
export async function themeOptionsInForce(): Promise<readonly WindowOption[]> {
  const on = allowed === "every" ? null : [...allowed];
  try {
    const answered = await commands.themeInForce(
      picked,
      on,
      systemIsLight(),
      moreContrastAsked(),
      false,
      where,
      null,
      personAsked(),
    );
    if (answered.status !== "ok") return [];
    const given = answered.data as typeof answered.data | null;
    return Array.isArray(given?.options) ? given.options : [];
  } catch {
    return [];
  }
}

/**
 * **Maps today's in-plane theme picks into the person's choices once** (#2323): the project's
 * local file's pick and a LOCAL workspace's become the person's own, kept on this machine, so they
 * survive a re-clone. The core copies only where nothing is kept yet, so it says something at most
 * once; what it says is a Notice. A refusal (#10003: asked from a window outside the project's)
 * maps nothing, so the place is forgotten and the next draw of it asks again.
 */
function adoptOnce(plane: PlaneId, workspace: string | null) {
  const key = `${plane}\u0000${workspace ?? ""}`;
  if (adopted.has(key)) return;
  adopted.add(key);
  void commands
    .themeLevelsAdopt(plane, workspace)
    .then((said) => {
      if (said.status === "error") adopted.delete(key);
      if (said.status !== "ok" || !Array.isArray(said.data) || said.data.length === 0) return;
      sayAboutThisMachine("theme choice", {
        severity: "warn",
        detail: said.data.join(" "),
        remedy: "change it in Settings › Theme, which says where the theme drawn comes from",
      });
      projectThemeChanged(plane);
    })
    .catch(() => undefined);
}

/** For tests: forget what was asked and for whom. */
export function forgetExtensionThemes() {
  allowed = "every";
  picked = null;
  where = null;
  switching = false;
  adopted.clear();
  surveyAgain = false;
  yours = undefined;
  yourReads = 0;
  firstReadOut = false;
  following = false;
  landed = undefined;
  unfollowSystem?.();
  unfollowSystem = undefined;
  unfollowContrast?.();
  unfollowContrast = undefined;
  unfollowLook?.();
  unfollowLook = undefined;
  unfollowFolders?.();
  unfollowFolders = undefined;
  unfollowYourChoices?.();
  unfollowYourChoices = undefined;
  forgetTheirTheme();
  forgetNativeWindow();
}

/** How to stop following the system's appearance, while it is followed. */
let unfollowSystem: (() => void) | undefined;

/**
 * Asks again when the operating system turns light or dark, while the theme in force follows it.
 * One listener for the life of the window, started by the first theme that follows it.
 */
function followSystem() {
  if (unfollowSystem !== undefined || typeof matchMedia !== "function") return;
  const query = matchMedia(PREFERS_LIGHT);
  const changed = () => {
    if (following) void drawWhatIsInForce();
    // The project's theme stays as it is, and yours, read ahead, does not.
    else if (yours?.follows_system === true) void readYourTheme();
  };
  query.addEventListener("change", changed);
  unfollowSystem = () => query.removeEventListener("change", changed);
}

/** How to stop following the system's contrast. */
let unfollowContrast: (() => void) | undefined;

/**
 * **Draws again when the operating system asks for more contrast, or stops asking** (#2328),
 * whatever the theme in force: one that has an appearance tagged high contrast draws it. One
 * listener for the life of the window, started by the first draw.
 */
function followContrast() {
  if (unfollowContrast !== undefined || typeof matchMedia !== "function") return;
  const query = matchMedia(PREFERS_MORE_CONTRAST);
  const changed = () => void drawWhatIsInForce();
  query.addEventListener("change", changed);
  unfollowContrast = () => query.removeEventListener("change", changed);
}

/** The event the core sends this window when a theme folder it draws from changed on disk
 *  (`themewatch.rs`, #2324). */
export const THEME_FOLDERS_CHANGED = "theme-folders-changed";

/** How to stop hearing the theme folders change. */
let unfollowFolders: (() => void) | undefined;

/**
 * **Draws again when a theme folder the window draws from changes on disk** (#2324): the core
 * watches the folders `theme_in_force` reads, and says when one changed; the window asks again,
 * the one way it ever asks, so the floors and the font approvals hold on a reload as at launch.
 * What a level chooses may name a folder just made, so the picks are asked again too. One
 * listener for the life of the window, started by the first draw.
 */
function followThemeFolders() {
  if (unfollowFolders !== undefined) return;
  let gone = false;
  const unfollow = () => {
    gone = true;
    void stop.then((off) => off?.()).catch(() => undefined);
  };
  const stop = listen<{ survey?: unknown }>(THEME_FOLDERS_CHANGED, (said) => {
    if (gone) return;
    projectThemeChanged();
    void drawWhatIsInForce({ reread: said.payload?.survey === true });
  }).catch(() => {
    // Not heard this time: the next draw listens again.
    if (unfollowFolders === unfollow) unfollowFolders = undefined;
    return undefined;
  });
  unfollowFolders = unfollow;
}

/** **You chose a theme of your own**, or an option of it (#10262): told to every window by the
 *  window it was chosen in, which the core tells nothing of a choice (`theme-choices.json` is no
 *  theme folder). */
export const YOUR_THEME_CHOSEN = "your-theme-chosen";

/** What {@link YOUR_THEME_CHOSEN} carries: the window it was chosen in. */
type YourThemeChosen = { from: string };

/** Tells every window that you chose a theme of your own here ({@link YOUR_THEME_CHOSEN}). */
export function yourThemeChosen(): void {
  void emit(YOUR_THEME_CHOSEN, { from: thisWindow() } satisfies YourThemeChosen).catch(
    () => undefined,
  );
}

/** How to stop hearing your choices change. */
let unfollowYourChoices: (() => void) | undefined;

/**
 * **Reads your theme again when you chose another in another window** (#10262), so Settings,
 * drawn in it, never shows your old one first ({@link drawYourTheme}). With your theme drawn
 * (Settings, or no project in front), it is drawn again. The window it was chosen in draws it
 * already. One listener for the life of the window, started by the first draw.
 */
function followYourChoices() {
  if (unfollowYourChoices !== undefined) return;
  let gone = false;
  const unfollow = () => {
    gone = true;
    void stop.then((off) => off?.()).catch(() => undefined);
  };
  const stop = listen<YourThemeChosen>(YOUR_THEME_CHOSEN, (said) => {
    if (gone || said.payload?.from === thisWindow()) return;
    if (where === null) void drawWhatIsInForce();
    else if (yourReads > 0) void readYourTheme();
  }).catch(() => {
    // Not heard this time: the next draw listens again.
    if (unfollowYourChoices === unfollow) unfollowYourChoices = undefined;
    return undefined;
  });
  unfollowYourChoices = unfollow;
}

/**
 * Says, or takes back, that the theme chosen is not drawn and why (#2324): the engine refused
 * it — a save that is not a theme, a value out of its bounds, or a project's font file that
 * changed since the project was approved — and Purlis is drawn in its place.
 *
 * **When the engine says the project's approval would let it be drawn** (`review`, #2647), the
 * Notice offers Review and allow for the project in front — its trust ask, asked again in place
 * — only when what the project asks for again is font files alone (`fonts`). When it asks for
 * more (`more`), or this machine never approved it (`unapproved`), the Notice offers no button
 * and says the project is reviewed where it is opened.
 */
function sayTheRefused(refused: ThemeTrouble | null | undefined, review: ThemeReview | null) {
  if (refused == null) {
    sayAboutThisMachine("theme refused", undefined);
    return;
  }
  const plane = review === "fonts" ? where?.plane : undefined;
  sayAboutThisMachine("theme refused", {
    severity: "warn",
    detail: themeTroubleSaid(refused),
    remedy:
      plane !== undefined
        ? "review the font files that changed and allow them, and the theme is drawn with them; or fix it in its theme folder"
        : review === "more"
          ? "this project asks for more than font files since you approved it, so it is not allowed from a theme; close the project and open it again to review everything it asks for, or fix it in its theme folder"
          : review === "unapproved"
            ? "this project has not been approved on this machine, so its font files are not allowed from a theme; close the project and open it again to review everything it asks for, or fix it in its theme folder"
            : "fix it in its theme folder, and it is drawn again when you save; a project's font file is drawn once you approve the project again",
    ...(plane === undefined ? {} : { review: plane }),
  });
}

/** Whether the theme in force follows the system's appearance, as the core last said. */
let following = false;

/**
 * **What a project switch draws without asking**: a built-in the project picked (by its id or
 * an id it had before), or the person's own theme where the core said no level of the project in
 * front chooses — both resolved by the core and handed to the window as it was created, and both
 * what the engine answers for those picks (`purlis_core::theme::resolve_levels`). So the switch
 * repaints in the frame it happens in, with no frame of the last project's theme while the core
 * is asked. Anything else is the core's to say: with no project in front, the person's machine
 * default may choose a theme folder (#2602), so the core is asked.
 */
function handedFor(pick: string | null): { theme: Theme; mine: readonly string[] } | undefined {
  // What was handed was drawn with the person's colours and contrast as the window was created:
  // once Settings changed them, the core is asked (#2925).
  if (personLook() !== lookHanded) return undefined;
  const has = (table: object, key: string) => Object.prototype.hasOwnProperty.call(table, key);
  // Handed before its parts were measured, the person's own theme is the core's to answer until
  // it has answered once (#4337).
  if (pick === null) {
    if (where === null) return undefined;
    const theirs = atCreation().theme.parts_later ? theirsWithPartsLanded() : theirThemeOnce();
    return theirs === undefined ? undefined : { theme: theirs, mine: theirMine() };
  }
  // Purlis Classic's pick may name an appearance the core reads with it, and Purlis's dark is
  // drawn high contrast when more contrast is asked for: the core is asked for both (#3034).
  if (pick === CLASSIC || moreContrastAsked()) return undefined;
  const id = has(THEME_ALIASES, pick) ? THEME_ALIASES[pick] : pick;
  return has(BUILT_IN, id) ? { theme: BUILT_IN[id], mine: builtInMine(id) } : undefined;
}

/** What the core answered for the person's own theme handed with no parts (#4337). */
let landed: Theme | undefined;

/** `handed`, the person's own theme, with the parts of `theme`: what it says once they land. */
const withPartsOf = (handed: Theme, theme: Theme): Theme => ({ ...handed, parts: theme.parts });

/** The person's own theme with its parts, once the core has answered with it for what is handed
 *  now: more contrast may since have asked for another of its appearances. */
function theirsWithPartsLanded(): Theme | undefined {
  const handed = theirThemeOnce();
  if (landed === undefined || handed === undefined) return undefined;
  return sameTheme(landed, withPartsOf(handed, landed)) ? landed : undefined;
}

/** The person's look the window was handed its themes in: what {@link handedFor} draws. */
const lookHanded = personLook();

/** How to stop following the person's look, while it is followed. */
let unfollowLook: (() => void) | undefined;

/** **Draws again when Settings changes the person's colours or contrast** (#2925): the engine
 *  draws them into the theme it answers with. One follower for the life of the window, started
 *  by the first draw. */
function followLook() {
  unfollowLook ??= onPersonLook(() => void drawWhatIsInForce());
}

/** Puts `theme` in force, unless it is already what is drawn — so the terminal is told only of
 *  a change — and draws the native window in it (`theme/native.ts`), which is told only of a
 *  change too. */
function draw(theme: Theme) {
  const crossfade = switching;
  switching = false;
  // The native window is told even when the page draws nothing new: whether it follows the
  // system may have changed, and it is told only of a change.
  drawNatively(theme, following);
  // A card's hover preview stays drawn until the hover ends, and this goes back then (#10250).
  if (keepUnderPreview(theme)) return;
  if (sameTheme(theme, inForce())) return;
  if (crossfade) crossfadeIn(theme);
  else drawIn(theme);
}

/**
 * Puts the theme the project in front has on the document: **the core's theme engine decides
 * it** (`theme_in_force`, `purlis_core::theme::resolve`) and the window only applies it.
 *
 * **After the first frame, never before it.** `main.tsx` draws what the window was handed as it
 * was created, so nothing is asked on the way to the first paint (ADR 0026's 2 s cold start).
 * What a project picked, and an extension's theme, which is a disk read and a fingerprint of
 * every file the extension declares, land afterwards — when the window knows which project is in
 * front (`App.tsx`). The visible cost is one repaint for an operator whose project picked a
 * theme, and the alternative is a slower launch for everybody.
 *
 * The order is the engine's: the project's pick, else the person's own `theme.json`, else the
 * first theme from an extension the project has on, else purlis's own. A built-in pick and the
 * person's own theme are drawn at once from what the window was handed ({@link handedFor}); the
 * core is asked for the rest. Nothing here throws; a
 * theme the core cannot answer keeps the window as it is.
 *
 * Asked by whatever changed what a theme is drawn from, so your own theme, once read ahead, is
 * read again behind a project's ({@link readYourThemeAhead}).
 */
export async function drawWhatIsInForce({ reread = false } = {}): Promise<void> {
  await askAndDraw({ reread });
  if (where !== null && yourReads > 0) void readYourTheme();
}

/** {@link drawWhatIsInForce}, for a draw that only the project in front, or its pick, moved. */
async function askAndDraw({ reread = false } = {}): Promise<void> {
  const mine = ++drawing;
  followContrast();
  followLook();
  followThemeFolders();
  followYourChoices();
  if (reread) surveyAgain = true;
  // A first frame standing in for an extension's theme waits for this to settle, and lands its
  // own parts if it is still drawn then: an answer that failed or kept the window (#4722).
  inForceAsked();
  const settled = () => {
    if (mine === drawing) void inForceSettled();
  };
  const handed = handedFor(picked);
  if (handed !== undefined) {
    following = false;
    sayTheRefused(null, null);
    // The person's own theme was drawn with the floors held as the window was created; a
    // built-in clears them.
    const theirs = atCreation().theme;
    sayTheFloors(picked === null ? theirFloors(theirs) : null, {
      theirs: theirs.path || undefined,
    });
    // Which of the person's colours it left out, as the core would say it (#3023).
    sayYourColours(handed.mine);
    draw(handed.theme);
    // A chat's theme draft where the window is draws in place of the pick (#2332): only the
    // core knows of one, so it is asked after this frame, and draws only when there is one.
    if (where !== null) void drawADraftOver(mine);
    else sayTheDraft(null);
    settled();
    return;
  }
  const again = surveyAgain;
  const on = allowed === "every" ? null : [...allowed];
  const forYou = where === null && on === null && picked === null;
  let answered: Awaited<ReturnType<typeof commands.themeInForce>>;
  try {
    answered = await commands.themeInForce(
      picked,
      on,
      systemIsLight(),
      moreContrastAsked(),
      again,
      where,
      null,
      personAsked(),
    );
  } catch {
    settled();
    return;
  }
  // An answer that is not one keeps what is drawn.
  const given = answerOf(answered);
  if (given === null) {
    settled();
    return;
  }
  if (again) surveyAgain = false;
  if (mine !== drawing) return;
  if (forYou) {
    yourReads += 1;
    yours = given;
  }
  drawTheAnswer(given);
  settled();
}

/** Draws what the core answered is in force, and says what it said of it. */
function drawTheAnswer(given: ThemeInForce) {
  sayTheDraft(given.draft);
  following = given.follows_system === true;
  if (following) followSystem();
  sayTheRefused(given.refused, given.review ?? null);
  sayYourColours(Array.isArray(given.mine) ? given.mine : undefined);
  if (given.theme) {
    const theme = given.theme as unknown as Theme;
    // The person's own theme file, drawn (no level chose): its way out is Use built-in.
    const mine = theirThemeOnce();
    const path = atCreation().theme.path;
    // What was handed may hold no parts yet (#4337), which says nothing of whose theme this is.
    const partsLater = atCreation().theme.parts_later;
    const handedMine = mine !== undefined && partsLater ? withPartsOf(mine, theme) : mine;
    const isMine = handedMine !== undefined && sameTheme(theme, handedMine);
    if (isMine && partsLater) landed = theme;
    const theirs = isMine && path ? path : undefined;
    sayTheFloors(typeof given.floors === "string" ? given.floors : null, { theirs });
    draw(theme);
  }
}

/** What the core said of the theme draft where the window is (#2332), for its strip. */
function sayTheDraft(draft: WindowDraft | null | undefined) {
  const here = where !== null && draft != null && typeof draft === "object" ? draft : null;
  setDraftHere(
    here === null || where === null
      ? null
      : { plane: where.plane, workspace: where.workspace, draft: here },
  );
  sayTheDraftRefused(here);
}

/**
 * **A draft the engine refuses is said as a refused theme is** (#2332, #2647): in a Notice, with
 * Review and allow only by the rules of any refused theme. The core says `fonts` only where every
 * font file the draft waits on is one the project brings where the draft is kept to, and the
 * project asks again about font files alone: its trust ask is then what lifts the refusal.
 */
function sayTheDraftRefused(draft: WindowDraft | null) {
  if (draft === null || !Array.isArray(draft.refused) || draft.refused.length === 0) {
    sayAboutThisMachine("theme draft refused", undefined);
    return;
  }
  const plane = draft.review === "fonts" ? where?.plane : undefined;
  sayAboutThisMachine("theme draft refused", {
    severity: "warn",
    detail: `Theme draft “${plainLine(draft.folder)}” is not drawn: ${complaintsSaid(draft.refused)}.`,
    remedy:
      plane !== undefined
        ? "Review and allow approves the project's own font files, the same bytes the draft carries, and the draft is drawn with them; or fix the draft and save it again"
        : "fix the draft and save it again; a font file of the project's is drawn once you approve the project again",
    ...(plane === undefined ? {} : { review: plane }),
  });
}

/**
 * **A draft over a pick the window drew at once** (#2332): the core is asked as it is for every
 * other theme, and only an answer that names a draft it draws is drawn. Anything else keeps the
 * pick, which is what the core would have answered.
 */
async function drawADraftOver(mine: number): Promise<void> {
  const on = allowed === "every" ? null : [...allowed];
  let answered: Awaited<ReturnType<typeof commands.themeInForce>>;
  try {
    answered = await commands.themeInForce(
      picked,
      on,
      systemIsLight(),
      moreContrastAsked(),
      false,
      where,
      null,
      personAsked(),
    );
  } catch {
    return;
  }
  const given = answered.status === "ok" ? (answered.data as typeof answered.data | null) : null;
  if (mine !== drawing) return;
  if (given === null || typeof given !== "object") return;
  sayTheDraft(given.draft);
  if (given.draft?.drawn !== true || !given.theme) return;
  following = given.follows_system === true;
  if (following) followSystem();
  sayTheFloors(typeof given.floors === "string" ? given.floors : null, {});
  sayYourColours(Array.isArray(given.mine) ? given.mine : undefined);
  draw(given.theme as unknown as Theme);
}

/**
 * **Compare** (#2332): while it is held the window draws the theme as kept, without the draft;
 * let go, and it draws what is in force again. Asked of the core the one way a theme is asked.
 */
export async function compareWithKept(held: boolean): Promise<void> {
  if (!held) {
    await drawWhatIsInForce();
    return;
  }
  const mine = ++drawing;
  // It overtakes any ask out, so it is the one a stand-in waits on now (#4822).
  inForceAsked();
  const on = allowed === "every" ? null : [...allowed];
  let answered: Awaited<ReturnType<typeof commands.themeInForce>> | undefined;
  try {
    answered = await commands.themeInForce(
      picked,
      on,
      systemIsLight(),
      moreContrastAsked(),
      false,
      where,
      true,
      personAsked(),
    );
  } catch {
    answered = undefined;
  }
  if (mine !== drawing) return;
  const given = answered?.status === "ok" ? (answered.data as typeof answered.data | null) : null;
  if (given !== null && typeof given === "object" && given.theme)
    draw(given.theme as unknown as Theme);
  void inForceSettled();
}
