// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState, type ReactNode } from "react";
import { Plus, RotateCw } from "lucide-react";
import {
  commands,
  type ExtensionSkillSource,
  type InstalledCopy,
  type InstallReview,
  type InstallSetReview,
  type OfferedSkill,
  type OfferedSource,
  type PlaneId,
  type PolicyRefused,
  type ReviewSkill,
  type SkillChanged,
  type SkillGrant,
  type SkillLevel,
  type SkillSource,
  type SourceChecked,
  type SkillUpdateOffer,
  type SkillRename,
  type SkillSetAct,
  type SkillSetMember,
  type SkillUpdates,
  type SkillWidening,
  type StudioBudget,
  type StudioLevel,
  type UpdateReview,
} from "./bindings";
import { agoSaid } from "./ages";
import { useNowDate } from "./rowClock";
import { counted } from "./dispatches";
import { Notice, type NoticeAction } from "./Notice";
import { Choice, Field, SettingRow } from "./settings/components";
import { labelOf, picking, sameLevel } from "./skillChanges";
import { INSTALL_WORDS, useNameTaken, type Taking } from "./SkillNameTaken";
import { GrantPicker } from "./SkillLevelPickers";
import { BUSY, Held, reading, useRead, type Read } from "./SkillRead";
import { NotRead } from "./SkillPanels";
import { sourceKey, type SourcesAt } from "./skillStudio";
import {
  acceptUpdate,
  browseSource,
  extensionSource,
  gitSource,
  installFrom,
  installedFrom,
  originKey,
  originOf,
  pinWord,
  reviewInstall,
  reviewInstallSet,
  reviewUpdate,
  type StudioSource,
} from "./studioSources";
import type { Change as StudioChange } from "./SkillPage";
import { NewSecret, SecretField } from "./SecretField";
import type { VaultEntry } from "./VaultEntryPicker";
import { SetChoosePage, SetReviewPage, applySet, memberKey, setTitle } from "./SkillSetReview";
import { SetUpdateReviewPage, applySetUpdate } from "./SkillSetUpdateReview";
import { installGoesOver } from "./makeRoom";
import { Badge } from "./ui/badge/Badge";
import {
  PolicyNotice,
  policyOf,
  refusedMark,
  refusedSaid,
  sentenceOf,
  sourceMark,
  useSkillPolicy,
} from "./skillPolicy";
import { Changes, LOOK_CLOSELY, SourceGrade, Summary } from "./SkillChangesShown";
import { Button, ButtonRow } from "./ui/button/Button";
import { Card, CardTitle } from "./ui/card/Card";
import { Checkbox } from "./ui/choice/Checkbox";
import { Fact, Facts } from "./ui/card/Facts";
import { Dialog } from "./ui/dialog/Dialog";
import { Disclosure } from "./ui/disclosure/Disclosure";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { List, ListRow } from "./ui/list/List";
import { RowBelow, RowLabel, RowLead, RowTrail } from "./ui/list/Row";
import { ViewListHead } from "./ui/panel/ViewFrame";
import { ReviewPage } from "./ui/review-page/ReviewPage";

/**
 * **The Sources pages** (#3687; spec #3679, the amendment's S5, `prototype/skill-sources` A):
 * where skills are installed from (SK-10, #2773; ADR 0100). The person's own sources come first,
 * then the sources offered to start from, and each opens a page of its own; installing or
 * updating a skill is a review page with its action fixed at the foot. What is marked, each
 * commit's short name and what accepting says are the core's own.
 *
 * - **Sources**: the updates waiting, then each source the project's record names that this
 *   machine has not confirmed (purlis asks it nothing until it is), then the person's sources as
 *   rows, each with what its last check found ("14 skills, 2 installed · checked 3 hours ago",
 *   #3840, read from what that check recorded and never by asking the source), then the offered
 *   sources as cards (SK-22, decision 42). Add source… is a short dialog:
 *   the repository and who can browse it, with its branch, its folder and its sign-in under More.
 * - **A source's page**: its skills at its newest commit, each marked Installed, Update
 *   available, or with what its files do ("runs a script", "reaches 1 host"), with Check for
 *   updates and Remove source…, which keeps every skill installed from it unless its one choice
 *   says to delete them too, through the same review as Delete all… (#5331). Delete all… and Turn
 *   all off… or on… are `SkillSetReview`'s two pages.
 * - **The install review**: the pinned commit, what each skill adds with the risky items marked,
 *   each file one click away under its own mark, and where it lands, with Install at the foot. At
 *   the project level it is granted there too, the root's until the person picks another, and
 *   says which project skill it relies on that grant widens (#4185, #4172).
 * - **Install all…** (#4024): the source's skills ticked, every one not installed yet, to untick
 *   and narrow; then one review of those ticked, where they land chosen once at its top, each
 *   skill's risky items marked and its files read when it is unfolded, and one Install for all of
 *   them as one change. Past what one read of the source may take, it says so and asks to install
 *   them in two parts.
 * - **The update review**: what changes in what it adds, where it reaches (what comes along lands
 *   with the updated skill's grant, and which project skill it relies on that grant widens,
 *   #4186), the source's diff, the edits made here since the install, then Accept update or Not
 *   now at the foot.
 *
 * - **An extension's source** (#3092): each extension that declares `skill-source`, approved here
 *   and on in the project, is a row of Your sources beside the git ones and opens the same page,
 *   reviews, Install all… and Review updates…, at the revision it names. It goes with its
 *   extension, so it has no Remove source…. Each update copies what its own review read
 *   (`studioSources`), several at once included (#5760), and its skills' rows carry what their
 *   files do, as a git source's do, read to browse and never what is installed.
 *
 * Both reviews are consent surfaces: they follow the review page's rules (`ui/review-page`), and
 * a main action that cannot be pressed says why.
 */

/** One change's answer, as the core's commands give it. */
type Answer = { status: "ok"; data: SkillChanged } | { status: "error"; error: string };

/** The copies `act` lists: each deleted, or each that `act` would change in the workspace, once
 *  by name, as a workspace turns a name. */
function copiesFor(act: SkillSetAct, copies: readonly InstalledCopy[]): InstalledCopy[] {
  if (act === "delete") return [...copies];
  const wanted = act === "turn-on" ? false : true;
  const seen = new Set<string>();
  return copies.filter((one) => {
    if (one.on_here !== wanted || seen.has(one.member.name)) return false;
    seen.add(one.member.name);
    return true;
  });
}

/** Who can browse a source, as Add source asks and a source's row says. */
const WHO: Record<SkillSource["kept"], string> = {
  shared: "The whole project",
  local: "Only this machine",
};

/** What the Sources page says it holds, under its name. */
export const SOURCES_LEAD =
  "A source is a git repository of skills, or an extension that offers them. An install copies a skill into this project, pinned to the version you reviewed.";

/** The update offered for `name` from the source `key`, if there is one. */
function offerFor(updates: SkillUpdates | undefined, key: string, name: string) {
  return updates?.offers.find((one) => originKey(one.source) === key && one.name === name);
}

/**
 * **When a source was last checked** (#3840), `seconds` ago: an age, as the record of the last
 * browse or updates check gives it, never a time nobody saw. A check after now (a clock that
 * moved) is just now.
 */
export function checkedAgo(seconds: number, now: Date): string {
  return `checked ${agoSaid(seconds, now)}`;
}

/**
 * **What the last check of a source found** (#3840): its skills and how many are installed from
 * it, then when it was checked, read with the source list and never by asking the source. `null`
 * where nothing is known: a source this machine never checked, with nothing installed from it.
 */
export function checkedSaid(one: SourceChecked | undefined, now: Date): string | null {
  if (one === undefined) return null;
  const counts =
    one.skills !== null
      ? `${counted(one.skills, "skill", "skills")}, ${one.installed} installed`
      : one.installed > 0
        ? `${one.installed} installed`
        : null;
  const when = one.at === null ? null : checkedAgo(now.getTime() / 1000 - one.at, now);
  const said = [counts, when].filter((part) => part !== null);
  return said.length === 0 ? null : said.join(" · ");
}

/** Now, from the window's one row clock (`rowClock.ts`, #4564), so an age said on screen keeps
 *  up with the clock, and a story that pins the clock says the same age on any day (#8114). */
const useMinute = useNowDate;

/** When a source was checked `at` (seconds since the epoch), as its page's lead says it. */
function checkedWhen(at: number | null | undefined, now: Date): string | null {
  if (at === null || at === undefined) return null;
  return checkedAgo(now.getTime() / 1000 - at, now);
}

/** What a source's row and its page say of it under its name, with what its last check found. */
function aboutSource(source: StudioSource, checked: string | null = null): string {
  return source.kind === "git"
    ? aboutGit(source.source, checked)
    : aboutExtension(source.extension);
}

/** What an extension's source's row and page say of it: the extension it is, and how many
 *  skills are installed from it (#3092). */
function aboutExtension(extension: ExtensionSkillSource): string {
  return [`The extension ${extension.id}`, `${extension.installed} installed`].join(" · ");
}

/** What a git source's row and page say of it. */
function aboutGit(source: SkillSource, checked: string | null): string {
  return [
    source.remote.url,
    source.folder === null ? null : `folder ${source.folder}`,
    source.remote.branch === null ? null : `branch ${source.remote.branch}`,
    checked,
    WHO[source.kept],
    source.vault === null ? null : `signs in with ${source.vault}`,
  ]
    .filter((one) => one !== null)
    .join(" · ");
}

/** **What the Sources pages read**: the sources, the offered ones and the updates, read again
 *  each time something changed or Try again is pressed. */
function useSourcesRead(plane: string, changed: number, onTheList: boolean) {
  const [asked, setAsked] = useState(0);
  const [sources, setSources] = useState<Read<readonly SkillSource[]>>();
  const [extensions, setExtensions] = useState<readonly ExtensionSkillSource[]>([]);
  const [offered, setOffered] = useState<readonly OfferedSource[]>([]);
  const [updates, setUpdates] = useState<Read<SkillUpdates>>();
  const [checked, setChecked] = useState<readonly SourceChecked[]>([]);
  // Bumped as the updates check answers, which records each source it asked.
  const [answered, setAnswered] = useState(0);
  useEffect(() => {
    let live = true;
    void reading(() => commands.skillSources(plane)).then((read) => {
      if (live) setSources(read);
    });
    // The extensions' sources (#3092), listed beside the git ones; none where they cannot be read.
    void reading(() => commands.skillExtensionSources(plane)).then((read) => {
      if (live) setExtensions(Array.isArray(read.data) ? read.data : []);
    });
    void reading(() => commands.skillSourcesOffered(plane)).then((read) => {
      if (live && read.data !== undefined) setOffered(read.data);
    });
    void reading(() => commands.skillUpdates(plane)).then((read) => {
      if (live) setUpdates(read);
      if (live) setAnswered((n) => n + 1);
    });
    return () => {
      live = false;
    };
  }, [plane, changed, asked]);
  // What the last checks recorded (#3840): read with the list, again once the updates check has
  // answered, and again on coming back to the list, since a source's page browses its source.
  useEffect(() => {
    if (!onTheList) return;
    let live = true;
    void reading(() => commands.skillSourcesChecked(plane)).then((read) => {
      if (live && Array.isArray(read.data)) setChecked(read.data);
    });
    return () => {
      live = false;
    };
  }, [plane, changed, asked, answered, onTheList]);
  return {
    sources,
    extensions,
    offered,
    updates,
    checked,
    again: () => setAsked((n) => n + 1),
  };
}

