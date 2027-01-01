// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A skill's page in the Skill studio** (#3682, spec #3679, the amendment's S3, the skill page
 * prototype's variant A): what opens beside the Library's list when a skill is chosen there, or
 * alone with a way back where the tab is narrow. It is the skill's one place: the skill's own
 * view tab is retired.
 *
 * - **The header**: the skill's name, its skill level and its state, what it does, and its
 *   actions: Use in this chat, Edit and Grade, then a "…" menu of Rename, Move to another level,
 *   Deprecate, Archive, Improve from runs, Publish to a source, Export, Open the file, Open in
 *   Finder (the skill's folder, #5183) and Delete. A built-in skill's page says it can't be
 *   edited, moved or turned off, and offers only what it can do.
 * - **The banner**: where the skill isn't plainly on (off, left out, a change to review, an update
 *   waiting, hidden by the router, a clash, deprecated or archived), why in one sentence, and the
 *   one fix.
 * - **Its tabs**, each with its count where it has one: Overview (who gets it, where it lives,
 *   who looks after it, its grade, its runs, and how each chat program takes it), Text (its
 *   `SKILL.md` as it is now), Files (its whole folder as a file tree beside the light editor's
 *   preview, #5183: `SkillFiles.tsx`), History (each version with its diff and a revert, and a change
 *   waiting for review), Grades and Runs.
 *
 * What a change asks of the person (Edit, Rename, Move, Delete) is the studio's, handed in as
 * `doing` and drawn where it belongs: an editor in the Text tab, the rest under the header. Each
 * read is in place: one that fails says so where its data would be, with Try again, and leaves
 * the rest of the page as it is.
 */
import { useContext, useId, useState, type ReactNode } from "react";
import { Ellipsis } from "lucide-react";
import {
  commands,
  SKILL_RUNS_PANEL,
  type SkillChanged,
  type SkillCopy,
  type SkillDetails,
  type SkillDraft,
  type SkillLevel,
  type SkillLifecycle,
  type SkillPanel,
  type Studio,
  type StudioClone,
  type StudioSkill,
} from "./bindings";
import { counted } from "./dispatches";
import { cloneChosen, placeTitle, type InAPlace } from "./studioPlace";
import { Notice, type NoticeAction } from "./Notice";
import { Badge, type BadgeVariant } from "./ui/badge/Badge";
import { Button, IconButton } from "./ui/button/Button";
import { Fact, Facts } from "./ui/card/Facts";
import { Dialog } from "./ui/dialog/Dialog";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { TextField } from "./ui/field/Field";
import { Menu, MenuItem, MenuSeparator, MenuTrigger, MenuWords } from "./ui/menu/Menu";
import { ViewPageHeader } from "./ui/panel/ViewFrame";
import { PageTabs, type PageTab } from "./ui/tabs/PageTabs";
import { SkillCompatBadges } from "./SkillCompatBadges";
import { MAKE_MY_OWN_COPY } from "./SkillCopy";
import {
  SkillHistory,
  SkillUses,
  gradeSaid,
  lifecycleSaid,
  runsSaid,
  UNREAD,
} from "./SkillDetails";
import {
  GradesTab,
  OUTCOME_EVALS_FILE,
  TRIGGER_TESTS_FILE,
  type GradingGo,
  type TestsFile,
} from "./SkillGrades";
import { askSkillChat } from "./skillDraftAsks";
import { SkillPinSwitch, SkillPinnedBy } from "./SkillPins";
import { GrantPicker } from "./SkillLevelPickers";
import {
  NotRead,
  ReadingRows,
  SkillPanelSection,
  SkillTotals,
  keyOf,
  runsOf,
  useRead,
  type Read,
} from "./SkillPanels";
import { ownerShown } from "./SkillStudioHarnesses";
import { chatPlace, levelOf, sameLevel, whoseOf } from "./skillChanges";
import { StudioChatLines, StudioChatsStarted } from "./studioChats";
import {
  ChatToUseHere,
  SKILL_PAGE_TAB_NAMES,
  pinnerOf,
  scopeChat,
  skillRowId,
  whoseChats,
  type SkillPageTab,
  type StudioPage,
  type StudioScope,
} from "./skillStudio";
import { PINNABLE, turnOf } from "./skillsListing";
import { useOpenUseSkill } from "./UseSkill";
import { pieceFileTitle, pieceFileView } from "./pieceViews";
import { skillFileOf } from "./skillFile";
import type { ViewRef } from "./tabs";
import { FILE_MANAGER, type Offer } from "./actions";
import { SkillFiles } from "./SkillFiles";

/** One change's answer, as the core's commands give it. */
export type Answer = { status: "ok"; data: SkillChanged } | { status: "error"; error: string };

/** What the studio says after a change: a refusal, or what the change left to say. */
export type Said = {
  tone: "news" | "trouble";
  label: string;
  text: string;
  /** Bring it back, after a delete: the deleted skill's id. */
  restore?: string;
  /** Undo, after a change that can be undone (a rename, a move; #3685): what it runs. */
  undo?: () => void;
};

/** **Runs one change and says what came of it**: the studio's, so its notice and its reads are
 *  one for every page. */
export type Change = (
  label: string,
  run: () => Promise<Answer>,
  /** What is said once it is done, given the core's notes on it. */
  then?: (notes: readonly string[]) => Promise<Said | undefined>,
  /** Where a refusal is said instead of the notice: a dialog still open (#3685). */
  refusedIn?: (why: string) => void,
  /** Settles once it is done, so that the button pressed says it works (#10789). */
) => Promise<void>;

/** What a change answers, made one: a command that answers nothing beyond being done. */
export function changed(answer: { status: "ok" } | { status: "error"; error: string }): Answer {
  return answer.status === "ok" ? { status: "ok", data: { notes: [] } } : answer;
}

// --- What the page says of a skill -------------------------------------------------------------

/**
 * **A row's one mark** (S2): what most needs saying of a skill, or nothing for a skill a chat
 * simply gets. Off where the workspace turned it off, left out where a chat does not get it,
 * hidden where a router left it off a chat's list, pinned where a pin keeps it on that list.
 */
