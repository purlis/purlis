// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState, type ReactNode } from "react";
import { dequal } from "dequal/lite";
import { OctagonAlert, TriangleAlert } from "lucide-react";
import { ApprovePlane } from "./ApprovePlane";
import {
  commands,
  type AlertRow,
  type AlertWay,
  type DoctorFix,
  type FontReview,
  type PlaneId,
  type SecretSettled,
} from "./bindings";
import type { AlertsReading } from "./alerts";
import { useAlertFix } from "./alertFix";
import { identityNowOf, sendIdentity, useFixForm, type Fixer } from "./Doctor";
import { useSeenOnThisMachine } from "./dismissals";
import { drawWhatIsInForce, yourThemeChosen } from "./Extensions";
import { extensionsChanged } from "./extensionsOn";
import { Notice, type NoticeAction } from "./Notice";
import { RequestMerge } from "./SavingMerge";
import { projectThemeChanged } from "./projectTheme";
import { clockNow } from "./rowClock";
import { openForADay, tellSaved, tellSavingSaid, whenSaid, whileSaving } from "./saving";
import {
  sayAboutThisMachine,
  THEME_FOLDER_OFFERED,
  usingTheBuiltIn,
  usingTheDefaultLayout,
  type MachineAlert,
} from "./windowprefs";

/**
 * **What purlis says is wrong, as Notices in the Inbox** (#1695, D-1695-1): the rows the Alerts
 * drawer listed (NO-6, #1238), folded into the one list that waits on the person (spec #1688,
 * I-4). Each is a Notice of the Inbox's, so it stands with the project's other Notices, the most
 * important first, and the status line's Notices button counts it.
 *
 * - **This project's alerts**: its pin, its front door, its workspaces' layout, its root. The
 *   core decides them (`purlis_core::alerts`, the same rows `purlis statusline` draws), and
 *   each carries the way out the core gave it (`AlertRow.way`): a Settings group or setting, a
 *   fix of the doctor's registry (with its form, #1301), the outer project, the Saving view.
 * - **This machine's**: a theme or layout file purlis could not use as written, with its
 *   Settings group, Use the built-in theme or Use the default layout (each asks first), or
 *   Dismiss; a theme refused for a project's font file its approval does not hold, with Review
 *   and allow (#2647); what a project has on, unread, with Read again (#4871).
 * - **Another project's**: the drawer listed every project's, because the one that matters is
 *   often not the one in front. Here each other project with alerts is one Notice, "N alerts in
 *   name", whose way out opens that project's Inbox, where they are listed whole.
 * - **What could not be read**, said as trouble with Read again: an alert purlis could not read
 *   is never a silent nothing.
 *
 * An alert is a standing state, not an event: it goes when it is fixed, and is never noted as
 * an update kept for a day (D-1695-1). Nothing here is answered in bulk.
 */
export function InboxAlerts({
  plane,
  reading,
  machine,
  elsewhere,
  does,
}: {
  plane: PlaneId;
  /** Every open project's alerts, as the window last read them. */
  reading: AlertsReading;
  /** What the window says about this machine (`windowprefs.ts`). */
  machine: readonly MachineAlert[];
  /** The other projects this window holds, with what each is called on its tab. */
  elsewhere: readonly { plane: PlaneId; name: string }[];
  does: InboxAlertsDo;
}) {
  return (
    <>
      {machine.map((alert) =>
        alert.themeFolder ? (
          <ThemeFolderOffer key={alert.subject} alert={alert} />
        ) : alert.review !== undefined ? (
          <RefusedThemeReview key={alert.subject} alert={alert} plane={alert.review} />
        ) : (
          <MachineRow key={alert.subject} alert={alert} onOpenSettings={does.openSettings} />
        ),
      )}
      <ThisProject plane={plane} reading={reading} does={does} />
      {reading.at === "read" &&
        elsewhere.map(({ plane: other, name }) => {
          const read = reading.planes.find((one) => one.plane === other);
          const count = read?.alerts.length ?? 0;
          if (count === 0 && (read?.stopped ?? null) === null) return null;
          return (
            <Notice
              key={other}
              cause={`alerts-elsewhere:${other}`}
              tone={read?.alerts.some((one) => one.severity === "bad") ? "trouble" : "news"}
              link={{ label: `See them in ${name}`, onPress: () => does.openInboxOf(other) }}
            >
              {count === 1 ? `1 alert in ${name}` : `${count} alerts in ${name}`}
              {read?.stopped != null && ", and purlis stopped looking there"}
            </Notice>
          );
        })}
    </>
  );
}