/** What the last check of `source` recorded, among `checked`: an extension's is not recorded. */
function checkedOf(checked: readonly SourceChecked[], source: StudioSource) {
  return checked.find((one) => sourceKey(one.remote) === source.key);
}

/** Every source the pages show: the git ones `gits`, then each extension's (#3092). */
function allSources(
  gits: readonly SkillSource[],
  extensions: readonly ExtensionSkillSource[],
): StudioSource[] {
  return [...gits.map(gitSource), ...extensions.map(extensionSource)];
}

/**
 * **What the Sources page shows at `at`**: Sources itself, a source's page, or a review. Each is
 * a step of the tab's history, so back and forward walk them; a change made on one goes on to
 * where the prototype goes (an install to its source's page, an update and a removal to
 * Sources).
 */
export function SkillSourcesPage({
  plane,
  at,
  onGo,
  stillAt,
  onOpenSkill,
  levels,
  workspaces,
  start,
  busy,
  change,
  changed,
  workspace = null,
  room,
}: {
  plane: string;
  /** What an install would cost the studio's chats, and Make room (#5355). */
  room?: InstallRoom;
  /** The workspace the studio shows, which is what a skill is turned off or on in. */
  workspace?: string | null;
  /** The page inside Sources, or none for Sources itself. */
  at: SourcesAt | undefined;
  /** Goes to a page inside Sources, or to Sources itself: a step of the tab's history. */
  onGo: (to: SourcesAt | undefined) => void;
  /** Whether the tab is still at `from`, asked when a change ends: the tab's own place, so a
   *  person who went to Library meanwhile, or a page drawn again, is judged by where the tab is
   *  and not by this page's life (#3973). */
  stillAt: (from: SourcesAt | undefined) => boolean;
  /** Opens an installed skill in the Library. */
  onOpenSkill: (name: string) => void;
  levels: readonly StudioLevel[];
  /** The project's workspaces, which an install at the project level may be granted to. */
  workspaces: readonly string[];
  /** The level an install lands at unless the person picks another: where they came from. */
  start: SkillLevel;
  busy: boolean;
  change: StudioChange;
  changed: number;
}) {
  const read = useSourcesRead(plane, changed, at === undefined);
  const [adding, setAdding] = useState<{ offered?: OfferedSource }>();
  /** A change, and where the tab goes once it is made: only from the page it was made on, so a
   *  person who went on meanwhile is never pulled back. */
  const changeThen = (
    label: string,
    run: () => Promise<Answer>,
    to?: SourcesAt,
    then?: Parameters<StudioChange>[2],
  ) => {
    const from = at;
    return change(
      label,
      () =>
        run().then((answer) => {
          if (answer.status === "ok" && stillAt(from)) onGo(to);
          return answer;
        }),
      then,
    );
  };
  const updates = read.updates?.data;
  const sourceAt =
    at === undefined
      ? undefined
      : allSources(read.sources?.data ?? [], read.extensions).find((one) => one.key === at.source);
  const toSource = (one: SourcesAt): SourcesAt => ({
    at: "source",
    source: one.source,
    label: one.label,
  });

  let page: ReactNode;
  if (at === undefined)
    page = (
      <SourcesList
        plane={plane}
        changed={changed}
        read={read}
        busy={busy}
        onGo={onGo}
        onAdd={(offered) => setAdding({ offered })}
        onConfirm={(remote) =>
          change("The source was not confirmed", () => commands.skillSourceConfirm(plane, remote))
        }
      />
    );
  else if (at.at === "update")
    page = (
      <UpdateReviewPage
        plane={plane}
        at={at}
        offer={offerFor(updates, at.source, at.skill)}
        updatesRead={read.updates !== undefined}
        busy={busy}
        onCancel={() => onGo(sourceAt === undefined ? undefined : toSource(at))}
        onAccept={(offer, review) =>
          changeThen("The skill was not updated", () =>
            acceptUpdate(plane, offer, review.accepted, review.grant),
          )
        }
      />
    );
  else if (sourceAt === undefined)
    page = (
      <Held read={read.sources} what="this project's skill sources" again={read.again}>
        {() => (
          <EmptyState
            headline={`${at.label} is not among this project's sources`}
            body="It was removed, or it is kept on another machine."
            testid="skill-source-gone"
            action={<Button onPress={() => onGo(undefined)}>Go to Sources</Button>}
          />
        )}
      </Held>
    );
  else if (at.at === "set-choose")
    page = (
      <SetChooseRead
        plane={plane}
        source={sourceAt}
        act={at.act}
        workspace={workspace}
        level={start}
        changed={changed}
        kept={at.ticked}
        onCancel={() => onGo(toSource(at))}
        onReview={(members, ticked) =>
          onGo({
            at: "set-review",
            act: at.act,
            source: at.source,
            label: at.label,
            members,
            ticked,
          })
        }
      />
    );
  else if (at.at === "set-update")
    page = (
      <SetUpdateReviewPage
        plane={plane}
        title={`Review updates from ${sourceAt.label}`}
        members={(updates?.offers ?? [])
          .filter((one) => originKey(one.source) === at.source)
          .map((one) => ({ level: one.level, name: one.name, label: one.label }))}
        busy={busy}
        onCancel={() => onGo(toSource(at))}
        onApply={(chosen) =>
          applySetUpdate({
            plane,
            updates: chosen,
            change: (label, run, then) => changeThen(label, run, toSource(at), then),
            undo: change,
          })
        }
      />
    );
  else if (at.at === "set-review")
    page = (
      <SetReviewPage
        // A new set is a new review, and what was unticked in the last one is forgotten.
        key={`${at.act}\u0000${at.ticked.join("\u0001")}`}
        plane={plane}
        act={at.act}
        title={setTitle(at.act, sourceAt.label)}
        named={at.members}
        ticked={at.ticked}
        workspace={workspace}
        {...(at.removesSource === true ? { alsoRemoves: sourceAt.label } : {})}
        busy={busy}
        onCancel={() =>
          onGo(
            at.removesSource === true
              ? toSource(at)
              : {
                  at: "set-choose",
                  act: at.act,
                  source: at.source,
                  label: at.label,
                  ticked: at.ticked,
                },
          )
        }
        onApply={(members) =>
          applySet({
            plane,
            act: at.act,
            members,
            from: sourceAt.label,
            removes: at.removesSource === true && sourceAt.kind === "git" ? sourceAt.source : null,
            workspace,
            change: (label, run, then) =>
              changeThen(label, run, at.removesSource === true ? undefined : toSource(at), then),
            undo: change,
          })
        }
      />
    );
  else if (at.at === "choose")
    page = (
      <ChooseSkillsPage
        plane={plane}
        source={sourceAt}
        updates={updates}
        changed={changed}
        onCancel={() => onGo(toSource(at))}
        onOpenSkill={onOpenSkill}
        onUpdate={(skill) => onGo({ at: "update", source: at.source, label: at.label, skill })}
        onReview={(skills) =>
          onGo({ at: "install-all", source: at.source, label: at.label, skills })
        }
        kept={at.ticked}
      />
    );
  else if (at.at === "install-all")
    page = (
      <InstallSetReviewPage
        // A new set is a new review, and what was unticked in the last one is forgotten.
        key={at.skills.join("\u0000")}
        plane={plane}
        source={sourceAt}
        named={at.skills}
        room={room}
        levels={levels}
        workspaces={workspaces}
        start={start}
        busy={busy}
        // Back to the list as it was ticked.
        onCancel={() =>
          onGo({ at: "choose", source: at.source, label: at.label, ticked: at.skills })
        }
        onInstall={(review, level, grant, renames) =>
          changeThen(
            "The skills were not installed",
            () => installFrom(plane, sourceAt, level, review.accepted, grant, renames),
            toSource(at),
          )
        }
      />
    );
  else if (at.at === "install")
    page = (
      <InstallReviewPage
        plane={plane}
        source={sourceAt}
        name={at.skill}
        levels={levels}
        workspaces={workspaces}
        start={start}
        busy={busy}
        onCancel={() => onGo(toSource(at))}
        onInstall={(review, level, grant, renames) =>
          changeThen(
            "The skill was not installed",
            () => installFrom(plane, sourceAt, level, review.accepted, grant, renames),
            toSource(at),
          )
        }
      />
    );
  else
    page = (
      <SourcePage
        plane={plane}
        source={sourceAt}
        updates={updates}
        checked={checkedOf(read.checked, sourceAt)?.at ?? null}
        busy={busy}
        changed={changed}
        onGo={onGo}
        onOpenSkill={onOpenSkill}
        onChecked={read.again}
        onConfirm={(remote) =>
          change("The source was not confirmed", () => commands.skillSourceConfirm(plane, remote))
        }
        workspace={workspace}
        onRemove={(remote) =>
          changeThen("The source was not removed", () => commands.skillSourceRemove(plane, remote))
        }
      />
    );
  return (
    <>
      {page}
      {adding !== undefined && (
        <AddSourceDialog
          plane={plane}
          offered={adding.offered}
          busy={busy}
          onCancel={() => setAdding(undefined)}
          onAdd={(source) => {
            setAdding(undefined);
            change("The source was not added", () => commands.skillSourceAdd(plane, source));
          }}
        />
      )}
    </>
  );
}

// --- Sources -----------------------------------------------------------------------------------

/** What the updates' line says after an update the project's controls refuse (#6031): its mark,
 *  " (too young, 3 days to go)"; nothing where they refuse nothing. */
function refusedNote(refused: PolicyRefused | null, now: Date): string {
  return refused === null ? "" : ` (${refusedMark(refused, now.getTime() / 1000).toLowerCase()})`;
}

/** **The Sources page**: the updates and the unconfirmed sources, which need the person, then
 *  their sources, then the ones offered to start from. */