export function markOf(skill: StudioSkill): { said: string; variant: BadgeVariant } | undefined {
  if (skill.turned_off) return { said: "Off", variant: "waiting" };
  if (!skill.on) return { said: "Left out", variant: "waiting" };
  if (skill.hidden.length > 0) return { said: "Hidden by the router", variant: "neutral" };
  if (skill.pinned) return { said: "Pinned", variant: "accent" };
  return undefined;
}

/** What the page's one fix does, as the banner offers it. */
export type Fix =
  | { kind: "turn"; label: string; on: boolean; refused: string }
  | { kind: "accept"; folder: string }
  | { kind: "pin" }
  | { kind: "go"; label: string; page: StudioPage; item?: string }
  | { kind: "rename" }
  | { kind: "lifecycle"; label: string; to: SkillLifecycle };

/** **Why a skill isn't plainly on**, in one sentence, its tone and its one fix. */
export type Banner = {
  /** What it is about, stably: what a test names it by. */
  cause: string;
  tone: "news" | "attention";
  text: string;
  /** A second sentence: a grant that does not reach the chats shown, where it is that. */
  more?: { text: string; testid: string };
  fix?: Fix;
};

/** What the page knows beyond the studio's answer that a banner may say. */
export type Beyond = {
  /** The copy's state at its level, once read. */
  copy?: SkillCopy;
  /** A change a chat made to it, waiting for the person's review. */
  review?: SkillDraft;
  /** A newer version of it at its source, by its short commit. */
  update?: string;
  /** **The clone the chat previewed starts in** (#4227), where one is chosen, and whether a chat
   *  at the workspace's root lists the skill: its hidden banner says where, and why. */
  place?: { clone: StudioClone; listedAtRoot: boolean };
};

/**
 * **The banner of a skill's page** (S3): why the skill isn't plainly on and its one fix, the most
 * pressing first. Archived, then a change to review, an update waiting, off in the workspace,
 * left out, hidden by the router, a clash with a skill from outside the project, deprecated.
 * Nothing for a skill a chat simply gets, and nothing for a built-in skill, which is always on.
 */
export function bannerOf(
  skill: StudioSkill,
  studio: Pick<Studio, "clashes">,
  scope: StudioScope,
  beyond: Beyond,
): Banner | undefined {
  if (skill.level === "built-in") return undefined;
  const { workspace } = whoseChats(scope);
  const level = levelOf(skill, scope);
  const lifecycle = beyond.copy?.lifecycle;
  if (lifecycle?.state === "archived")
    return {
      cause: "archived",
      tone: "news",
      text: lifecycleSaid(skill.name, lifecycle),
      fix: { kind: "lifecycle", label: "Unarchive", to: { state: "active" } },
    };
  if (beyond.review !== undefined)
    return {
      cause: "review",
      tone: "attention",
      text: `A chat changed ${skill.name}. Chats keep the version you accepted until you review this change.`,
      fix: { kind: "go", label: "Review the change", page: "drafts", item: beyond.review.id },
    };
  if (beyond.update !== undefined)
    return {
      cause: "update",
      tone: "attention",
      text: `Its source has a newer version (${beyond.update}). Nothing changes until you accept it.`,
      fix: { kind: "go", label: "Review the update", page: "sources" },
    };
  if (skill.turned_off) {
    const turn = turnOf(skill, workspace ?? undefined);
    return {
      cause: "off",
      tone: "news",
      text: `It is off in ${workspace ?? "this workspace"}, so ${lowerFirst(scopeChat(scope))} doesn't get it.`,
      ...("label" in turn ? { fix: { kind: "turn" as const, ...turn } } : {}),
    };
  }
  if (!skill.on) {
    const more =
      skill.not_granted === null
        ? undefined
        : { text: skill.not_granted, testid: `not-granted-${skill.name}` };
    return {
      cause: "left-out",
      tone: "news",
      text: `Left out: ${skill.left_out ?? "no chat here gets it"}.`,
      ...(more === undefined ? {} : { more }),
      ...(skill.accept === null ? {} : { fix: { kind: "accept" as const, folder: skill.accept } }),
    };
  }
  const pinner = pinnerOf(scope);
  if (skill.hidden.length > 0 && !skill.pinned) {
    const on = skill.hidden.map((one) => one.title).join(", ");
    const place = beyond.place;
    const where = place === undefined ? "" : ` for a chat started in ${place.clone.clone}`;
    // Listed at the root, it is the clone's repo skills that push it out (#4227).
    const why =
      place?.listedAtRoot === true
        ? ` A chat at the workspace's root lists it: ${place.clone.clone}'s ${counted(place.clone.repo_skills, "repo skill pushes", "repo skills push")} it out.`
        : "";
    return {
      cause: "hidden",
      tone: "news",
      text: `Hidden by the router on ${on}${where}: ${skill.hidden[0].hidden.said}. The chat can still load it.${why}`,
      ...(pinner !== null && PINNABLE.has(skill.level) ? { fix: { kind: "pin" as const } } : {}),
    };
  }
  const clash = studio.clashes.find(
    (one) => one.name === skill.name && one.level === skill.level && one.local === skill.local,
  );
  if (clash !== undefined)
    return {
      cause: "clash",
      tone: "news",
      text: `Also: ${clash.said}.`,
      ...(level === null ? {} : { fix: { kind: "rename" as const } }),
    };
  if (lifecycle?.state === "deprecated")
    return {
      cause: "deprecated",
      tone: "news",
      text: lifecycleSaid(skill.name, lifecycle),
      fix: { kind: "lifecycle", label: "Undo deprecation", to: { state: "active" } },
    };
  return undefined;
}

/** **Who gets a skill**, as its Overview says it in one line. */
export function whoGetsIt(skill: StudioSkill, scope: StudioScope): string {
  if (!skill.on) return `Left out: ${skill.left_out ?? ""}`;
  if (skill.unchecked !== null) return skill.unchecked;
  const chat = lowerFirst(scopeChat(scope));
  if (skill.hidden.length > 0)
    return `On, ${skill.hidden[0].hidden.said} (on ${skill.hidden.map((one) => one.title).join(", ")}): ${chat} can still load it.`;
  if (skill.pinned) return `On, pinned: ${chat} gets it, and no router hides it.`;
  return `On: ${chat} gets it.`;
}