/** **Every open project's alerts, as the window holds them** (#1695): read once for the window
 *  (`alerts.ts`), and handed to each project, whose Inbox lists its own. */
export type WindowAlerts = {
  reading: AlertsReading;
  /** The projects this window holds, in the strip's order. */
  planes: readonly PlaneId[];
  /** What a project is called on its tab. */
  nameOf: (plane: PlaneId) => string;
  does: InboxAlertsDo;
};

/**
 * What a project's view draws from the window's alerts: its own reading, and what its Inbox says
 * of each other project (`InboxAlerts`: how many, whether one is bad, whether purlis stopped
 * looking there, and its name). Not another project's alerts themselves, which only that
 * project's view lists.
 */
function drawnIn(plane: PlaneId, alerts: WindowAlerts): unknown {
  const { reading, planes, nameOf, does } = alerts;
  const readOf = (one: PlaneId) =>
    reading.at === "read" ? reading.planes.find((read) => read.plane === one) : undefined;
  return {
    at: reading.at,
    why: reading.at === "failed" ? reading.why : undefined,
    own: readOf(plane),
    elsewhere: planes
      .filter((one) => one !== plane)
      .map((one) => {
        const read = readOf(one);
        return [
          one,
          nameOf(one),
          read?.alerts.length,
          read?.alerts.some((alert) => alert.severity === "bad"),
          read?.stopped,
        ];
      }),
    does,
  };
}

/**
 * **Each project's view's own alerts** (felt speed, round 2): the window's alerts, held for each
 * project for as long as what that project's view draws from them is the same.
 *
 * Each project's view is held (`memo`, `PlaneView`), and handed the window's one reading it was
 * drawn again, every project at once, for an alert that moved in any of them. A project's view is
 * handed the object it was handed last until its own alerts, or what its Inbox says of another
 * project, change.
 *
 * Kept as React keeps what the last render held (a state set while rendering, when what it was
 * derived from changed), so the window is drawn once for a new reading, not once and then again.
 */
export function useAlertsOfEach(alerts: WindowAlerts): ReadonlyMap<PlaneId, WindowAlerts> {
  const [held, setHeld] = useState(() => ({ from: alerts, each: alertsOfEach(alerts, undefined) }));
  if (held.from === alerts) return held.each;
  const now = { from: alerts, each: alertsOfEach(alerts, held) };
  setHeld(now);
  return now.each;
}

function alertsOfEach(
  alerts: WindowAlerts,
  was: { from: WindowAlerts; each: ReadonlyMap<PlaneId, WindowAlerts> } | undefined,
): ReadonlyMap<PlaneId, WindowAlerts> {
  return new Map(
    alerts.planes.map((plane) => {
      const held = was?.each.get(plane);
      const same =
        held !== undefined &&
        was !== undefined &&
        dequal(drawnIn(plane, was.from), drawnIn(plane, alerts));
      return [plane, same ? held : alerts];
    }),
  );
}

/** What the alerts' ways out do in the window (NO-6). */
export type InboxAlertsDo = {
  /**
   * Opens Settings at a group (SE-22): a You group, or — with `plane` — that project's; and,
   * with `setting`, focuses that setting of the group (#1289), by the id the Settings builders
   * give it.
   */
  openSettings: (group: string, plane?: PlaneId, setting?: string) => void;
  /** Opens another project by its path, through the window's one way in (the trust gate). */
  openProject: (path: string) => void;
  /** Opens a project's Saving view. */
  openSaving: (plane: PlaneId) => void;
  /** Reads every project's alerts again: after a fix, so a row it cured goes. */
  reread: () => void;
  /** Brings another open project to the front, with its Inbox open. */
  openInboxOf: (plane: PlaneId) => void;
};