function SourcesList({
  plane,
  changed,
  read,
  busy,
  onGo,
  onAdd,
  onConfirm,
}: {
  plane: string;
  changed: number;
  read: ReturnType<typeof useSourcesRead>;
  busy: boolean;
  onGo: (to: SourcesAt) => void;
  onAdd: (offered?: OfferedSource) => void;
  onConfirm: (remote: SkillSource["remote"]) => void;
}) {
  const updates = read.updates?.data;
  const offers = updates?.offers ?? [];
  const now = useMinute();
  // What the project's controls do to each source listed, said on its row (#6031).
  const listed = allSources(read.sources?.data ?? [], read.extensions);
  const policy = useSkillPolicy(plane, listed.map(originOf), changed);
  const review = (offer: SkillUpdateOffer) =>
    onGo({
      at: "update",
      source: originKey(offer.source),
      label: offer.source.label,
      skill: offer.name,
    });
  // What the project's controls refuse of each update, before its review (#6031); `?? null`:
  // an answer from before the controls were said has none.
  const refusedOf = (offer: SkillUpdateOffer) => offer.refused ?? null;
  const fixes = offers.map((offer): NoticeAction => {
    const refused = refusedOf(offer);
    return {
      label: offers.length === 1 ? "Review update" : `Review ${offer.name}`,
      primary: true,
      busy,
      // One the controls refuse is not reviewed until they allow it.
      off: refused === null ? undefined : refusedSaid(refused),
      onPress: () => review(offer),
    };
  });
  const [firstFix, ...otherFixes] = fixes;
  return (
    <div className="skill-sources" data-testid="skill-sources">
      <ViewListHead title="Sources" lead={SOURCES_LEAD}>
        <div className="skill-library-tools">
          <Button
            size="sm"
            variant="primary"
            icon={<Plus aria-hidden="true" />}
            unavailable={busy}
            tooltip={busy ? BUSY : undefined}
            onPress={() => onAdd()}
          >
            Add source…
          </Button>
        </div>
      </ViewListHead>
      <div className="skill-studio-page">
        <PolicyNotice plane={plane} policy={policy} />
        {firstFix !== undefined && (
          <Notice
            cause="skill-updates"
            tone="attention"
            label={counted(offers.length, "update waiting", "updates waiting")}
            // Rebuilt so its type says it holds at least one.
            fixes={[firstFix, ...otherFixes]}
          >
            <span data-testid="skill-updates">
              {offers.length === 1
                ? "An installed skill has a newer version: "
                : "Installed skills have newer versions: "}
              {offers.map((offer, at) => (
                <span key={`${originKey(offer.source)}\u0000${offer.name}`}>
                  {at > 0 && ", "}
                  {offer.name} from {offer.source.label}
                  {offer.edited && " (edited here since it was installed)"}
                  {refusedNote(refusedOf(offer), now)}
                </span>
              ))}
              . Nothing changes until you accept it.
            </span>
          </Notice>
        )}
        {updates?.unconfirmed.map((one) => (
          <Notice
            key={sourceKey(one.remote)}
            cause={`skill-source-unconfirmed:${sourceKey(one.remote)}`}
            tone="attention"
            label="A source is not confirmed on this machine"
            fixes={[
              {
                label: "Confirm it",
                off: busy ? BUSY : undefined,
                primary: true,
                onPress: () => onConfirm(one.remote),
              },
            ]}
          >
            <span data-testid="skill-source-unconfirmed">
              {one.remote.label}, where {one.skills.join(", ")} came from, came with the project but
              is not confirmed on this machine, so purlis asks it nothing yet.
            </span>
          </Notice>
        ))}
        {updates?.unasked.map((one) => (
          <p key={`${one.label}\u0000${one.name}\u0000${one.why}`} className="honest">
            {one.name === "" ? one.why : `${one.name} (${one.label}): ${one.why}`}
          </p>
        ))}
        <section aria-labelledby="skill-sources-yours" className="skill-sources-part">
          <h3 id="skill-sources-yours" className="ui-text-small ui-text-strong">
            Your sources
          </h3>
          <Held read={read.sources} what="this project's skill sources" again={read.again}>
            {(gits) => {
              const sources = allSources(gits, read.extensions);
              return sources.length === 0 ? (
                <EmptyState
                  headline="This project has no skill sources yet"
                  body="A source you add is listed here, with its skills to review and install."
                  variant="panel"
                  testid="skill-sources-empty"
                  action={
                    <Button
                      size="sm"
                      unavailable={busy}
                      tooltip={busy ? BUSY : undefined}
                      onPress={() => onAdd()}
                    >
                      Add source…
                    </Button>
                  }
                />
              ) : (
                <List
                  aria-label="Your sources"
                  onAction={(key) => {
                    const source = sources.find((one) => one.key === key);
                    if (source !== undefined)
                      onGo({ at: "source", source: String(key), label: source.label });
                  }}
                >
                  {sources.map((source) => {
                    const key = source.key;
                    const waiting = offers.filter((one) => originKey(one.source) === key).length;
                    const unconfirmed = updates?.unconfirmed.some(
                      (one) => sourceKey(one.remote) === key,
                    );
                    const controls = policyOf(policy, originOf(source));
                    const mark = controls === undefined ? undefined : sourceMark(controls);
                    const why = controls?.refused ?? null;
                    return (
                      <ListRow
                        key={key}
                        id={key}
                        textValue={source.label}
                        data-testid="skill-source"
                      >
                        <RowLabel>{source.label}</RowLabel>
                        {(waiting > 0 || unconfirmed === true || mark !== undefined) && (
                          <RowTrail>
                            {mark !== undefined && <Badge variant="waiting">{mark}</Badge>}
                            {unconfirmed === true && (
                              <Badge variant="waiting">Not confirmed on this machine</Badge>
                            )}
                            {waiting > 0 && (
                              <Badge variant="accent">
                                {counted(waiting, "update", "updates")}
                              </Badge>
                            )}
                          </RowTrail>
                        )}
                        <RowBelow clamp={why === null ? 1 : 2}>
                          {aboutSource(source, checkedSaid(checkedOf(read.checked, source), now))}
                          {why !== null && (
                            <span className="skill-policy-why" data-testid="skill-source-refused">
                              {sentenceOf(why)}
                            </span>
                          )}
                        </RowBelow>
                      </ListRow>
                    );
                  })}
                </List>
              );
            }}
          </Held>
        </section>
        {read.offered.length > 0 && (
          <section aria-labelledby="skill-sources-offered" className="skill-sources-part">
            <h3 id="skill-sources-offered" className="ui-text-small ui-text-strong">
              Sources to start from
            </h3>
            <ul className="skill-offered-cards" aria-labelledby="skill-sources-offered">
              {read.offered.map((one) => (
                <Card
                  as="li"
                  key={`${sourceKey(one.source.remote)}\u0000${one.source.folder ?? ""}`}
                  data-testid="skill-source-offered"
                >
                  <CardTitle>{one.name}</CardTitle>
                  <p className="honest">{one.why}</p>
                  <ButtonRow size="sm">
                    <Button
                      size="sm"
                      unavailable={busy}
                      tooltip={busy ? BUSY : undefined}
                      aria-label={`Add ${one.name}`}
                      onPress={() => onAdd(one)}
                    >
                      Add…
                    </Button>
                  </ButtonRow>
                </Card>
              ))}
            </ul>
          </section>
        )}
      </div>
    </div>
  );
}

/** What was typed in Add source… when the person left it for a vault (#3186), by project and
 *  offered source: Settings closes for that, so it is kept here until the form is back. */
const leftForAVault = new Map<string, SourceTyped>();
type SourceTyped = {
  url: string;
  branch: string;
  folder: string;
  entry: VaultEntry | undefined;
  kept: SkillSource["kept"];
};

/** **Add source…**: the repository and who can browse it, with its branch, its folder and its
 *  sign-in under More. Filled in with an offered source, it is the step that asks before that
 *  source is added. */
export function AddSourceDialog({
  plane,
  offered,
  busy,
  onCancel,
  onAdd,
}: {
  plane: PlaneId;
  offered?: OfferedSource;
  busy: boolean;
  onCancel: () => void;
  onAdd: (source: SkillSource) => void;
}) {
  const formOf = `${plane}\u0000${offered?.source.remote.url ?? ""}`;
  const [left] = useState(() => leftForAVault.get(formOf));
  const [url, setUrl] = useState(left?.url ?? offered?.source.remote.url ?? "");
  const [branch, setBranch] = useState(left?.branch ?? offered?.source.remote.branch ?? "");
  const [folder, setFolder] = useState(left?.folder ?? offered?.source.folder ?? "");
  const [entry, setEntry] = useState(left?.entry);
  // A new secret is asked for in this dialog's place, and this one comes back as it was, on the
  // field it left from: no dialog opens another.
  const [making, setMaking] = useState<readonly string[]>();
  // Back from a vault, it is on that field too.
  const [asked, setAsked] = useState(left !== undefined);
  const [kept, setKept] = useState(left?.kept ?? offered?.source.kept ?? "shared");
  const blank = (text: string) => (text.trim() === "" ? null : text.trim());
  const missing = url.trim() === "";
  const why = missing ? "Type the repository first." : busy ? BUSY : undefined;
  const add = () => {
    if (why !== undefined) return;
    leftForAVault.delete(formOf);
    onAdd({
      remote: { url: url.trim(), branch: blank(branch), label: url.trim() },
      folder: blank(folder),
      vault: entry?.vault ?? null,
      key: entry?.key ?? null,
      kept,
      label: url.trim(),
    });
  };
  if (making !== undefined)
    return (
      <NewSecret
        plane={plane}
        vaults={making}
        vault={entry?.vault}
        onMade={(to) => {
          setEntry(to);
          setMaking(undefined);
        }}
        onCancel={() => setMaking(undefined)}
      />
    );
  return (
    <Dialog
      initialFocus={
        asked ? (dialog) => dialog.querySelector<HTMLElement>(".secret-field button") : undefined
      }
      title={offered === undefined ? "Add a source" : `Add ${offered.name}`}
      description={
        offered === undefined ? (
          "purlis reads its list of skills when you open it. Nothing is installed until you review a skill from it."
        ) : (
          <span data-testid="skill-source-offered-asks">
            Add {offered.name} to this project&apos;s skill sources? purlis then reads its list of
            skills when you open it. Nothing is installed until you review a skill from it.
          </span>
        )
      }
      onClose={() => {
        leftForAVault.delete(formOf);
        onCancel();
      }}
      data-testid="skill-source-add"
      main={{
        children: "Add source",
        isDisabled: why !== undefined,
        tooltip: why,
        onPress: add,
      }}
    >
      <SettingRow
        label="Repository"
        help="An https:// URL, or a folder on this machine by its full path."
        control={(ids) => (
          <Field
            kind="text"
            ids={ids}
            value={url}
            placeholder="https://github.com/acme/skills"
            onChange={setUrl}
          />
        )}
      />
      <SettingRow
        label="Who can browse it"
        help="The whole project keeps it with the team; only this machine keeps it here."
        control={(ids) => (
          <Choice
            kind="select"
            ids={ids}
            value={kept}
            options={[
              { value: "shared", label: WHO.shared },
              { value: "local", label: WHO.local },
            ]}
            onValueChange={(to) => setKept(to === "local" ? "local" : "shared")}
          />
        )}
      />
      <Disclosure label="More: branch, folder, sign-in" defaultExpanded={asked}>
        <SettingRow
          label="Branch"
          help="Empty for the repository's own default."
          control={(ids) => <Field kind="text" ids={ids} value={branch} onChange={setBranch} />}
        />
        <SettingRow
          label="Folder"
          help="Where its skills are, such as skills. Empty for its top."
          control={(ids) => <Field kind="text" ids={ids} value={folder} onChange={setFolder} />}
        />
        <SettingRow
          label="Signs in with"
          help="For a private repository: the vault entry that holds its token. The token stays in the vault, and only this machine signs in with it."
          grouped
          control={(ids) => (
            <SecretField
              ids={ids}
              plane={plane}
              picked={entry}
              onPick={setEntry}
              onLeave={() => {
                leftForAVault.set(formOf, { url, branch, folder, entry, kept });
                onCancel();
              }}
              onNew={(vaults) => {
                setAsked(true);
                setMaking(vaults);
              }}
            />
          )}
        />
      </Disclosure>
    </Dialog>
  );
}