export { skillFileOf };

/**
 * **The row of each name that carries its Pin switch** (SK-15d): of its rows at one of the
 * project's levels, the copy a chat gets, or else the first, where a pin of it may still be
 * written.
 */
export function pinRowsOf(skills: readonly StudioSkill[]): Map<string, StudioSkill> {
  const rows = new Map<string, StudioSkill>();
  for (const skill of skills) {
    if (!PINNABLE.has(skill.level)) continue;
    const was = rows.get(skill.name);
    if (was === undefined || (!was.on && skill.on)) rows.set(skill.name, skill);
  }
  return rows;
}

/** `read` where its data has the shape `fits` checks, else as if it were still being read. */
function shaped<T>(read: Read<T>, fits: (data: T) => boolean): Read<T> {
  return read.data === undefined || read.data === null || fits(read.data)
    ? read
    : { ...read, data: undefined };
}

/** **Why a skill can't be changed from this page**, where it can't: whose it is, or where it is
 *  changed instead. */
export function cannotChangeSaid(skill: StudioSkill): string {
  switch (skill.level) {
    case "built-in":
      return "Built-in skills can't be changed.";
    case "workspace":
      return "It is a workspace's skill: open the studio on that workspace's chats to change it.";
    case "persona":
      return "It is a persona's skill: open the studio on that persona's chats to change it.";
    default: {
      const owner = skill.owner ?? null;
      if (owner?.kind === "you")
        return "It is in your own skills folder, which purlis never changes.";
      const whose = ownerShown(owner);
      return whose === ""
        ? "It is not one of the project's skills, so purlis never changes it."
        : `It belongs to ${whose.charAt(0).toLowerCase()}${whose.slice(1)}, which purlis never changes.`;
    }
  }
}

/** The copy of the skill at `level`, of the copies its details hold. */
function copyAt(copies: readonly SkillCopy[], level: SkillLevel | null): SkillCopy | undefined {
  return level === null ? undefined : copies.find((one) => sameLevel(one.level, level));
}

/** `text` with its first letter lower-cased, to go inside a sentence. */
export function lowerFirst(text: string): string {
  return text.charAt(0).toLowerCase() + text.slice(1);
}

// --- The page -----------------------------------------------------------------------------------

/** A change on the skill that the studio draws for it: the editor, or Rename, Move or Delete. */
export type SkillDoing = { what: "edit" | "rename" | "move" | "delete"; drawn: ReactNode };

/**
 * **A skill's page** (#3682): see the module. The studio holds where it is (`tab`, the run marked
 * on Runs) and the change in progress (`doing`); the page reads what only it shows.
 */