/** This project's alerts, or why there are none to list. */
function ThisProject({
  plane,
  reading,
  does,
}: {
  plane: PlaneId;
  reading: AlertsReading;
  does: InboxAlertsDo;
}) {
  const again: [NoticeAction] = [{ label: "Read again", onPress: does.reread }];
  // Still reading: nothing to say yet, and nothing is counted as none (`StatusLine`).
  if (reading.at === "reading") return null;
  if (reading.at === "failed")
    return (
      <Notice cause="alerts-unread" tone="trouble" fixes={again}>
        purlis could not read the alerts: {reading.why}
      </Notice>
    );
  const read = reading.planes.find((one) => one.plane === plane);
  // Opened after the last reading was taken: the next one, which opening it asked for, has it.
  if (read === undefined) return null;
  return (
    <>
      {read.stopped !== null && (
        <Notice cause="alerts-stopped" tone="trouble" fixes={again}>
          purlis stopped looking for alerts here: {read.stopped}. The alerts listed are the ones it
          found before that, and there may be more.
        </Notice>
      )}
      {read.alerts.map((alert) => {
        const way = alert.way;
        // A save's red request (`save-request-red`): the Notice the Saving view draws for it,
        // with the same two answers, so it is seen and answered from here.
        if (way.kind === "save-request")
          return (
            <RequestMerge
              key={`${alert.subject}\n${way.pr}`}
              plane={plane}
              workspace={way.workspace}
              repo={way.repo}
              name={way.name}
              request={way.request}
              pr={way.pr}
              target={way.target}
              merge={way.merge}
              needsSave={way.repo !== null && !way.autosave}
            />
          );
        // A chat's undelivered messages (#3958): read, then put away.
        if (way.kind === "left-messages")
          return (
            <LeftMessagesRow
              key={way.report}
              plane={plane}
              alert={alert}
              report={way.report}
              reread={does.reread}
            />
          );
        // What can run later and appeared in a chat's folders: read, then put away.
        if (way.kind === "arrived-files")
          return (
            <ArrivedFilesRow
              key={way.chat}
              plane={plane}
              alert={alert}
              chat={way.chat}
              reread={does.reread}
            />
          );
        // A file the save holds back, and what the person marked not a secret (#10580).
        if (way.kind === "held-file")
          return (
            <Notice
              key={`${way.kind}:${way.path}`}
              cause={`${HELD_FILE_CAUSE}:${way.path}`}
              tone={alert.severity === "bad" ? "trouble" : "attention"}
              label={way.title}
              since={alert.since}
              link={{ label: "Go to Saving", onPress: () => does.openSaving(plane) }}
            >
              {alert.detail}
            </Notice>
          );
        if (way.kind === "not-a-secret")
          return (
            <NotASecretRow
              key={`${way.kind}:${way.id}`}
              plane={plane}
              id={way.id}
              path={way.path}
              saved={way.saved}
              title={way.title}
              detail={alert.detail}
              since={alert.since}
              reread={does.reread}
              onOpenSaving={() => does.openSaving(plane)}
            />
          );
        // An open resolve (#10581).
        if (way.kind === "open-resolve")
          return (
            <OpenResolveRow
              key={alert.subject}
              files={way.files}
              since={alert.since}
              onOpenSaving={() => does.openSaving(plane)}
            />
          );
        return (
          <ProjectRow
            key={`${alert.subject}\n${alert.detail}`}
            plane={plane}
            alert={{ ...alert, way }}
            does={does}
          />
        );
      })}
    </>
  );
}

/**
 * The words on a fix's button, by its id in the doctor's registry (FX-1): a verb and what it
 * acts on (`docs/ui-copy.md`, #1719), never "Fix" alone. A fix that opens a form says so with
 * its ellipsis.
 */
const FIX_LABELS: Readonly<Partial<Record<DoctorFix, string>>> = {
  "workspace-reinit": "Update workspace layout",
  "git-identity": "Set git identity…",
  "memory-optimize": "Optimize memory indexes",
};