// --- A source's page ---------------------------------------------------------------------------

/** **A source's page**: its skills at its newest commit, each with its marks and its one way on,
 *  with Check for updates and Remove source…. */
function SourcePage({
  plane,
  source,
  updates,
  checked,
  busy,
  changed,
  onGo,
  onOpenSkill,
  onChecked,
  onConfirm,
  onRemove,
  workspace,
}: {
  plane: string;
  /** The workspace the studio shows, which is what a skill is turned off or on in. */
  workspace: string | null;
  source: StudioSource;
  updates: SkillUpdates | undefined;
  /** When the source was last checked, as recorded (#3840), until its browse here answers. */
  checked: number | null;
  busy: boolean;
  changed: number;
  onGo: (to: SourcesAt) => void;
  onOpenSkill: (name: string) => void;
  /** Check for updates was pressed: the updates are asked again too. */
  onChecked: () => void;
  onConfirm: (remote: SkillSource["remote"]) => void;
  onRemove: (remote: SkillSource["remote"]) => void;
}) {
  const key = source.key;
  const { read, again } = useRead(`${key}\u0000${changed}`, () => browseSource(plane, source));
  const installed = useRead(`${key}\u0000${changed}\u0000${workspace ?? ""}`, () =>
    installedFrom(plane, source, workspace),
  ).read;
  const copies = Array.isArray(installed?.data) ? installed.data : [];
  const [removing, setRemoving] = useState(false);
  const [alsoDeleting, setAlsoDeleting] = useState(false);
  const now = useMinute();
  /** Why a change to what is installed from it cannot be pressed: `none` when nothing can. */
  const setWhy = (none: string, can: readonly InstalledCopy[]) =>
    installed === undefined
      ? "It is being read now."
      : installed.data === undefined
        ? "What is installed from it could not be read."
        : can.length === 0
          ? none
          : busy
            ? BUSY
            : undefined;
  const deleteWhy = setWhy("Nothing is installed from this source.", copies);
  const turnNone =
    workspace === null
      ? "Open the studio on a workspace: a workspace turns a skill off or on."
      : "No skill from this source can be turned off here.";
  const turnOffWhy = setWhy(turnNone, copiesFor("turn-off", copies));
  const turnOnWhy = setWhy(
    workspace === null ? turnNone : "No skill from this source is off here.",
    copiesFor("turn-on", copies),
  );
  const openSet = (act: SkillSetAct) =>
    onGo({ at: "set-choose", act, source: key, label: source.label });
  const unconfirmed = updates?.unconfirmed.some((one) => sourceKey(one.remote) === key) === true;
  /** Why Review updates… cannot be pressed: the updates are not read yet, or none waits here. */
  const updatesWhy =
    updates === undefined
      ? "The updates are being read."
      : updates.offers.some((one) => originKey(one.source) === key)
        ? busy
          ? BUSY
          : undefined
        : "No update is waiting from this source.";
  const at = (skill: string) => ({ source: key, label: source.label, skill });
  const offered = (skill: OfferedSkill) => offerFor(updates, key, skill.name);
  /** Why Install all… cannot be pressed: the skills are not read yet, or none is left. */
  const allWhy =
    read?.data === undefined
      ? read === undefined
        ? "It is being read now."
        : "Its skills could not be read."
      : read.data.skills.length === 0
        ? "This source holds no skill."
        : read.data.skills.every((skill) => skill.installed.length > 0)
          ? "Every skill here is installed."
          : undefined;
  /** What the project's controls refuse of a skill's row, before its review (#6031): its update,
   *  or its install; nothing of one installed with no update. */
  const refusedOf = (skill: OfferedSkill) => {
    const update = offered(skill);
    // `?? null`: an answer from before the controls were said has neither.
    if (update !== undefined) return update.refused ?? null;
    return skill.installed.length > 0 ? null : (skill.refused ?? null);
  };
  /** Where a skill's row goes: its update, its page in the Library, or its install. While the
   *  controls refuse its update, an installed skill's row still opens it in the Library; one
   *  whose install they refuse goes nowhere, as its button says. */
  const onward = (skill: OfferedSkill) => {
    if (refusedOf(skill) !== null) {
      if (skill.installed.length > 0) onOpenSkill(skill.name);
      return;
    }
    if (offered(skill) !== undefined) onGo({ at: "update", ...at(skill.name) });
    else if (skill.installed.length > 0) onOpenSkill(skill.name);
    else onGo({ at: "install", ...at(skill.name) });
  };
  return (
    <div className="skill-sources" data-testid="skill-source-page">
      <ViewListHead
        title={source.label}
        lead={
          <>
            {aboutSource(source, checkedWhen(read?.data?.checked ?? checked, now))}
            {read?.data !== undefined && (
              <>
                {" "}
                · at {pinWord(source) === "revision" ? "revision " : ""}
                <code>{read.data.commit.short}</code>
              </>
            )}
          </>
        }
      >
        <div className="skill-library-tools">
          <Button
            size="sm"
            isDisabled={allWhy !== undefined}
            tooltip={allWhy}
            onPress={() => onGo({ at: "choose", source: key, label: source.label })}
          >
            Install all…
          </Button>
          <Button
            size="sm"
            isDisabled={updatesWhy !== undefined}
            tooltip={updatesWhy}
            onPress={() => onGo({ at: "set-update", source: key, label: source.label })}
          >
            Review updates…
          </Button>
          <Button
            size="sm"
            isDisabled={deleteWhy !== undefined}
            tooltip={deleteWhy}
            onPress={() => openSet("delete")}
          >
            Delete all…
          </Button>
          <Button
            size="sm"
            isDisabled={turnOffWhy !== undefined}
            tooltip={turnOffWhy}
            onPress={() => openSet("turn-off")}
          >
            Turn all off…
          </Button>
          <Button
            size="sm"
            isDisabled={turnOnWhy !== undefined}
            tooltip={turnOnWhy}
            onPress={() => openSet("turn-on")}
          >
            Turn all on…
          </Button>
          <Button
            size="sm"
            icon={<RotateCw aria-hidden="true" />}
            isDisabled={read === undefined}
            tooltip={read === undefined ? "It is being read now." : undefined}
            onPress={() => {
              again();
              onChecked();
            }}
          >
            Check for updates
          </Button>
          {/* An extension's source goes with its extension, in Extensions. */}
          {source.kind === "git" && (
            <Button
              size="sm"
              unavailable={busy}
              tooltip={busy ? BUSY : undefined}
              onPress={() => {
                // Keeping the skills is what it starts from, each time it opens.
                setAlsoDeleting(false);
                setRemoving(true);
              }}
            >
              Remove source…
            </Button>
          )}
        </div>
      </ViewListHead>
      <div className="skill-studio-page">
        {unconfirmed && (
          <Notice
            cause={`skill-source-unconfirmed:${key}`}
            tone="attention"
            label="Not confirmed on this machine"
            fixes={[
              {
                label: "Confirm it",
                off: busy ? BUSY : undefined,
                primary: true,
                onPress: () => {
                  if (source.kind === "git") onConfirm(source.source.remote);
                },
              },
            ]}
          >
            purlis asks it nothing until you confirm it.
          </Notice>
        )}
        <Held read={read} what={source.label} again={again}>
          {(data) =>
            data.skills.length === 0 ? (
              <EmptyState
                headline="This source holds no skill under its folder"
                body="A skill is a folder with its own instructions, SKILL.md. Check the folder the source was added with."
                variant="panel"
                testid="skill-source-no-skills"
              />
            ) : (
              <List
                aria-label={`Skills in ${source.label}`}
                onAction={(folder) => {
                  const skill = data.skills.find((one) => one.folder === folder);
                  if (skill !== undefined) onward(skill);
                }}
              >
                {data.skills.map((skill) => {
                  const update = offered(skill);
                  const installed = skill.installed.length > 0;
                  const refused = refusedOf(skill);
                  return (
                    <ListRow
                      key={skill.folder}
                      id={skill.folder}
                      textValue={skill.name}
                      data-testid={`offered-${skill.name}`}
                    >
                      <RowLabel>
                        <code>{skill.name}</code>
                      </RowLabel>
                      <RowTrail>
                        {installed && <Badge variant="ok">Installed</Badge>}
                        {update !== undefined && <Badge variant="accent">Update available</Badge>}
                        {refused !== null && (
                          <Badge variant="waiting">
                            {refusedMark(refused, now.getTime() / 1000)}
                          </Badge>
                        )}
                        {(skill.marks ?? []).map((mark) => (
                          <Badge key={mark} variant="waiting">
                            {mark}
                          </Badge>
                        ))}
                        <Button
                          size="sm"
                          variant={update !== undefined && refused === null ? "primary" : undefined}
                          isDisabled={refused !== null}
                          tooltip={refused === null ? undefined : refusedSaid(refused)}
                          // Named for its row, its words first (WCAG 2.5.3, label in name).
                          aria-label={`${
                            update !== undefined
                              ? "Review update"
                              : installed
                                ? "See it in Library"
                                : "Review install"
                          }: ${skill.name}`}
                          onPress={() => onward(skill)}
                        >
                          {update !== undefined
                            ? "Review update"
                            : installed
                              ? "See it in Library"
                              : "Review install"}
                        </Button>
                      </RowTrail>
                      <RowBelow clamp={2}>
                        {skill.description}
                        {installed && ` · installed: ${skill.installed.join(", ")}`}
                        {skill.marks === null && " · its files are read when you review it"}
                        {refused !== null && (
                          <span className="skill-policy-why" data-testid={`refused-${skill.name}`}>
                            {refusedSaid(refused)}
                          </span>
                        )}
                      </RowBelow>
                    </ListRow>
                  );
                })}
              </List>
            )
          }
        </Held>
        {read?.data !== undefined && read.data.not_skills.length > 0 && (
          <p className="honest" data-testid="skill-source-not-skills">
            Not skills:{" "}
            {read.data.not_skills.map((one, at) => (
              <span key={one.folder}>
                {at > 0 && "; "}
                <code>{one.folder}</code>, {one.why}
              </span>
            ))}
            .
          </p>
        )}
      </div>
      {removing && source.kind === "git" && (
        <Dialog
          title={`Remove ${source.label}?`}
          description={
            alsoDeleting
              ? "You review the skills next. Nothing is deleted or removed until you press Delete there."
              : "Skills you installed from it stay, pinned where they are; they just stop being offered its updates."
          }
          onClose={() => setRemoving(false)}
          data-testid="skill-source-remove"
          main={
            alsoDeleting
              ? {
                  children: "Review",
                  byReturn: false,
                  reserve: ["Remove source"],
                  isDisabled: busy,
                  tooltip: busy ? BUSY : undefined,
                  onPress: () => {
                    setRemoving(false);
                    onGo({
                      at: "set-review",
                      act: "delete",
                      source: key,
                      label: source.label,
                      members: copies.map((one) => one.member),
                      // Everything from it, but for one changed since install: that starts left
                      // out here, as on the list.
                      ticked: copies
                        .filter((one) => !one.changed)
                        .map((one) => memberKey(one.member)),
                      removesSource: true,
                    });
                  },
                }
              : {
                  children: "Remove source",
                  variant: "danger",
                  reserve: ["Review"],
                  isDisabled: busy,
                  tooltip: busy ? BUSY : undefined,
                  onPress: () => {
                    setRemoving(false);
                    onRemove(source.source.remote);
                  },
                }
          }
        >
          {copies.length > 0 && (
            <Checkbox isSelected={alsoDeleting} onChange={setAlsoDeleting}>
              Also delete the {counted(copies.length, "skill", "skills")} installed from it
            </Checkbox>
          )}
        </Dialog>
      )}
    </div>
  );
}