export function SkillPage({
  plane,
  studio,
  skill,
  scope,
  drafts,
  tab,
  run,
  busy,
  changed: given,
  change,
  doing,
  unsaved = false,
  onTab,
  onGo,
  onEdit,
  onStopEditing,
  onRename,
  onMove,
  onDelete,
  onPublish,
  onExport,
  onPersona,
  onCopy,
  offerFor,
  onPress,
  onOpenView,
  onGrading,
  inPlaces = [],
}: {
  plane: string;
  studio: Studio;
  skill: StudioSkill;
  scope: StudioScope;
  /** **Whether it is listed or hidden in each place a chat can start** (#4227): at the
   *  workspace's root, then in each clone that holds repo skills. Empty where there is none. */
  inPlaces?: readonly InAPlace[];
  /** The chats' drafts: one that changes this skill waits for review. */
  drafts: readonly SkillDraft[];
  tab: SkillPageTab;
  /** The run its Runs mark, from a run's chip. */
  run?: string;
  busy: boolean;
  /** Bumped when the project's skills change: what the page reads is read again. */
  changed: number;
  change: Change;
  /** The change in progress on this skill, as the studio draws it. */
  doing?: SkillDoing;
  /** Whether the editor holds text not saved yet (#3683): the header marks it. */
  unsaved?: boolean;
  onTab: (tab: SkillPageTab) => void;
  /** Goes to another page of the studio, on the same chats, at `item` in its list (a draft):
   *  a fix's way to it. */
  onGo: (page: StudioPage, item?: string) => void;
  onEdit: (level: SkillLevel) => void;
  /** Stop editing (#3683): the editor closes, after asking where its text is unsaved. */
  onStopEditing?: () => void;
  onRename: (level: SkillLevel) => void;
  onMove: (level: SkillLevel) => void;
  onDelete: (level: SkillLevel) => void;
  onPublish: (level: SkillLevel) => void;
  onExport: (level: SkillLevel) => void;
  onPersona: (who: string, written: string, how: "add" | "remove") => Promise<void>;
  /** Make my own copy, of a built-in skill (#3686): the studio's dialog. */
  onCopy?: () => void;
  /** The catalogue, for the ways out its Runs offer (a new chat where it has none). */
  offerFor?: (id: string) => Offer | undefined;
  onPress?: (offer: Offer) => void;
  /** Opens a tab: the skill's file. */
  onOpenView?: (view: ViewRef, title: string) => void;
  /** Goes to a grading page under the skill (S6): its plan, a grade running, a scorecard. */
  onGrading?: GradingGo;
}) {
  const [again, setAgain] = useState(0);
  const [graded, setGraded] = useState(0);
  const [asked, setAsked] = useState<"deprecate" | "archive" | "owners">();
  const [dismissed, setDismissed] = useState<string>();
  const level = levelOf(skill, scope);
  const { workspace } = whoseChats(scope);
  const builtIn = skill.level === "built-in";
  const name = skill.name;
  const reread = [plane, name, given, again, graded];
  // Each answer is taken only in its own shape: a core that answers another leaves it unread.
  const details = shaped(
    useRead(() => commands.skillDetails(plane, name), reread),
    (data) => Array.isArray(data.copies),
  );
  const stats = shaped(
    useRead(() => commands.skillStats(plane, name), reread),
    (data) => Array.isArray(data.by_harness),
  );
  const panels = shaped(
    useRead(() => commands.skillPanels(plane, name), reread),
    Array.isArray,
  );
  // An installed skill alone has a source to ask for a newer version.
  const installed = level !== null && skill.folder === "";
  const updates = useRead(
    () =>
      installed
        ? commands.skillUpdates(plane)
        : Promise.resolve({ status: "ok" as const, data: null }),
    // Once a page: asking a source is a network call, never made on every change on disk.
    [plane, name, installed],
  );
  const copy = copyAt(details.data?.copies ?? [], level);
  const review =
    level === null
      ? undefined
      : drafts.find((one) => !one.new && one.name === name && sameLevel(one.level, level));
  const offer =
    level === null
      ? undefined
      : (Array.isArray(updates.data?.offers) ? (updates.data?.offers ?? []) : []).find(
          (one) => one.name === name && sameLevel(one.level, level),
        );
  const placeChosen = cloneChosen(studio, scope.where);
  const banner = bannerOf(skill, studio, scope, {
    ...(placeChosen === undefined
      ? {}
      : {
          place: {
            clone: placeChosen,
            listedAtRoot: inPlaces.some((one) => one.clone === undefined && one.listed),
          },
        }),
    ...(copy === undefined ? {} : { copy }),
    ...(review === undefined ? {} : { review }),
    ...(offer === undefined ? {} : { update: offer.newer.short }),
  });
  const runs = stats.data === undefined ? undefined : runsOf(stats.data);
  const versions = copy?.versions.length;

  const lifecycle = (to: SkillLifecycle, label: string) => {
    if (level !== null) change(label, () => commands.skillLifecycle(plane, level, name, to));
  };
  const pinner = pinnerOf(scope);
  const pin = (to: boolean) => {
    if (pinner !== null)
      change(to ? "The skill was not pinned" : "The skill was not unpinned", () =>
        commands.skillPin(plane, pinner, name, to),
      );
  };
  const press = (fix: Fix): NoticeAction => {
    switch (fix.kind) {
      case "turn":
        return {
          label: fix.label,
          busy,
          onPress: () => {
            if (workspace !== null)
              change(fix.refused, () => commands.skillTurn(plane, workspace, name, fix.on));
          },
        };
      case "accept":
        return {
          label: "Accept its folder",
          busy,
          onPress: () =>
            change("The folder was not accepted", () =>
              commands.skillLevelAccept(plane, fix.folder),
            ),
        };
      case "pin":
        return {
          label: `Pin it to ${scope.name}`,
          busy,
          onPress: () => pin(true),
        };
      case "go":
        return { label: fix.label, onPress: () => onGo(fix.page, fix.item) };
      case "rename":
        return {
          label: "Rename the project's copy",
          busy,
          onPress: () => level !== null && onRename(level),
        };
      case "lifecycle":
        return {
          label: fix.label,
          busy,
          onPress: () => lifecycle(fix.to, "The skill's state was not changed"),
        };
    }
  };

  const stateMark = markOf(skill);
  const stateBadge =
    stateMark === undefined ? undefined : (
      <Badge variant={stateMark.variant}>{stateMark.said}</Badge>
    );
  const chat = useContext(ChatToUseHere);
  const openUseSkill = useOpenUseSkill();
  const useReason = !skill.on
    ? `${name} is left out of these chats, so a chat can't use it.`
    : chat === undefined
      ? "No chat is open to use it in."
      : undefined;
  const editing = doing?.what === "edit";
  // Its state: the menu offers the way back from it, whatever the banner says first.
  const state = copy?.lifecycle.state;
  const deprecateSaid = state === "deprecated" ? "Undo deprecation" : "Deprecate…";
  const archiveSaid = state === "archived" ? "Unarchive" : "Archive…";
  const file = skillFileOf(skill);
  // Its checks' files: Write them yourself and Edit these checks open them (#3925).
  const tests = skillFileOf(skill, TRIGGER_TESTS_FILE);
  const evals = skillFileOf(skill, OUTCOME_EVALS_FILE);
  const cannotChange = cannotChangeSaid(skill);
  // A file of the skill's, opened in its own view, or why it can't be here.
  const opened = (one: ReturnType<typeof skillFileOf>): TestsFile =>
    "reason" in one
      ? one
      : onOpenView === undefined
        ? { reason: "This window can't open the skill's files." }
        : {
            open: () =>
              onOpenView(pieceFileView(one.place, one.path), pieceFileTitle(one.place, one.path)),
          };

  const actions = (
    <>
      <Button
        // The suggested action only while it can be taken: a disabled fill reads as none.
        variant={useReason === undefined ? "primary" : "secondary"}
        isDisabled={useReason !== undefined}
        tooltip={useReason ?? `Types ${name} into ${chat?.name ?? "the chat"}, and sends nothing.`}
        onPress={() => chat !== undefined && openUseSkill(chat.session, name)}
      >
        Use in this chat
      </Button>
      {/* A built-in skill is never edited or replaced: the person makes their own (S12). */}
      {builtIn && onCopy !== undefined && (
        <Button unavailable={busy} onPress={onCopy}>
          {`${MAKE_MY_OWN_COPY}…`}
        </Button>
      )}
      {level !== null && (
        <>
          {/* Edit turns the Text tab into the editor in place, and Stop editing back (S4). */}
          <Button
            aria-label={editing ? `Stop editing ${name}` : `Edit ${name}`}
            unavailable={busy}
            onPress={() => (editing ? onStopEditing?.() : onEdit(level))}
          >
            {editing ? "Stop editing" : "Edit"}
          </Button>
          <Button
            aria-label={`Grade ${name}`}
            onPress={() =>
              onGrading === undefined ? onTab("grades") : onGrading({ at: "plan" }, "go")
            }
          >
            Grade
          </Button>
        </>
      )}
    </>
  );
  // Open in Finder (#5183): the skill's folder, wherever it is, as the core finds it again.
  const openFolderSaid = `Open in ${FILE_MANAGER}`;
  // An installed skill's folder is its harness's, which purlis does not name (`folder` empty).
  const folderNone = skill.folder === "" ? skillFileOf(skill) : undefined;
  const openFolder = () => {
    const { workspace, persona } = whoseChats(scope);
    change("The skill's folder was not opened", async () =>
      changed(await commands.skillFolderOpen(plane, workspace, persona, skill.folder)),
    );
  };
  const moreMenu = (
    <MenuTrigger>
      <IconButton
        variant="ghost"
        icon={<Ellipsis aria-hidden="true" />}
        aria-label={`More for ${name}`}
        unavailable={busy}
      />
      <Menu
        align="end"
        aria-label={`More for ${name}`}
        disabledKeys={[
          ...(level === null
            ? ["improve", "rename", "move", "deprecate", "archive", "delete", "publish", "export"]
            : []),
          ...(state === "archived" ? ["deprecate"] : []),
          ...("reason" in file || onOpenView === undefined ? ["file"] : []),
          ...(skill.folder === "" ? ["folder"] : []),
          // Its draft would not land in the skill: the Grades tab holds its chat offers alike.
          ...("reason" in file ? ["improve"] : []),
        ]}
        onAction={(key) => {
          if (key === "folder") openFolder();
          if (key === "file" && "place" in file)
            onOpenView?.(
              pieceFileView(file.place, file.path),
              pieceFileTitle(file.place, file.path),
            );
          if (level === null) return;
          if (key === "improve") askSkillChat({ plane, kind: "improve", level, name });
          else if (key === "rename") onRename(level);
          else if (key === "move") onMove(level);
          else if (key === "delete") onDelete(level);
          else if (key === "publish") onPublish(level);
          else if (key === "export") onExport(level);
          else if (key === "deprecate") {
            if (state === "deprecated")
              lifecycle({ state: "active" }, "The skill's state was not changed");
            else setAsked("deprecate");
          } else if (key === "archive") {
            if (state === "archived")
              lifecycle({ state: "active" }, "The skill's state was not changed");
            else setAsked("archive");
          }
        }}
      >
        <MenuItem id="rename" textValue="Rename…">
          <MenuWords said="Rename…" under={level === null ? cannotChange : undefined} />
        </MenuItem>
        <MenuItem id="move" textValue="Move to another level…">
          <MenuWords
            said="Move to another level…"
            under={level === null ? cannotChange : undefined}
          />
        </MenuItem>
        <MenuItem id="deprecate" textValue={deprecateSaid}>
          <MenuWords
            said={deprecateSaid}
            under={
              level === null
                ? cannotChange
                : state === "archived"
                  ? "It is archived: unarchive it first."
                  : undefined
            }
          />
        </MenuItem>
        <MenuItem id="archive" textValue={archiveSaid}>
          <MenuWords said={archiveSaid} under={level === null ? cannotChange : undefined} />
        </MenuItem>
        <MenuItem id="improve" textValue="Improve from runs…">
          <MenuWords
            said="Improve from runs…"
            under={
              level === null
                ? cannotChange
                : "reason" in file
                  ? file.reason
                  : `A chat ${chatPlace(level, plane)} reads its runs and grades and drafts an edit for you to accept.`
            }
          />
        </MenuItem>
        <MenuSeparator />
        <MenuItem id="publish" textValue="Publish to a source…">
          <MenuWords
            said="Publish to a source…"
            under={level === null ? cannotChange : undefined}
          />
        </MenuItem>
        <MenuItem id="export" textValue="Export…">
          <MenuWords said="Export…" under={level === null ? cannotChange : undefined} />
        </MenuItem>
        <MenuSeparator />
        <MenuItem id="file" textValue="Open the file">
          <MenuWords said="Open the file" under={"reason" in file ? file.reason : undefined} />
        </MenuItem>
        <MenuItem id="folder" textValue={openFolderSaid}>
          <MenuWords
            said={openFolderSaid}
            under={
              folderNone !== undefined && "reason" in folderNone ? folderNone.reason : undefined
            }
          />
        </MenuItem>
        <MenuItem id="delete" textValue="Delete…" variant="danger">
          <MenuWords said="Delete…" under={level === null ? cannotChange : undefined} />
        </MenuItem>
      </Menu>
    </MenuTrigger>
  );

  const tabs: PageTab[] = [
    { id: "overview", label: SKILL_PAGE_TAB_NAMES.overview },
    { id: "text", label: SKILL_PAGE_TAB_NAMES.text },
    { id: "files", label: SKILL_PAGE_TAB_NAMES.files },
    {
      id: "history",
      label: SKILL_PAGE_TAB_NAMES.history,
      ...(versions === undefined
        ? {}
        : { count: versions, countSaid: counted(versions, "version", "versions") }),
    },
    { id: "grades", label: SKILL_PAGE_TAB_NAMES.grades },
    {
      id: "runs",
      label: SKILL_PAGE_TAB_NAMES.runs,
      ...(runs === undefined ? {} : { count: runs, countSaid: counted(runs, "run", "runs") }),
    },
  ];

  const tryAgain = () => setAgain((n) => n + 1);
  const panel = (id: string): ReactNode => {
    switch (id as SkillPageTab) {
      case "overview":
        return (
          <Overview
            plane={plane}
            studio={studio}
            skill={skill}
            scope={scope}
            level={level}
            busy={busy}
            change={change}
            details={details}
            copy={copy}
            runs={runs}
            panels={panels.data}
            onPersona={onPersona}
            onPin={pin}
            onOwners={() => setAsked("owners")}
            onAgain={tryAgain}
            inPlaces={inPlaces}
          />
        );
      case "text":
        return editing ? doing.drawn : <SkillText plane={plane} skill={skill} level={level} />;
      case "files":
        return (
          <SkillFiles
            plane={plane}
            skill={skill}
            scope={scope}
            level={level}
            changed={given}
            readOnly={level === null ? `Read only: ${lowerFirst(cannotChange)}` : undefined}
            onEditText={() => {
              if (level === null) return;
              onTab("text");
              onEdit(level);
            }}
            onOpenView={onOpenView}
          />
        );
      case "history":
        if (details.refused !== undefined)
          return (
            <NotRead
              what={`the history of ${name}`}
              why={details.refused}
              onAgain={tryAgain}
              testid="skill-page-not-read"
            />
          );
        if (details.data === undefined)
          return <ReadingRows what={`the history of ${name}`} testid="skill-page-reading" />;
        if (copy === undefined)
          return (
            <EmptyState
              variant="panel"
              headline={`purlis keeps no history of ${name}`}
              body={
                builtIn
                  ? "Built-in skills change with purlis itself: its release notes say what changed."
                  : "Only the project's own skills have a history: each saved change is a version."
              }
              testid="skill-history-none"
            />
          );
        return (
          <SkillHistory
            plane={plane}
            name={name}
            copy={copy}
            busy={busy}
            waiting={
              review !== undefined && (
                <Notice
                  cause={`skill-review:${name}`}
                  tone="attention"
                  label="A change waits for your review"
                  fixes={[{ label: "Review the change", onPress: () => onGo("drafts", review.id) }]}
                >
                  <span data-testid="skill-history-review">
                    {review.chat === null
                      ? `A chat changed ${name}, and the change is not accepted yet.`
                      : `Chat ${review.chat} changed ${name}, and the change is not accepted yet.`}
                  </span>
                </Notice>
              )
            }
            onRevert={async (commit) => {
              if (level !== null)
                await change("The skill was not reverted", () =>
                  commands.skillRevert(plane, level, name, commit),
                );
            }}
          />
        );
      case "grades":
        return (
          <div className="skill-page-panel">
            {level === null ? (
              <EmptyState
                variant="panel"
                headline={`${name} isn't graded here`}
                body={
                  builtIn
                    ? "Built-in skills are graded by purlis's own tests."
                    : "Only the project's own skills are graded in the studio."
                }
                testid="skill-grades-none"
              />
            ) : (
              <GradesTab
                plane={plane}
                name={name}
                level={level}
                changed={given}
                onGrading={onGrading ?? (() => undefined)}
                onGraded={() => setGraded((n) => n + 1)}
                testsFile={opened(tests)}
                evalsFile={opened(evals)}
                draft={review}
              />
            )}
          </div>
        );
      case "runs":
        return (
          <div className="skill-page-panel">
            {level !== null && (
              <StudioChatsStarted plane={plane} name={name} level={level} drafts={drafts} />
            )}
            <SkillTotals name={name} stats={stats.data} refused={stats.refused} builtIn={builtIn} />
            {panels.refused !== undefined ? (
              <NotRead
                what={`the runs of ${name}`}
                why={panels.refused}
                onAgain={tryAgain}
                testid="skill-page-not-read"
              />
            ) : panels.data === undefined ? (
              <ReadingRows what={`the runs of ${name}`} testid="skill-page-reading" />
            ) : (
              panels.data
                .filter((one) => one.key.kind === SKILL_RUNS_PANEL)
                .map((one) => (
                  <SkillPanelSection
                    key={keyOf(one.key)}
                    panel={one}
                    name={name}
                    current={run}
                    offerFor={offerFor}
                    onPress={onPress}
                  />
                ))
            )}
          </div>
        );
    }
  };

  return (
    <div
      className="skill-studio-item skill-page"
      data-testid="skill-studio-skill"
      data-row={skillRowId(skill)}
    >
      <ViewPageHeader
        name={name}
        tag={<Badge>{skill.label}</Badge>}
        mark={
          editing && unsaved ? (
            <>
              {stateBadge}
              <Badge variant="waiting" data-testid="skill-unsaved">
                Unsaved changes
              </Badge>
            </>
          ) : (
            stateBadge
          )
        }
        description={skill.description === "" ? undefined : skill.description}
        actions={actions}
        more={moreMenu}
      />
      {builtIn && (
        <p className="honest" data-testid="skill-built-in">
          It ships with purlis, so it can't be edited, moved or turned off.
        </p>
      )}
      {banner !== undefined && dismissed !== banner.cause && (
        <BannerNotice
          banner={banner}
          fix={banner.fix === undefined ? undefined : press(banner.fix)}
          onDismiss={() => setDismissed(banner.cause)}
        />
      )}
      {doing !== undefined && doing.what !== "edit" && (
        <div className="skill-page-doing" data-testid="skill-studio-doing">
          {doing.drawn}
        </div>
      )}
      {/* A chat the studio started for it, while it runs (#5185). */}
      {level !== null && (
        <StudioChatLines plane={plane} name={name} level={level} drafts={drafts} />
      )}
      <PageTabs
        label={`${name}'s sections`}
        tabs={tabs}
        selected={tab}
        onSelect={(id) => onTab(id as SkillPageTab)}
      >
        {panel}
      </PageTabs>
      {asked === "deprecate" && level !== null && (
        <DeprecateDialog
          name={name}
          busy={busy}
          onClose={() => setAsked(undefined)}
          onDeprecate={(replacement) => {
            setAsked(undefined);
            lifecycle({ state: "deprecated", replacement }, "The skill was not deprecated");
          }}
        />
      )}
      {asked === "archive" && level !== null && (
        <Dialog
          onClose={() => setAsked(undefined)}
          title={`Archive ${name}?`}
          titleId="skill-archive"
          description="It stays in the project, with its history, but no chat loads it until you unarchive it."
          main={{
            children: "Archive",
            // Unavailable while another change to the skill works, never disabled: the keyboard
            // stays on it.
            "aria-disabled": busy || undefined,
            "aria-busy": busy,
            onPress: () => {
              if (busy) return;
              setAsked(undefined);
              lifecycle({ state: "archived" }, "The skill was not archived");
            },
          }}
        />
      )}
      {asked === "owners" && level !== null && copy !== undefined && (
        <OwnersDialog
          name={name}
          owners={copy.owners}
          busy={busy}
          onClose={() => setAsked(undefined)}
          onSave={(owners) => {
            setAsked(undefined);
            change("The skill's owners were not changed", () =>
              commands.skillOwners(plane, level, name, owners),
            );
          }}
        />
      )}
    </div>
  );
}