/** A fix this window has no words of its own for yet: still a verb and its object. */
const ANY_FIX = "Apply the doctor's fix";

/**
 * What one row says, inside its Notice: its mark, what it is about and what is wrong, then what
 * the last press answered. Each row draws its own `<Notice>` with its ways out named, never
 * spread, so `Notice.guard.test.ts` reads every one of them.
 */
function Words({
  severity,
  subject,
  detail,
  then,
  said,
}: {
  severity: string;
  subject: string;
  detail: ReactNode;
  then?: string;
  said?: string;
}) {
  return (
    <>
      {severity === "bad" ? (
        <OctagonAlert className="node-icon alert-mark" data-severity="bad" />
      ) : (
        <TriangleAlert className="node-icon alert-mark" data-severity="warn" />
      )}
      <span className="alert-words">
        <span className="alert-subject">{subject}</span>{" "}
        <span className="alert-detail">{detail}</span>
        {then !== undefined && <span className="alert-detail"> — {then}</span>}
        {said !== undefined && <span className="alert-said">{said}</span>}
      </span>
    </>
  );
}

/** The words on the layout fix's button (`workspace-reinit`), as the Inbox's row says them. */
export const LAYOUT_FIX: DoctorFix = "workspace-reinit";
export const LAYOUT_FIX_LABEL = FIX_LABELS[LAYOUT_FIX] ?? ANY_FIX;

/**
 * **What a chat that did not come back left queued, and no running dispatch could keep**
 * (#3958): the sender, how many, and what each said, with Put away once it is read. The words
 * are purlis's around the messages, which the core quotes; nothing else is offered, because
 * the chat they were for is gone or no longer at work.
 */
function LeftMessagesRow({
  plane,
  alert,
  report,
  reread,
}: {
  plane: PlaneId;
  alert: AlertRow;
  report: string;
  reread: () => void;
}) {
  const [said, setSaid] = useState<string>();
  const putAway = () => {
    setSaid(undefined);
    void commands
      .putAwayLeftMessages(plane, report)
      .then((answer) => {
        if (answer.status === "error") setSaid(`purlis could not put it away: ${answer.error}`);
        reread();
      })
      .catch((err: unknown) => setSaid(`purlis could not put it away: ${String(err)}`));
  };
  return (
    <Notice
      cause={`alert:${alert.subject}:${report}`}
      tone={toneOf(alert.severity)}
      fixes={[{ label: "Put away", onPress: putAway }]}
    >
      <Words severity={alert.severity} subject={alert.subject} detail={alert.detail} said={said} />
    </Notice>
  );
}

/** The cause family of a chat's arrived files Notice, listed ahead of the rest (`AHEAD`). */
export const ARRIVED_FILES_CAUSE = "arrived-files";

/**
 * **What can run later and appeared in a chat's folders** (ADR 0067 §5, amended 2026-11-05): the
 * chat, the paths and what they mean, with Put away once it is read. The files are the person's:
 * nothing here changes them.
 */
function ArrivedFilesRow({
  plane,
  alert,
  chat,
  reread,
}: {
  plane: PlaneId;
  alert: AlertRow;
  chat: string;
  reread: () => void;
}) {
  const [said, setSaid] = useState<string>();
  const putAway = () => {
    setSaid(undefined);
    void commands
      .putAwayArrivedFiles(plane, chat)
      .then((answer) => {
        if (answer.status === "error") setSaid(`purlis could not put it away: ${answer.error}`);
        reread();
      })
      .catch((err: unknown) => setSaid(`purlis could not put it away: ${String(err)}`));
  };
  return (
    <Notice
      // Its own family, which the Inbox lists ahead of every other Notice (#5702).
      cause={`${ARRIVED_FILES_CAUSE}:${chat}`}
      tone={toneOf(alert.severity)}
      // Its age is from the look that found what it names, not from when the window drew it.
      since={alert.since}
      fixes={[{ label: "Put away", onPress: putAway }]}
    >
      <Words severity={alert.severity} subject={alert.subject} detail={alert.detail} said={said} />
    </Notice>
  );
}