// --- The reviews -------------------------------------------------------------------------------

/** **The tick list of a change to what is installed from `source`** (#5331), read here so the
 *  list itself holds no source. */
function SetChooseRead({
  plane,
  source,
  act,
  workspace,
  level,
  changed,
  kept,
  onCancel,
  onReview,
}: {
  plane: string;
  source: StudioSource;
  act: SkillSetAct;
  workspace: string | null;
  level: SkillLevel;
  changed: number;
  kept?: readonly string[];
  onCancel: () => void;
  onReview: (members: SkillSetMember[], ticked: string[]) => void;
}) {
  const { read, again } = useRead(`${source.key}\u0000${changed}\u0000${workspace ?? ""}`, () =>
    installedFrom(plane, source, workspace),
  );
  const title = setTitle(act, source.label);
  return !Array.isArray(read?.data) ? (
    <Held read={read} what={source.label} again={again}>
      {() => null}
    </Held>
  ) : (
    <SetChoosePage
      act={act}
      title={title}
      copies={copiesFor(act, read.data)}
      level={level}
      {...(kept === undefined ? {} : { kept })}
      onCancel={onCancel}
      onReview={onReview}
    />
  );
}

/** The change a review is of, as its lines name it. */
type Change = "install" | "update";

/**
 * **What a reviewed skill says of each skill it refers to and leaves as it is** (#4032, #4172,
 * #4186): its chats there have it already, or it is a project skill whose grant the change
 * widens to where the change reaches, and each workspace that turned it off, whose chats get the
 * reviewed skill without it.
 */
function Relies({
  skill,
  widenings,
  by,
}: {
  skill: ReviewSkill;
  /** None while what the change widens is not known: it is read, or could not be. */
  widenings: readonly SkillWidening[] | undefined;
  by: Change;
}) {
  return (
    <>
      {skill.already.map((one) => {
        const widened = widenings?.find((each) => each.name === one);
        return (
          <div key={one} data-testid={`already-${skill.name}-${one}`}>
            {widenings === undefined ? (
              <p className="honest">
                It refers to <code>{one}</code>, which the project has: it is left as it is.
              </p>
            ) : widened?.added != null ? (
              <p className="honest">
                It refers to <code>{one}</code>, which is granted to {widened.granted}: it is left
                as it is, and the {by} grants it to {widened.added} too.
              </p>
            ) : (
              <p className="honest">
                It refers to <code>{one}</code>, which its chats there have already: it is left as
                it is.
              </p>
            )}
            {widened?.turned_off.map((ws) => (
              <p key={ws} className="honest">
                {ws} turned <code>{one}</code> off, so its chats get {skill.name} without it.
              </p>
            ))}
          </div>
        );
      })}
    </>
  );
}

/** A review's skill, as the name-taken step asks of it: by its name, named unless another
 *  brings it along. */
function taking(skill: ReviewSkill): Taking {
  return {
    key: skill.name,
    name: skill.name,
    clash: skill.clash,
    named: skill.brought_by === null,
  };
}

/** **The choices a review's name clashes wait for** (ADR 0100, amended 2026-11-01), in the
 *  install's words, and the renames Install hands the core. */
function useClashes(skills: readonly ReviewSkill[], onSkip?: (name: string) => void) {
  const taken = useNameTaken(skills.map(taking), INSTALL_WORDS, onSkip);
  return {
    renames: taken.renames.map(({ key, to }) => ({ from: key, to })),
    why: taken.why,
    choice: (skill: ReviewSkill, busy: boolean) => taken.choice(taking(skill), busy),
  };
}

/** The grant an install starts with: chats at the project's root alone (ADR 0100 §2). */
const ROOT: SkillGrant = { to: "root" };

/** Whether an install at `level` is granted: one into the project's shared skills alone. */
function grantedAt(level: SkillLevel): boolean {
  return level.at === "project" && !level.local;
}

/**
 * **Where an install reaches** (#4185, ADR 0100 §2): the grant picked in its review, the root's
 * until the person picks another, at the project level alone; and what it asks of the project
 * skills `review` relies on (#4172), asked again each time the grant changes, never the source.
 * Install waits for that answer, so what it widens is shown before it is pressed.
 */
function useInstallGrant(plane: string, level: SkillLevel, review: InstallReview | undefined) {
  const [grant, setGrant] = useState<SkillGrant>(ROOT);
  const asks = grantedAt(level);
  const already = [...new Set(review?.skills.flatMap((skill) => skill.already) ?? [])];
  // Nothing beyond the root is widened, so only a grant past it asks.
  const asked = review !== undefined && asks && grant.to !== "root" && already.length > 0;
  const { read, again } = useRead(
    asked
      ? `${JSON.stringify(level)}\u0000${JSON.stringify(grant)}\u0000${already.join("\u0000")}`
      : undefined,
    () => commands.skillInstallWidenings(plane, level, grant, already),
  );
  return {
    /** The grant Install hands the core: none where it is not a project install. */
    grant: asks ? grant : null,
    picked: grant,
    asks,
    setGrant,
    /** What it widens; none while it is read, or where it could not be. */
    widenings: asked ? read?.data : [],
    /** Why Install waits on it, if it does. */
    why: !asked
      ? undefined
      : read === undefined
        ? "Where it reaches is being read."
        : read.refused !== undefined
          ? "Where it reaches could not be read."
          : undefined,
    read: asked ? read : undefined,
    again,
  };
}

/** The grant row of an install review at the project level, and why what it widens was unread. */
function InstallGrant({
  label,
  workspaces,
  busy,
  reach,
}: {
  /** The picker's name: "Where deploy will reach". */
  label: string;
  workspaces: readonly string[];
  busy: boolean;
  reach: ReturnType<typeof useInstallGrant>;
}) {
  if (!reach.asks) return null;
  return (
    <>
      <SettingRow
        label="Reaches"
        grouped
        help="A project skill reaches only the chats its grant names. Change it afterwards from the Library."
        control={() => (
          <GrantPicker
            label={label}
            workspaces={workspaces}
            now={reach.picked}
            disabled={busy}
            onPick={reach.setGrant}
          />
        )}
      />
      {reach.read?.refused !== undefined && (
        <NotRead
          what="where the install reaches"
          why={reach.read.refused}
          onAgain={reach.again}
          testid="install-reach-unread"
          size="sm"
        />
      )}
    </>
  );
}

/** One skill of a review: what it adds first, then every file under its mark, each readable.
 *  In a review of many (#4024) its box to leave it out comes first, and its files are folded
 *  under one line, read when it is unfolded. */