/** **The banner** (S3): why the skill isn't plainly on, and its one fix, or else a way to put
 *  the line away. */
function BannerNotice({
  banner,
  fix,
  onDismiss,
}: {
  banner: Banner;
  fix: NoticeAction | undefined;
  onDismiss: () => void;
}) {
  const sentence = (
    <>
      <span data-testid={`skill-banner-${banner.cause}`}>{banner.text}</span>
      {banner.more !== undefined && (
        <span className="honest" data-testid={banner.more.testid}>
          {` ${banner.more.text}`}
        </span>
      )}
    </>
  );
  const cause = `skill-banner:${banner.cause}`;
  return fix === undefined ? (
    <Notice cause={cause} tone={banner.tone} label={banner.text} onDismiss={onDismiss}>
      {sentence}
    </Notice>
  ) : (
    <Notice cause={cause} tone={banner.tone} label={banner.text} fixes={[fix]}>
      {sentence}
    </Notice>
  );
}

/** **A skill's Overview** (S3): who gets it, where it lives, who looks after it, its grade, its
 *  runs, how each chat program takes it, the skills it names, who pins it, and each panel an
 *  extension adds. */
function Overview({
  plane,
  studio,
  skill,
  scope,
  level,
  busy,
  change,
  details,
  copy,
  runs,
  panels,
  onPersona,
  onPin,
  onOwners,
  onAgain,
  inPlaces,
}: {
  plane: string;
  studio: Studio;
  skill: StudioSkill;
  scope: StudioScope;
  inPlaces: readonly InAPlace[];
  level: SkillLevel | null;
  busy: boolean;
  change: Change;
  details: Read<SkillDetails>;
  copy: SkillCopy | undefined;
  runs: number | undefined;
  panels: readonly SkillPanel[] | undefined;
  onPersona: (who: string, written: string, how: "add" | "remove") => Promise<void>;
  onPin: (to: boolean) => void;
  onOwners: () => void;
  onAgain: () => void;
}) {
  const name = skill.name;
  const { workspace, persona } = whoseChats(scope);
  const pinner = pinnerOf(scope);
  const refusedPins = pinner === null ? null : (studio.pins_refused ?? null);
  // The Pin switch (SK-15d): on the copy of a name a chat could have pinned (one of the
  // project's levels), where the chat gets it or a pin of it is still written.
  const pinned =
    pinner === null || pinRowsOf(studio.skills).get(name) !== skill
      ? null
      : skill.pinned_by.some((by) => by.at === pinner.at && by.name === pinner.name);
  const pinShown = pinner !== null && pinned !== null && (skill.on || pinned);
  const turn = workspace === null ? undefined : turnOf(skill, workspace);
  // A persona's own list (SK-5, #2768): its own skill is in its skills already.
  const personaAct =
    persona === null || skill.level === "persona"
      ? null
      : skill.named
        ? {
            // S2's split of Remove: this one takes it out of the persona's list.
            label: "Take out of this persona",
            name: `Take ${skill.written} out of ${persona}`,
            how: "remove" as const,
          }
        : {
            label: `Add to ${persona}`,
            name: `Add ${skill.written} to ${persona}`,
            how: "add" as const,
          };
  const newest = copy?.versions[0];
  const ownersSaid =
    copy !== undefined
      ? copy.owners.length === 0
        ? "No one is named."
        : copy.owners.join(", ")
      : skill.level === "built-in"
        ? "purlis"
        : ownerShown(skill.owner ?? null) || "Not named";
  return (
    <div className="skill-page-panel">
      <Facts aria-label={`About ${name}`} className="skill-studio-facts">
        <Fact label="Who gets it">
          <span data-testid="skill-in-a-chat">{whoGetsIt(skill, scope)}</span>
          {turn !== undefined && "label" in turn && (
            <>
              {" "}
              <Button
                size="sm"
                unavailable={busy}
                onPress={() => {
                  if (workspace !== null)
                    return change(turn.refused, () =>
                      commands.skillTurn(plane, workspace, name, turn.on),
                    );
                }}
              >
                {turn.label}
              </Button>
            </>
          )}
          {skill.accept !== null && (
            <>
              {" "}
              <Button
                size="sm"
                unavailable={busy}
                onPress={() => {
                  const folder = skill.accept;
                  if (folder !== null)
                    return change("The folder was not accepted", () =>
                      commands.skillLevelAccept(plane, folder),
                    );
                }}
              >
                Accept its folder
              </Button>
            </>
          )}
        </Fact>
        {inPlaces.length > 0 && (
          <Fact label="In a chat's list">
            <Facts aria-label="Where a chat starts" className="skill-studio-places">
              {inPlaces.map((one) => (
                <Fact key={one.clone ?? ""} label={placeTitle(one.clone)}>
                  <span data-testid={`skill-in-${one.clone ?? "root"}`}>{one.said}</span>
                </Fact>
              ))}
            </Facts>
          </Fact>
        )}
        {personaAct !== null && persona !== null && (
          <Fact label={`In ${persona}'s list`}>
            {skill.named ? `${persona} names it.` : `${persona} doesn't name it.`}{" "}
            <Button
              size="sm"
              aria-label={personaAct.name}
              unavailable={busy}
              onPress={() => onPersona(persona, skill.written, personaAct.how)}
            >
              {personaAct.label}
            </Button>
          </Fact>
        )}
        <Fact label="Where it lives">
          {skill.folder === "" || skill.folder.startsWith("/") ? (
            skill.label
          ) : (
            <>
              <code>{skill.folder}</code>
              {` · ${skill.label}`}
            </>
          )}
          {skill.local && level !== null && (
            <>
              {" "}
              <Button
                size="sm"
                unavailable={busy}
                tooltip="Give it to the team: it is committed with the project"
                onPress={() =>
                  change("The skill was not shared", () =>
                    commands.skillShare(plane, whoseOf(level), name).then(changed),
                  )
                }
              >
                Share
              </Button>
            </>
          )}
        </Fact>
        {skill.granted && (
          <Fact label="Reaches">
            <GrantPicker
              label={`Where ${name} reaches`}
              workspaces={studio.workspaces}
              now={skill.granted}
              disabled={busy}
              onPick={(grant) =>
                change("The grant was not changed", () => commands.skillGrant(plane, name, grant))
              }
            />
          </Fact>
        )}
        {pinShown && pinner !== null && (
          <Fact label="Pinned">
            <SkillPinSwitch
              name={name}
              by={pinner}
              pinned={pinned === true}
              refused={refusedPins}
              busy={busy}
              onPin={onPin}
            />
          </Fact>
        )}
        <Fact label="Owner">
          <span data-testid="skill-owners">{ownersSaid}</span>
          {copy !== undefined && level !== null && (
            <>
              {" "}
              <Button size="sm" unavailable={busy} onPress={onOwners}>
                Change owners…
              </Button>
            </>
          )}
          {copy?.unread === true && <span className="honest">{` ${UNREAD}`}</span>}
        </Fact>
        <Fact label="Grade">{newest === undefined ? "Not graded yet." : gradeSaid(newest)}</Fact>
        <Fact label="Runs">
          {runs === undefined
            ? "Reading…"
            : runs === 0
              ? "No chat has run it yet."
              : newest === undefined
                ? counted(runs, "run", "runs")
                : `${counted(runs, "run", "runs")}; on this version: ${runsSaid(newest.runs)}`}
        </Fact>
        <Fact label="Works on">
          <SkillCompatBadges
            name={name}
            compat={skill.compat}
            lint={skill.lint}
            notSupported={studio.not_supported}
          />
        </Fact>
      </Facts>
      {copy?.unused_days !== null &&
        copy?.unused_days !== undefined &&
        copy.lifecycle.state === "active" && (
          <p className="honest" data-testid="skill-unused">
            No chat has run {name} for {counted(copy.unused_days, "day", "days")}. Deprecate it, so
            chats are pointed to something else?
          </p>
        )}
      {details.refused !== undefined ? (
        <NotRead
          what={`what ${name} names`}
          why={details.refused}
          onAgain={onAgain}
          testid="skill-page-not-read"
        />
      ) : details.data === undefined ? (
        <ReadingRows what={`what ${name} names`} testid="skill-page-reading" />
      ) : (
        <>
          <SkillUses
            name={name}
            details={details.data}
            busy={busy}
            onWrite={
              level === null
                ? undefined
                : (hint) =>
                    change("The reference was not written", () =>
                      commands.skillHintWrite(plane, level, name, hint),
                    )
            }
          />
          <SkillPinnedBy
            name={name}
            pinners={details.data.pinned_by}
            refused={details.data.pins_refused}
            busy={busy}
            onUnpin={(by) =>
              change("The skill was not unpinned", () => commands.skillPin(plane, by, name, false))
            }
            onRemove={(by, bad) =>
              change("The pin was not removed", () => commands.skillPin(plane, by, bad, false))
            }
          />
        </>
      )}
      {(panels ?? [])
        .filter((one) => one.key.kind === "extension")
        .map((one) => (
          <SkillPanelSection key={keyOf(one.key)} panel={one} name={name} />
        ))}
    </div>
  );
}