/** The cause family of a held file's Notice, the kind Notices groups it by. */
export const HELD_FILE_CAUSE = "held-file";

/**
 * **What a Not a secret did** (#10580): the value is everyone's to read now, and the way back,
 * until the person dismisses it. Taking the entry back does not take the value back, and it says
 * so.
 */
function NotASecretRow({
  plane,
  id,
  path,
  saved,
  title,
  detail,
  since,
  reread,
  onOpenSaving,
}: {
  plane: PlaneId;
  id: string;
  path: string;
  /** Whether a commit was seen to hold the value in that file. */
  saved: boolean;
  title: string;
  detail: string;
  since?: number | null;
  reread: () => void;
  onOpenSaving: () => void;
}) {
  const [said, setSaid] = useState<string>();
  const [busy, setBusy] = useState(false);
  const remove = async () => {
    setBusy(true);
    setSaid(undefined);
    try {
      const got = await whileSaving(plane, () => commands.removeNotASecret(plane, id));
      if (got.status === "error") setSaid(got.error);
      else if (got.data.outcome === "refused") setSaid(got.data.lines.join(" "));
      else {
        // The entry is gone, and this row with it: what it came to is said in Saving.
        tellSavingSaid(plane, removedSaid(path, saved, got.data), true);
        onOpenSaving();
      }
    } catch (err: unknown) {
      setSaid(String(err));
    } finally {
      setBusy(false);
      tellSaved();
      reread();
    }
  };
  const dismiss = () => {
    void commands
      .dismissNotASecret(plane, id)
      .then((got) => {
        if (got.status === "error") setSaid(got.error);
        reread();
      })
      .catch((err: unknown) => setSaid(String(err)));
  };
  return (
    <Notice
      cause={`not-a-secret:${id}`}
      label={title}
      since={since}
      fixes={[{ label: "Remove the entry", onPress: () => void remove(), busy }]}
      onDismiss={dismiss}
    >
      {said === undefined ? detail : `${detail} ${said}`}
    </Notice>
  );
}

/** What *Remove the entry* came to, once the entry is gone. */
function removedSaid(path: string, saved: boolean, { outcome, lines }: SecretSettled): string[] {
  // The value is in the history only where a commit was seen to hold it.
  const history = saved
    ? " The value is still in the project's history. purlis holds the file back again the next time it changes."
    : "";
  if (outcome === "removed") return [`Removed the entry for ${path}, and saved that.${history}`];
  if (outcome === "unpushed")
    return [
      `Removed the entry for ${path}, and committed that here. It is not pushed yet.`,
      ...lines,
    ];
  return [`Removed the entry for ${path}.`, ...lines];
}

/** The cause of the Notice about an open resolve, the kind Notices groups it by. */
export const OPEN_RESOLVE_CAUSE = "open-resolve";

/**
 * **An open resolve** (#10581): one entry, however long it stays, with its age from when
 * it was opened. It goes when the resolve is finished or aborted, in the Saving view.
 */
function OpenResolveRow({
  files,
  since,
  onOpenSaving,
}: {
  files: number;
  since?: number | null;
  onOpenSaving: () => void;
}) {
  const long = since != null && openForADay(since, clockNow());
  const one = files === 1;
  const count = one ? "1 file" : `${files} files`;
  const now =
    files === 0 ? "A resolve is open" : `${count} ${one ? "waits" : "wait"} in the resolve folder`;
  const waited =
    files === 0
      ? "A resolve has been open"
      : `${count} ${one ? "has" : "have"} waited in the resolve folder`;
  const says = long ? `${waited} since ${whenSaid(since, new Date(clockNow()))}` : now;
  return (
    <Notice
      cause={OPEN_RESOLVE_CAUSE}
      tone="trouble"
      label={long ? "Resolve still open" : "Resolve open"}
      since={since}
      link={{ label: "Go to Saving", onPress: onOpenSaving }}
    >
      {`${says}, and every save waits with ${files > 1 ? "them" : "it"}. Finish or abort it in Saving.`}
    </Notice>
  );
}