function SkillReviewed({
  skill,
  pick,
  folded = false,
  widenings = [],
  by = "install",
  relies = true,
  clash,
}: {
  skill: ReviewSkill;
  /** The choice its name's clash waits for, where it has one (ADR 0100, amended 2026-11-01). */
  clash?: ReactNode;
  /** Its box in a review of many: ticked, to untick and leave it out. */
  pick?: ReactNode;
  /** Its files under one line, drawn only once it is unfolded. */
  folded?: boolean;
  /** What the change asks of the project skills it relies on (#4172, #4186); none while it is
   *  not known. */
  widenings?: readonly SkillWidening[] | undefined;
  /** The change, as its lines name it. */
  by?: Change;
  /** Whether it says what it refers to and leaves as it is: not where the page said so above. */
  relies?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const files = (
    <div className="skill-review-files" role="group" aria-label={`Files of ${skill.name}`}>
      {skill.files.map((one) => (
        <Disclosure
          key={one.path}
          size="sm"
          label={`Show ${one.path}`}
          data-testid={`file-${one.path}`}
          trail={one.risky ? LOOK_CLOSELY : <Badge variant="ok">Plain</Badge>}
        >
          <pre className="skill-review-file" data-testid="skill-review-file">
            {one.text ?? "This file is not text, so it is not shown."}
          </pre>
        </Disclosure>
      ))}
    </div>
  );
  return (
    <section
      className="skill-review"
      aria-label={`Review of ${skill.name}`}
      data-testid={`reviewed-${skill.name}`}
    >
      {pick}
      <h3 className="ui-text-strong">
        <code>{skill.name}</code> {skill.description}
      </h3>
      {skill.brought_by !== null && (
        <p className="honest">
          {skill.brought_by_hint
            ? `Comes along by a hint: ${skill.brought_by} names it bare.`
            : `Comes along: ${skill.brought_by} refers to it.`}
        </p>
      )}
      {clash}
      {skill.notes.map((line) => (
        <p key={line} className="honest" data-testid={`note-${skill.name}`}>
          {line}
        </p>
      ))}
      {relies && <Relies skill={skill} widenings={widenings} by={by} />}
      <h4 className="ui-text-small ui-text-strong">What it adds</h4>
      <Summary summary={skill.summary} testid={`summary-${skill.name}`} />
      {skill.grade && <SourceGrade grade={skill.grade} testid={`grade-${skill.name}`} />}
      {skill.lint.map((line) => (
        <p key={line} className="honest">
          {line}
        </p>
      ))}
      {folded ? (
        <Disclosure
          size="sm"
          label={`Its files (${skill.files.length})`}
          isExpanded={open}
          onExpandedChange={setOpen}
          data-testid={`files-${skill.name}`}
          trail={skill.files.some((one) => one.risky) ? LOOK_CLOSELY : undefined}
        >
          {open && files}
        </Disclosure>
      ) : (
        <>
          <h4 className="ui-text-small ui-text-strong">Its files</h4>
          {files}
        </>
      )}
      {skill.left_out.length > 0 && (
        <ul className="honest" aria-label={`Not installed from ${skill.name}`}>
          {skill.left_out.map((one) => (
            <li key={one.path}>
              Not installed: <code>{one.path}</code>, {one.said}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

/** A skill only a hint brings that the person left out of an install, and the skill that names
 *  it bare (#5874). */
type HintLeftOut = { name: string; by: string };

/** Why a skill that comes along only by a hint may be left out: `by`, which names it, runs
 *  without it. */
function runsWithout(by: string): string {
  return `${by} only names it bare, so it runs without it.`;
}

/** What a skill that comes along only by a hint says under its box (#5874, `prototype/skill-hints`
 *  A): the skill that names it runs without it. */
export function hintKeptSaid(by: string): string {
  return `${runsWithout(by)} Untick it to leave it out.`;
}

/**
 * **The skills only a hint brings, left out of an install** (#5874): `without`, which the person
 * unticked, as `by` says which skill named each. Ticking one puts it back, and the review is read
 * again with it.
 */
export function useHintsLeftOut() {
  const [without, setWithout] = useState<readonly HintLeftOut[]>([]);
  return {
    names: without.map((one) => one.name),
    leftOut: without,
    leave: (skill: ReviewSkill) => {
      if (skill.brought_by === null || without.some((one) => one.name === skill.name)) return;
      setWithout([...without, { name: skill.name, by: skill.brought_by }]);
    },
    keep: (name: string) => setWithout(without.filter((one) => one.name !== name)),
  };
}

/** **A box for a skill that comes along** (#5874): ticked; one a reference brings is out of reach
 *  while the skill that refers to it is installed, one only a hint brings may be unticked. */
function ComesAlongPick({
  skill,
  busy,
  onLeave,
}: {
  skill: ReviewSkill;
  busy: boolean;
  onLeave: () => void;
}) {
  if (skill.brought_by === null) return null;
  return (
    <Checkbox
      isSelected
      isDisabled={!skill.brought_by_hint || busy}
      tooltip={
        !skill.brought_by_hint
          ? `It comes along while ${skill.brought_by} is installed.`
          : busy
            ? BUSY
            : undefined
      }
      description={skill.brought_by_hint ? hintKeptSaid(skill.brought_by) : undefined}
      onChange={onLeave}
      data-testid={`keep-${skill.name}`}
    >
      Install {skill.name}
      {skill.summary.marked > 0 &&
        ` (${counted(skill.summary.marked, "risky item", "risky items")})`}
    </Checkbox>
  );
}

/** Of the skills only a hint brought that the person left out, those not in `review` after all:
 *  one a reference brings is in it, and is not left out. */
function hintsShown(leftOut: readonly HintLeftOut[], review: readonly ReviewSkill[] | undefined) {
  return leftOut.filter((one) => !review?.some((skill) => skill.name === one.name));
}

/** **The skills only a hint brought, left out by the person** (#5874), each to tick back in. */
function HintsLeftOut({
  shown,
  busy,
  onKeep,
}: {
  shown: readonly HintLeftOut[];
  busy: boolean;
  onKeep: (name: string) => void;
}) {
  return (
    <>
      {shown.map((one) => (
        <Checkbox
          key={one.name}
          isSelected={false}
          isDisabled={busy}
          tooltip={busy ? BUSY : undefined}
          description={runsWithout(one.by)}
          onChange={() => onKeep(one.name)}
          data-testid={`hint-left-out-${one.name}`}
        >
          Install {one.name}
        </Checkbox>
      ))}
    </>
  );
}

/** **The install review**: the pinned commit, each skill with its marks and its files, where it
 *  lands, and Install fixed at the foot. */
function InstallReviewPage({
  plane,
  source,
  name,
  levels,
  workspaces,
  start,
  busy,
  onCancel,
  onInstall,
}: {
  plane: string;
  source: StudioSource;
  name: string;
  levels: readonly StudioLevel[];
  workspaces: readonly string[];
  start: SkillLevel;
  busy: boolean;
  onCancel: () => void;
  onInstall: (
    review: InstallReview,
    level: SkillLevel,
    grant: SkillGrant | null,
    renames: SkillRename[],
  ) => void;
}) {
  const [level, setLevel] = useState<SkillLevel>(start);
  const hints = useHintsLeftOut();
  // Read again where it lands changes: a skill it refers to that the level holds already is
  // left as it is, not brought along (#4032); and as a skill only a hint brings is unticked or
  // ticked again (#5874).
  const { read, again } = useRead(
    `${source.key}\u0000${name}\u0000${JSON.stringify(level)}\u0000${hints.names.join("\u0000")}`,
    () => reviewInstall(plane, source, [name], level, [...hints.names]),
  );
  const picker = picking(
    levels.map((one) => one.level),
    (one) => labelOf(levels, one),
    sameLevel,
    level,
  );
  const review = read?.data;
  const reach = useInstallGrant(plane, level, review);
  const clashes = useClashes(review?.skills ?? []);
  const risky = review?.skills.reduce((n, skill) => n + skill.summary.marked, 0) ?? 0;
  const why =
    read === undefined
      ? "The review is being read."
      : review === undefined
        ? "The review could not be read."
        : busy
          ? BUSY
          : (clashes.why ?? reach.why);
  return (
    <ReviewPage
      label={`Install ${name} from ${source.label}`}
      data-testid="install-review"
      summary="Nothing is installed until you press Install."
      onCancel={onCancel}
      main={{
        children: "Install",
        byReturn: false,
        isDisabled: why !== undefined,
        tooltip: why,
        onPress: () => {
          if (review !== undefined) onInstall(review, level, reach.grant, clashes.renames);
        },
      }}
    >
      <h2 className="ui-text-strong">
        Install <code>{name}</code> from {source.label}
      </h2>
      <SettingRow
        label="Lands in"
        grouped
        help={`It lands in the ${labelOf(levels, level)} skills.`}
        control={(ids) => (
          <Choice
            kind="radio"
            ids={ids}
            options={picker.options}
            value={picker.value}
            disabled={busy}
            onValueChange={(to) => {
              const chosen = picker.chosen(to);
              if (chosen !== undefined) setLevel(chosen);
            }}
          />
        )}
      />
      <InstallGrant
        label={`Where ${name} will reach`}
        workspaces={workspaces}
        busy={busy}
        reach={reach}
      />
      <Held read={read} what={`the review of ${name}`} again={again}>
        {(data) => (
          <>
            <p className="honest" data-testid="install-commit">
              You are reviewing {source.label} at {pinWord(source)} <code>{data.commit.short}</code>
              : {counted(data.skills.length, "skill", "skills")}
              {risky > 0 && `, ${counted(risky, "risky item", "risky items")} marked`}. What you
              install stays pinned to this {pinWord(source)}; a newer one is offered later, and
              changes nothing until you accept it. The review is read from the files: a script can
              do more when it runs, and the chat&apos;s sandbox bounds that. Installing copies all
              of them or none.
            </p>
            {data.skills.map((skill) => (
              <SkillReviewed
                key={skill.name}
                skill={skill}
                widenings={reach.widenings}
                clash={clashes.choice(skill, busy)}
                pick={
                  <ComesAlongPick skill={skill} busy={busy} onLeave={() => hints.leave(skill)} />
                }
              />
            ))}
          </>
        )}
      </Held>
      {hintsShown(hints.leftOut, review?.skills).length > 0 && (
        <section aria-labelledby="install-left-out" className="skill-review">
          <h3 id="install-left-out" className="ui-text-small ui-text-strong">
            Left out of this install
          </h3>
          <HintsLeftOut
            shown={hintsShown(hints.leftOut, review?.skills)}
            busy={busy}
            onKeep={hints.keep}
          />
        </section>
      )}
    </ReviewPage>
  );
}

/**
 * **Install all…, the skills to tick** (#4024, decisions 1 and 2): every skill of the source at
 * its newest commit, each one not installed yet ticked, to untick and narrow. One installed is
 * greyed, its box out of reach, marked Installed with See it in Library; one whose update waits
 * says so, and its update stays on Review update, never in this install. Review goes on to the
 * one review of those ticked.
 */
function ChooseSkillsPage({
  plane,
  source,
  updates,
  changed,
  onCancel,
  onOpenSkill,
  onUpdate,
  onReview,
  kept,
}: {
  plane: string;
  source: StudioSource;
  updates: SkillUpdates | undefined;
  changed: number;
  /** What was ticked when the person came back from the review, kept as they left it. */
  kept?: readonly string[];
  onCancel: () => void;
  onOpenSkill: (name: string) => void;
  onUpdate: (name: string) => void;
  onReview: (names: string[]) => void;
}) {
  const key = source.key;
  const { read, again } = useRead(`${key}\u0000${changed}`, () => browseSource(plane, source));
  const skills = read?.data?.skills ?? [];
  const open = skills.filter((skill) => skill.installed.length === 0).map((skill) => skill.name);
  // Every skill not installed yet, ticked, until the person unticks one (decision 1).
  const [ticked, setTicked] = useState<ReadonlySet<string> | undefined>(
    kept === undefined ? undefined : new Set(kept),
  );
  const chosen = ticked ?? new Set(open);
  const names = open.filter((name) => chosen.has(name));
  const why =
    read === undefined
      ? "Its skills are being read."
      : read.data === undefined
        ? "Its skills could not be read."
        : names.length === 0
          ? "Tick at least one skill."
          : undefined;
  return (
    <ReviewPage
      label={`Install all from ${source.label}`}
      data-testid="install-all-choose"
      summary="Nothing is installed until you review them and press Install."
      onCancel={onCancel}
      main={{
        children:
          names.length === 0 ? "Review" : `Review ${counted(names.length, "skill", "skills")}`,
        byReturn: false,
        isDisabled: why !== undefined,
        tooltip: why,
        onPress: () => onReview(names),
      }}
    >
      <h2 className="ui-text-strong">Install all from {source.label}</h2>
      <Held read={read} what={source.label} again={again}>
        {(data) => (
          <>
            <p className="honest" data-testid="install-all-lead">
              Every skill not installed yet is ticked; untick one to leave it out. Those ticked go
              through one review, and install together as one change, pinned to commit{" "}
              <code>{data.commit.short}</code>.
            </p>
            <List
              aria-label={`Skills to install from ${source.label}`}
              selectionMode="multiple"
              // An installed skill's box is out of reach; its buttons are not.
              disabledBehavior="selection"
              disabledKeys={data.skills
                .filter((skill) => skill.installed.length > 0)
                .map((skill) => skill.name)}
              selectedKeys={chosen}
              onSelectionChange={(keys) =>
                setTicked(
                  new Set(
                    keys === "all" ? open : [...keys].map(String).filter((k) => open.includes(k)),
                  ),
                )
              }
            >
              {data.skills.map((skill) => {
                const row = {
                  installed: skill.installed.length > 0,
                  update: offerFor(updates, key, skill.name),
                  marks: skill.marks ?? [],
                };
                return (
                  <ListRow
                    key={skill.name}
                    id={skill.name}
                    textValue={skill.name}
                    data-testid={`choose-${skill.name}`}
                    data-installed={row.installed || undefined}
                  >
                    <RowLead>
                      <Checkbox
                        slot="selection"
                        aria-label={`Install ${skill.name}`}
                        tooltip={row.installed ? "It is installed already." : undefined}
                      />
                    </RowLead>
                    {/* Installed: greyed, its words stepped back to the meta tier (decision 2). */}
                    <RowLabel className={row.installed ? "ui-text-meta" : undefined}>
                      <code>{skill.name}</code>
                    </RowLabel>
                    <RowTrail>
                      {row.update !== undefined ? (
                        <Badge variant="accent">Update waiting</Badge>
                      ) : (
                        row.installed && <Badge variant="ok">Installed</Badge>
                      )}
                      {!row.installed &&
                        row.marks.map((mark) => (
                          <Badge key={mark} variant="waiting">
                            {mark}
                          </Badge>
                        ))}
                      {row.update !== undefined ? (
                        <Button
                          size="sm"
                          aria-label={`Review update: ${skill.name}`}
                          onPress={() => onUpdate(skill.name)}
                        >
                          Review update
                        </Button>
                      ) : (
                        row.installed && (
                          <Button
                            size="sm"
                            aria-label={`See it in Library: ${skill.name}`}
                            onPress={() => onOpenSkill(skill.name)}
                          >
                            See it in Library
                          </Button>
                        )
                      )}
                    </RowTrail>
                    <RowBelow clamp={2}>
                      {skill.description}
                      {row.installed && ` · installed: ${skill.installed.join(", ")}`}
                      {!row.installed &&
                        skill.marks === null &&
                        " · its files are read when you review it"}
                    </RowBelow>
                  </ListRow>
                );
              })}
            </List>
          </>
        )}
      </Held>
    </ReviewPage>
  );
}

/** The first part of an install in two, as a sentence names it: "the first 12 skills". */
function firstPart(n: number): string {
  return n === 1 ? "the first skill" : `the first ${n} skills`;
}

/** **What an install would cost the studio's chats** (#5355): their budget on each program,
 *  whose chats they are, and Make room. */
export type InstallRoom = {
  workspace: string | null;
  persona: string | null;
  budget: readonly StudioBudget[];
  /** Opens the Library's Select, least used first. */
  onMakeRoom: () => void;
};

/**
 * **An install past the budget** (#5355): which programs these skills would take past the most
 * skills a chat lists, counted as the core counts a chat's list now (`skill_budget_preview` at
 * the numbers in force), and Make room…. Nothing is drawn while it fits.
 */
function InstallOver({
  plane,
  room,
  adding,
}: {
  plane: string;
  room: InstallRoom;
  adding: number;
}) {
  const { read } = useRead(
    JSON.stringify([room.workspace, room.persona, room.budget.map((one) => one.key)]),
    async () => ({
      status: "ok" as const,
      data: await Promise.all(
        room.budget.map(async (program) => {
          const answer = await commands.skillBudgetPreview(
            plane,
            room.workspace,
            room.persona,
            program.key,
            program.skills_here,
            program.chars_here,
          );
          return answer.status === "ok"
            ? { program, counted: answer.data }
            : { program, refused: answer.error };
        }),
      ),
    }),
  );
  const programs = read?.data ?? [];
  const over = installGoesOver(
    programs.flatMap((one) =>
      one.counted === undefined ? [] : [{ program: one.program, counted: one.counted }],
    ),
    adding,
  );
  // What could not be worked out is said, so it never reads as fitting.
  const unknown = programs.flatMap((one) =>
    one.refused !== undefined
      ? [
          `purlis could not work out whether this goes past ${one.program.program}'s skill budget: ${one.refused}`,
        ]
      : [],
  );
  if (over.length + unknown.length === 0) return null;
  return (
    <section
      aria-labelledby="install-all-over-head"
      className="skill-review"
      data-testid="install-all-over"
    >
      <h3 id="install-all-over-head" className="ui-text-small ui-text-strong">
        Past the skill budget
      </h3>
      {[...over, ...unknown].map((line) => (
        <p key={line} className="honest">
          {line}
        </p>
      ))}
      {over.length > 0 && (
        <p className="honest">
          Past it, the router moves what it can into an index skill. Make room first, or install
          them and choose after.
        </p>
      )}
      {over.length > 0 && (
        <ButtonRow size="sm">
          <Button onPress={room.onMakeRoom}>Make room…</Button>
        </ButtonRow>
      )}
    </section>
  );
}

/** How many risky items `review` marks, over all its skills. */
function riskyIn(review: InstallReview): number {
  return review.skills.reduce((n, skill) => n + skill.summary.marked, 0);
}

/**
 * **Install all…, the one review** (#4024, decisions 3 to 7): where they land, chosen once at
 * the top; the pinned commit; then each skill with its box ticked, what it adds with the risky
 * items marked, and its files read when unfolded; the skills the chosen ones refer to come along,
 * marked, their boxes following the one that brought them. Unticking one reviews the rest again,
 * so Install installs exactly what the page shows, as one change. Past what one read of the
 * source may take, it says so and offers the first part.
 */
function InstallSetReviewPage({
  plane,
  source,
  named,
  room,
  levels,
  workspaces,
  start,
  busy,
  onCancel,
  onInstall,
}: {
  plane: string;
  source: StudioSource;
  /** The skills ticked on the list, in its order. */
  named: readonly string[];
  room?: InstallRoom;
  levels: readonly StudioLevel[];
  workspaces: readonly string[];
  start: SkillLevel;
  busy: boolean;
  onCancel: () => void;
  onInstall: (
    review: InstallReview,
    level: SkillLevel,
    grant: SkillGrant | null,
    renames: SkillRename[],
  ) => void;
}) {
  // Those still in this install: unticking one here leaves it out and reads the review again.
  const [names, setNames] = useState<readonly string[]>(named);
  const [level, setLevel] = useState<SkillLevel>(start);
  const hints = useHintsLeftOut();
  // Nothing is asked while nothing is ticked. Read again where they land changes: a skill one
  // refers to that the level holds already is left as it is (#4032); and as a skill only a hint
  // brings is unticked or ticked again (#5874).
  const { read, again } = useRead(
    names.length === 0
      ? undefined
      : `${source.key}\u0000${JSON.stringify(level)}\u0000${names.join("\u0000")}\u0001${hints.names.join("\u0000")}`,
    () => reviewInstallSet(plane, source, [...names], level, [...hints.names]),
  );
  const picker = picking(
    levels.map((one) => one.level),
    (one) => labelOf(levels, one),
    sameLevel,
    level,
  );
  const answer: InstallSetReview | undefined = read?.data;
  const review = answer?.kind === "review" ? answer.review : undefined;
  const reach = useInstallGrant(plane, level, review);
  const clashes = useClashes(review?.skills ?? [], (name) =>
    setNames(names.filter((one) => one !== name)),
  );
  // A skill left out that another brings along is in the review, and is not listed as left out.
  const leftOut = named.filter(
    (name) => !names.includes(name) && !review?.skills.some((one) => one.name === name),
  );
  const narrow = (to: readonly string[]) => setNames(named.filter((name) => to.includes(name)));
  const hintsLeft = hintsShown(hints.leftOut, review?.skills);
  const why =
    names.length === 0
      ? "Tick at least one skill."
      : read === undefined
        ? "The review is being read."
        : answer === undefined
          ? "The review could not be read."
          : review === undefined
            ? "It is more than one review can read: install it in two parts."
            : review.skills.length === 0
              ? `Every skill ticked is in the ${labelOf(levels, level)} skills already.`
              : busy
                ? BUSY
                : (clashes.why ?? reach.why);
  const risky = review === undefined ? 0 : riskyIn(review);
  return (
    <ReviewPage
      label={`Install all from ${source.label}`}
      data-testid="install-all-review"
      summary="Nothing is installed until you press Install."
      onCancel={onCancel}
      main={{
        children: "Install",
        byReturn: false,
        isDisabled: why !== undefined,
        tooltip: why,
        onPress: () => {
          if (review !== undefined) onInstall(review, level, reach.grant, clashes.renames);
        },
      }}
    >
      <h2 className="ui-text-strong">
        {review !== undefined && review.skills.length === 0
          ? `Nothing to install from ${source.label}`
          : `Install ${counted(review?.skills.length ?? names.length, "skill", "skills")} from ${source.label}`}
      </h2>
      <SettingRow
        label="Lands in"
        grouped
        help={`They all land in the ${labelOf(levels, level)} skills. Move one afterwards from the Library.`}
        control={(ids) => (
          <Choice
            kind="radio"
            ids={ids}
            options={picker.options}
            value={picker.value}
            disabled={busy}
            onValueChange={(to) => {
              const chosen = picker.chosen(to);
              if (chosen !== undefined) setLevel(chosen);
            }}
          />
        )}
      />
      <InstallGrant
        label="Where they will reach"
        workspaces={workspaces}
        busy={busy}
        reach={reach}
      />
      {names.length === 0 ? (
        <EmptyState
          headline="Every skill is left out"
          body="Tick one below to review it, or go back to the list."
          variant="panel"
          testid="install-all-none"
        />
      ) : (
        <Held read={read} what="the review of these skills" again={again}>
          {(data) =>
            data.kind === "too-much" ? (
              <EmptyState
                headline="These skills are more than one review can read"
                body={
                  data.fits.length === 0
                    ? `${data.why}. Leave some out, and install the rest after.`
                    : `${data.why}. Install them in two parts: ${firstPart(data.fits.length)} now, then the other ${data.rest.length} with Install all… again.`
                }
                variant="panel"
                role="status"
                testid="install-all-too-much"
                action={
                  data.fits.length === 0 ? (
                    <Button size="sm" onPress={onCancel}>
                      Back to the list
                    </Button>
                  ) : (
                    <Button
                      size="sm"
                      variant="primary"
                      // Those there already stay named, so the next review says so again.
                      onPress={() => narrow([...data.fits, ...data.there])}
                    >
                      Review {firstPart(data.fits.length)}
                    </Button>
                  )
                }
              />
            ) : (
              <>
                <p className="honest" data-testid="install-commit">
                  You are reviewing {source.label} at {pinWord(source)}{" "}
                  <code>{data.review.commit.short}</code>:{" "}
                  {counted(data.review.skills.length, "skill", "skills")}
                  {risky > 0 && `, ${counted(risky, "risky item", "risky items")} marked`}. Untick a
                  skill to leave it out. What you install stays pinned to this {pinWord(source)}.
                  The review is read from the files: a script can do more when it runs, and the
                  chat&apos;s sandbox bounds that. Installing copies all of them or none.
                </p>
                {room !== undefined && data.review.skills.length > 0 && (
                  <InstallOver plane={plane} room={room} adding={data.review.skills.length} />
                )}
                {data.review.skills.map((skill) => (
                  <SkillReviewed
                    key={skill.name}
                    skill={skill}
                    folded
                    widenings={reach.widenings}
                    clash={clashes.choice(skill, busy)}
                    pick={
                      skill.brought_by !== null ? (
                        <ComesAlongPick
                          skill={skill}
                          busy={busy}
                          onLeave={() => hints.leave(skill)}
                        />
                      ) : (
                        <Checkbox
                          isSelected
                          isDisabled={busy}
                          tooltip={busy ? BUSY : undefined}
                          onChange={() => narrow(names.filter((name) => name !== skill.name))}
                          data-testid={`keep-${skill.name}`}
                        >
                          Install {skill.name}
                          {skill.summary.marked > 0 &&
                            ` (${counted(skill.summary.marked, "risky item", "risky items")})`}
                        </Checkbox>
                      )
                    }
                  />
                ))}
                {data.there.length > 0 && (
                  <section aria-labelledby="install-all-there" className="skill-review">
                    <h3 id="install-all-there" className="ui-text-small ui-text-strong">
                      There already
                    </h3>
                    <p className="honest">
                      {data.there.length === 1
                        ? "Chats there have this one already, so it is left as it is."
                        : "Chats there have these already, so they are left as they are."}
                    </p>
                    {data.there.map((name) => (
                      <Checkbox
                        key={name}
                        isSelected={false}
                        isDisabled
                        tooltip={`${name} is there already.`}
                        data-testid={`there-${name}`}
                      >
                        Install {name}
                      </Checkbox>
                    ))}
                  </section>
                )}
              </>
            )
          }
        </Held>
      )}
      {(leftOut.length > 0 || hintsLeft.length > 0) && (
        <section aria-labelledby="install-all-left-out" className="skill-review">
          <h3 id="install-all-left-out" className="ui-text-small ui-text-strong">
            Left out of this install
          </h3>
          <HintsLeftOut shown={hintsLeft} busy={busy} onKeep={hints.keep} />
          {leftOut.map((name) => (
            <Checkbox
              key={name}
              isSelected={false}
              isDisabled={busy}
              tooltip={busy ? BUSY : undefined}
              onChange={() => narrow([...names, name])}
              data-testid={`left-out-${name}`}
            >
              Install {name}
            </Checkbox>
          ))}
        </section>
      )}
    </ReviewPage>
  );
}

/** What `grant` reaches, inside a sentence: "every workspace", "the root and ops". */
function reachSaid(grant: SkillGrant): string {
  if (grant.to === "only") return `the root and ${grant.workspaces.join(", ")}`;
  return grant.to === "all" ? "every workspace" : "the root alone";
}

/** Whether an update's review says where it reaches (#4186): a skill it brings along lands with
 *  its grant, or a project skill it relies on is widened or turned off somewhere it reaches. */
function reaches(update: UpdateReview): boolean {
  return (
    (update.grant !== null && update.brought.length > 0) ||
    update.widenings.some((one) => update.skill.already.includes(one.name))
  );
}

/** **The update review**: what changes, the source's diff, where it reaches, the edits made
 *  here since the install, then Accept update or Not now fixed at the foot. */
function UpdateReviewPage({
  plane,
  at,
  offer,
  updatesRead,
  busy,
  onCancel,
  onAccept,
}: {
  plane: string;
  at: SourcesAt & { at: "update" };
  /** The update offered, or none where there is no longer one (it was accepted elsewhere). */
  offer: SkillUpdateOffer | undefined;
  /** Whether the updates have been read: until they are, the offer is not known yet. */
  updatesRead: boolean;
  busy: boolean;
  onCancel: () => void;
  onAccept: (offer: SkillUpdateOffer, review: UpdateReview) => void;
}) {
  const { read, again } = useRead(
    offer === undefined ? undefined : `${at.source}\u0000${at.skill}\u0000${offer.newer.id}`,
    // Never asked without an offer (its key is none then); the guard is for the type alone.
    () =>
      offer === undefined
        ? Promise.resolve({ status: "error" as const, error: "There is no update of it." })
        : reviewUpdate(plane, offer),
  );
  const review = read?.data;
  const why =
    offer === undefined
      ? "There is no update of it waiting."
      : read === undefined
        ? "The review is being read."
        : review === undefined
          ? "The review could not be read."
          : busy
            ? BUSY
            : undefined;
  let body: ReactNode;
  if (offer === undefined)
    body = updatesRead ? (
      <EmptyState
        headline={`No update of ${at.skill} is waiting`}
        body="It was accepted, or its source has nothing newer now."
        variant="panel"
        testid="update-none"
      />
    ) : (
      <EmptyState headline="Reading the updates…" variant="panel" role="status" />
    );
  else
    body = (
      <Held read={read} what={`the update of ${at.skill}`} again={again}>
        {(data) => (
          <>
            <Facts aria-label={`The update of ${data.name}`}>
              <Fact label="From">{at.label}</Fact>
              <Fact label="Pinned now">
                <code>{data.pinned.short}</code>
              </Fact>
              <Fact label="Newer">
                <code>{data.newer.short}</code>
              </Fact>
            </Facts>
            {!data.from_pin && (
              <p className="honest">
                {offer.source.kind === "extension"
                  ? "This compares the extension's newer revision with the copy here."
                  : "The pinned commit is no longer in the source, so this compares with the copy here."}
              </p>
            )}
            <section aria-labelledby="update-what" className="skill-review">
              <h3 id="update-what" className="ui-text-strong">
                What changes
              </h3>
              {data.added.empty && data.removed.empty ? (
                <p className="honest" data-testid="update-same">
                  What it adds stays the same: no script, host or command comes or goes.
                </p>
              ) : (
                <>
                  <h4 className="ui-text-small ui-text-strong">New in what it adds</h4>
                  <Summary summary={data.added} testid="update-added" />
                  <h4 className="ui-text-small ui-text-strong">Gone from what it adds</h4>
                  <Summary summary={data.removed} testid="update-removed" />
                </>
              )}
              {data.skill.grade && <SourceGrade grade={data.skill.grade} testid="update-grade" />}
            </section>
            {reaches(data) && (
              <section aria-labelledby="update-reach" className="skill-review">
                <h3 id="update-reach" className="ui-text-strong">
                  Where it reaches
                </h3>
                {data.grant !== null && data.brought.length > 0 && (
                  <p className="honest" data-testid="update-brought-grant">
                    {data.brought.length === 1
                      ? `${data.brought[0].name}, which comes along, reaches`
                      : "What comes along reaches"}{" "}
                    {reachSaid(data.grant)}, as {data.name} does.
                  </p>
                )}
                <Relies skill={data.skill} widenings={data.widenings} by="update" />
              </section>
            )}
            <section aria-labelledby="update-source" className="skill-review">
              <h3 id="update-source" className="ui-text-strong">
                The source&apos;s change
              </h3>
              <Changes files={data.files} open={data.files.length === 1} />
            </section>
            {data.edited.length > 0 && (
              <section aria-labelledby="update-yours" className="skill-review">
                <h3 id="update-yours" className="ui-text-strong">
                  Your edits since the install
                </h3>
                <p className="honest" data-testid="update-edited">
                  Accepting replaces these: {data.edited.join(", ")}
                </p>
                <Changes files={data.local_edits} />
              </section>
            )}
            <Disclosure label={`All of ${data.name} at ${data.newer.short}`}>
              <SkillReviewed
                skill={data.skill}
                widenings={data.widenings}
                by="update"
                relies={!reaches(data)}
              />
            </Disclosure>
            {data.brought.map((skill) => (
              <SkillReviewed
                key={skill.name}
                skill={skill}
                widenings={data.widenings}
                by="update"
              />
            ))}
          </>
        )}
      </Held>
    );
  return (
    <ReviewPage
      label={`Update ${at.skill}`}
      data-testid="update-review"
      summary="Chats keep the current version until you accept."
      onCancel={onCancel}
      cancel={{ children: "Not now" }}
      main={{
        children: "Accept update",
        byReturn: false,
        isDisabled: why !== undefined,
        tooltip: why,
        onPress: () => {
          if (offer !== undefined && review !== undefined) onAccept(offer, review);
        },
      }}
    >
      <h2 className="ui-text-strong">
        Update <code>{at.skill}</code>
      </h2>
      {body}
    </ReviewPage>
  );
}