/** **A skill's Text** (S3): its `SKILL.md` as it is now, read only. Edit turns it into the editor
 *  in place (Skills design 04). */
function SkillText({
  plane,
  skill,
  level,
}: {
  plane: string;
  skill: StudioSkill;
  level: SkillLevel | null;
}) {
  const [again, setAgain] = useState(0);
  const text = useRead(
    () =>
      level === null
        ? Promise.resolve({ status: "ok" as const, data: null })
        : commands.skillText(plane, level, skill.name),
    [plane, skill.name, level?.at, again],
  );
  const id = useId();
  if (level === null)
    return (
      <EmptyState
        variant="panel"
        headline={`purlis doesn't keep the text of ${skill.name}`}
        body={
          skill.level === "built-in"
            ? "It ships with purlis, inside the app."
            : `It is ${ownerShown(skill.owner ?? null).toLowerCase() || "from outside the project"}'s: its program reads it where it is.`
        }
        testid="skill-text-none"
      />
    );
  if (text.refused !== undefined)
    return (
      <NotRead
        what={`the text of ${skill.name}`}
        why={text.refused}
        onAgain={() => setAgain((n) => n + 1)}
        testid="skill-page-not-read"
      />
    );
  if (text.data === undefined || text.data === null)
    return <ReadingRows what={`the text of ${skill.name}`} testid="skill-page-reading" />;
  return (
    <figure className="skill-page-text">
      <figcaption id={id} className="honest">
        SKILL.md, as chats started from now get it.
      </figcaption>
      <pre tabIndex={0} aria-labelledby={id} data-testid="skill-text">
        {text.data}
      </pre>
    </figure>
  );
}