/** A row's Notice look: trouble for what loses work if it is left. */
const toneOf = (severity: string) => (severity === "bad" ? "trouble" : "news");

/** A project's row, with the way out the core gave it. */
function ProjectRow({
  plane,
  alert,
  does,
}: {
  plane: PlaneId;
  /** Any alert but a save's red request, which draws its own Notice (`RequestMerge`). */
  alert: Omit<AlertRow, "way"> & {
    way: Exclude<
      AlertWay,
      | { kind: "save-request" }
      | { kind: "left-messages" }
      | { kind: "arrived-files" }
      | { kind: "open-resolve" }
      | { kind: "held-file" }
      | { kind: "not-a-secret" }
    >;
  };
  does: InboxAlertsDo;
}) {
  const way = alert.way;
  const label = way.kind === "fix" ? (FIX_LABELS[way.id] ?? ANY_FIX) : "";
  // One per project and fix, shared with a workspace chip's card that presses the same fix
  // (`alertFix.ts`, #3930's review).
  const { said, setSaid, busy, setBusy, landed, apply } = useAlertFix(
    plane,
    way.kind === "fix" ? way.id : "",
    label,
    does.reread,
  );
  // **A fix that takes input opens its form here too** (#1301): the row's fix goes through the
  // doctor's own `useFixForm`, so a fix in `FIXES_WITH_A_FORM` is never applied bare (and
  // refused for the input it lacks). Every row asks for it, as hooks must; only a fix row uses it.
  const fixer: Fixer = {
    apply,
    busy,
    identity: async (name, email) => {
      setSaid(undefined);
      setBusy(true);
      const sent = await sendIdentity(plane, name, email);
      setBusy(false);
      if ("refused" in sent) return sent.refused;
      landed(sent.fixed);
      return undefined;
    },
    identityNow: () => identityNowOf(plane),
  };
  const fix = useFixForm(way.kind === "fix" ? way.id : undefined, fixer);
  let action: NoticeAction;
  switch (way.kind) {
    case "settings":
      action = {
        label: "Fix it in Settings",
        onPress: () => does.openSettings(way.group, plane, way.setting ?? undefined),
      };
      break;
    case "open-project":
      action = { label: "Open the outer project", onPress: () => does.openProject(way.path) };
      break;
    case "saving":
      action = { label: "Go to Saving", onPress: () => does.openSaving(plane) };
      break;
    case "fix":
      action = { label, onPress: fix.press, opens: fix.opens };
      break;
  }
  const cause = `alert:${alert.subject}`;
  const tone = toneOf(alert.severity);
  const words = (
    <Words severity={alert.severity} subject={alert.subject} detail={alert.detail} said={said} />
  );
  return way.kind === "fix" ? (
    <Notice cause={cause} tone={tone} fixes={[action]} under={fix.form}>
      {words}
    </Notice>
  ) : (
    <Notice cause={cause} tone={tone} link={action}>
      {words}
    </Notice>
  );
}

/**
 * A file of this machine's that a row can move aside (NO-6, #1289): the theme file, for Use the
 * built-in theme, and the layout file, for Use the default layout. Each asks first, in the row,
 * with what moving it aside does, one claim to a sentence (#1719).
 */
type Aside = {
  /** The press that asks. */
  ask: string;
  /** The answer that moves it. */
  yes: string;
  /** What the question says. */
  question: string;
  move: () => ReturnType<typeof commands.useBuiltInTheme>;
  /** What the window does once it has moved. */
  moved: () => void;
};

const THEME_ASIDE: Aside = {
  ask: "Use the built-in theme…",
  yes: "Use the built-in theme",
  question:
    "Use the built-in theme? purlis moves the theme file aside to theme.aside.json, or to the next free theme.aside-N.json. It never writes over a file. Then it draws what is in force without the file.",
  move: () => commands.useBuiltInTheme(),
  moved: () => {
    usingTheBuiltIn();
    void drawWhatIsInForce();
  },
};

/**
 * **What moving the layout aside loses is said in the question** (D-1289-1): the file keeps more
 * than the arrangement. The text sizes, your editor, how chats are listed, the Notices dismissed
 * in each project and the ones seen once on this machine go aside with it, so a Notice a
 * dismissal was hiding can show again. The window keeps drawing what it has, and its next change
 * writes a new file from it, so the question says that too.
 */
const LAYOUT_ASIDE: Aside = {
  ask: "Use the default layout…",
  yes: "Use the default layout",
  question:
    "Use the default layout? purlis moves the layout file aside to layout.aside.json, or to the next free layout.aside-N.json. It never writes over a file. The file keeps more than the arrangement: the text sizes, your editor, how chats are listed, the Notices you dismissed and the ones seen once on this machine. All of it goes aside with the file, so a Notice you dismissed can show again. The window keeps what it draws now. The next change you make writes a new file. With no change, the next launch starts from the defaults.",
  move: () => commands.useDefaultLayout(),
  moved: usingTheDefaultLayout,
};

/**
 * **The offer to move an old single-file theme into a theme folder** (#2323), made once on this
 * machine: Move it, which moves the file into a theme folder of the person's own and chooses
 * that theme as the machine default, so the window draws what it drew; or Dismiss, which keeps
 * the file where it is. Either way it is not offered again.
 */
function ThemeFolderOffer({ alert }: { alert: MachineAlert }) {
  const { seen, see } = useSeenOnThisMachine(THEME_FOLDER_OFFERED);
  const [said, setSaid] = useState<string>();
  if (seen) return null;
  const move = () => {
    void commands
      .themeMoveIntoAFolder()
      .then((answer) => {
        if (answer.status === "error") {
          setSaid(answer.error);
          return;
        }
        see();
        // The window keeps drawing what it drew: the folder holds the same theme, now the
        // machine default.
        sayAboutThisMachine(alert.subject, undefined);
        // Chosen where you had chosen none, so every other window reads your theme again (#10262).
        yourThemeChosen();
        projectThemeChanged();
      })
      .catch((err: unknown) => setSaid(String(err)));
  };
  return (
    <Notice
      cause={`alert:${alert.subject}`}
      tone={toneOf(alert.severity)}
      fixes={[{ label: "Move it into a theme folder", onPress: move }]}
      onDismiss={() => {
        see();
        sayAboutThisMachine(alert.subject, undefined);
      }}
    >
      <Words
        severity={alert.severity}
        subject="theme"
        detail={alert.detail}
        then={alert.remedy}
        said={said}
      />
    </Notice>
  );
}

/**
 * **A theme refused for a project's font file its approval does not hold, reviewed and allowed
 * in place** (#2647). Review and allow asks the core for the project's trust ask as it stands
 * now (`review_plane`) and draws it in the one dialog every approval is given in
 * (`ApprovePlane`, ADR 0035): what changed first, then what it contributes, its font files
 * grouped by theme folder. It is offered only when what the project asks for again is font
 * files alone (D-2647-10); the core refuses the review otherwise. The yes is `approve_plane`, the one path an approval takes, with
 * what the dialog showed; the core refuses it if the project changed in between. Then the theme
 * is drawn again, and the Notice goes once it draws. A no answers nothing, and the theme stays
 * refused.
 *
 * Both presses are the person's own: the two commands are the window's alone (`WINDOW_ONLY`).
 */