/** **Deprecate** (decision 62): chats still get it, pointed to the skill to use instead. */
export function DeprecateDialog({
  name,
  busy,
  onClose,
  onDeprecate,
}: {
  name: string;
  busy: boolean;
  onClose: () => void;
  onDeprecate: (replacement: string | null) => void;
}) {
  const [instead, setInstead] = useState("");
  return (
    <Dialog
      onClose={onClose}
      title={`Deprecate ${name}?`}
      titleId="skill-deprecate"
      description="Chats still get it, listed after the other skills, with a line that points them to what replaces it."
      initialFocus="field"
      main={{
        children: "Deprecate",
        // Unavailable while another change to the skill works, never disabled: the keyboard
        // stays on it.
        "aria-disabled": busy || undefined,
        "aria-busy": busy,
        onPress: () => {
          if (!busy) onDeprecate(instead.trim() === "" ? null : instead.trim());
        },
      }}
    >
      <TextField
        label="Use instead (optional)"
        placeholder="another skill's name"
        value={instead}
        onChange={setInstead}
      />
    </Dialog>
  );
}

/** **Who looks after a skill** (decision 63): logins or emails, for people to know. */
export function OwnersDialog({
  name,
  owners,
  busy,
  onClose,
  onSave,
}: {
  name: string;
  owners: readonly string[];
  busy: boolean;
  onClose: () => void;
  onSave: (owners: string[]) => void;
}) {
  const [typed, setTyped] = useState(owners.join(", "));
  return (
    <Dialog
      onClose={onClose}
      title={`Who looks after ${name}`}
      titleId="skill-owners"
      description="Named for people to know whom to ask. On this project, owners are informational."
      initialFocus="field"
      main={{
        children: "Save owners",
        // Disabled while nothing changed; unavailable, never disabled, while another change to
        // the skill works: the keyboard stays on it.
        isDisabled: typed === owners.join(", "),
        "aria-disabled": busy || undefined,
        "aria-busy": busy,
        onPress: () => {
          if (busy) return;
          onSave(
            typed
              .split(",")
              .map((one) => one.trim())
              .filter((one) => one !== ""),
          );
        },
      }}
    >
      <TextField
        label="Owners"
        placeholder="logins or emails, separated by commas"
        value={typed}
        onChange={setTyped}
      />
    </Dialog>
  );
}