function RefusedThemeReview({ alert, plane }: { alert: MachineAlert; plane: PlaneId }) {
  const [asking, setAsking] = useState<FontReview>();
  const [said, setSaid] = useState<string>();
  const failed = (err: unknown) => setSaid(String(err));
  const review = () => {
    setSaid(undefined);
    void commands
      .reviewPlane(plane)
      .then((answer) => {
        if (answer.status === "error") {
          setSaid(answer.error);
          return;
        }
        // The approval already holds what the project contributes: drawn again, it says what
        // is still in the way, if anything is.
        if (answer.data === null) {
          void drawWhatIsInForce();
          return;
        }
        setAsking(answer.data);
      })
      .catch(failed);
  };
  const allow = (ask: FontReview["ask"]) => {
    setAsking(undefined);
    void commands
      .approvePlane(ask.path, ask.contributes)
      .then((answer) => {
        // Verbatim: "it changed while you were reading it" names the project, and the next
        // press asks about what is there now.
        if (answer.status === "error") {
          setSaid(answer.error);
          return;
        }
        void drawWhatIsInForce();
      })
      .catch(failed);
  };
  return (
    <>
      <Notice
        cause={`alert:${alert.subject}`}
        tone={toneOf(alert.severity)}
        fixes={[{ label: "Review and allow", onPress: review }]}
      >
        <Words
          severity={alert.severity}
          subject={alert.subject}
          detail={alert.detail}
          then={alert.remedy}
          said={said}
        />
      </Notice>
      {asking !== undefined && (
        <ApprovePlane
          ask={asking.ask}
          fonts={asking.themes}
          yes="Allow these fonts"
          onApprove={allow}
          onCancel={() => setAsking(undefined)}
        />
      )}
    </>
  );
}

/**
 * A row about this machine: what a project has on, read again (#4871), its Settings group, a file
 * it can move aside (which asks first, in the row), or — with none — Dismiss, which takes it back for this launch. A layout row that
 * can move its file aside keeps its Dismiss too (D-1289-2): a machine row's Dismiss lasts one
 * launch, since the layout file is where dismissals are kept, and a broken one cannot hold its
 * own.
 */
function MachineRow({
  alert,
  onOpenSettings,
}: {
  alert: MachineAlert;
  onOpenSettings: (group: string) => void;
}) {
  const [asking, setAsking] = useState(false);
  const [said, setSaid] = useState<string>();
  const aside = alert.builtIn ? THEME_ASIDE : alert.defaultLayout ? LAYOUT_ASIDE : undefined;
  const moveAside = (aside: Aside) => {
    setAsking(false);
    void aside
      .move()
      .then((answer) => {
        if (answer.status === "error") {
          setSaid(answer.error);
          return;
        }
        aside.moved();
      })
      .catch((err: unknown) => setSaid(String(err)));
  };
  const cause = `alert:${alert.subject}`;
  const tone = toneOf(alert.severity);
  const shown = { severity: alert.severity, subject: alert.subject, said };
  const words = <Words {...shown} detail={alert.detail} then={alert.remedy} />;
  const settings = alert.settings;
  const dismiss = () => sayAboutThisMachine(alert.subject, undefined);
  if (asking && aside !== undefined)
    return (
      <Notice
        cause={cause}
        tone={tone}
        // The way out first, the act last (#1719), as every question in the window.
        fixes={[
          { label: "Keep it", onPress: () => setAsking(false) },
          { label: aside.yes, onPress: () => moveAside(aside) },
        ]}
      >
        <Words {...shown} detail={aside.question} />
      </Notice>
    );
  const readAgain = alert.readAgain;
  // What a project has on, read again on a press (#4871): one question a press, and the row
  // stays, with the new reason, until one is answered.
  if (readAgain !== undefined)
    return (
      <Notice
        cause={cause}
        tone={tone}
        fixes={[{ label: "Read again", onPress: () => extensionsChanged(readAgain) }]}
      >
        {words}
      </Notice>
    );
  if (settings !== undefined)
    return (
      <Notice
        cause={cause}
        tone={tone}
        link={{ label: "Fix it in Settings", onPress: () => onOpenSettings(settings) }}
      >
        {words}
      </Notice>
    );
  if (aside !== undefined) {
    const ask: [NoticeAction] = [
      {
        label: aside.ask,
        onPress: () => {
          setSaid(undefined);
          setAsking(true);
        },
      },
    ];
    return aside === LAYOUT_ASIDE ? (
      <Notice cause={cause} tone={tone} fixes={ask} onDismiss={dismiss}>
        {words}
      </Notice>
    ) : (
      <Notice cause={cause} tone={tone} fixes={ask}>
        {words}
      </Notice>
    );
  }
  return (
    <Notice cause={cause} tone={tone} onDismiss={dismiss}>
      {words}
    </Notice>
  );
}
