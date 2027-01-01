// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { memo, useCallback, useMemo, type ComponentProps, type ReactNode } from "react";
import type { NeedsApproval, NotStarted, OpenChat, PlaneId, SavedRecord, Shown } from "./bindings";
import { Notice, NoticeInCentre, NoticeOf } from "./Notice";
import { InboxAlerts, type WindowAlerts } from "./InboxAlerts";
import { ReportDraftNotices, type SentDraft } from "./ReportDraftNotices";
import { DoctorNotices, type useDoctor } from "./Doctor";
import { StaleCloneNotices, type useStaleClones } from "./StaleCloneNotices";
import { LowDiskNotices, type LowDiskLines } from "./LowDiskNotices";
import { CloneVouchNotices } from "./CloneVouchNotice";
import { ForgeReplacedNotice } from "./ForgeReplacedNotice";
import { HomeWaitsNotice } from "./HomeWaitsNotice";
import { BrowsersAtQuitNotice } from "./BrowsersAtQuitNotice";
import { OfferNotices, type OfferOpening, OfferOpeningContext } from "./ViewOpen";
import { AwaySummary, type useAwaySummary } from "./AwaySummary";
import { SandboxChangedNotice, type useOlderSandbox } from "./SandboxChanged";
import { SandboxOffer } from "./SandboxOffer";
import { RunnerGoneNotice } from "./RunnerGoneNotice";
import { FreshRunnerKeptNotice } from "./FreshRunnerKeptNotice";
import { QueuedMergeUnreadNotice } from "./QueuedMergeUnreadNotice";
import { RunnerKeyChangedNotice } from "./RunnerKeyChangedNotice";
import { RunnerLinkDownNotice } from "./RunnerLinkDownNotice";
import { ProjectExpectsNotice } from "./ProjectExpectsNotice";
import { TeamSandboxOffNotice } from "./TeamSandboxOffNotice";
import { ProjectPolicyNotice } from "./ProjectPolicyNotice";
import { PrerequisiteDialog } from "./PrerequisiteDialog";
import { PolicyWatchAnnounced } from "./PolicyWatchAnnounced";
import { PersonaAnswersUnreadNotice } from "./PersonaAnswersUnreadNotice";
import { PersonaHostsNotice } from "./PersonaHostsNotice";
import {
  ChatNotices,
  type ByHandNote,
  type RestartAct,
  type RestartSaid,
  type StartNotes,
} from "./ChatNotices";
import { type HeldBlock, type useSandboxBlocks } from "./sandboxBlocks";
import { checkPool } from "./pools";
import { useDismissals } from "./dismissals";
import { useAboutThisMachine } from "./windowprefs";
import { reportSentKey, type useInboxUpdates } from "./inboxUpdates";
import { sessionTitle, sessionView } from "./sessions";
import { dormantCause, dormantSays } from "./ChipNotices";
import type { ViewRef } from "./tabs";
import type { SettingsLink } from "./settings/links";

/** Which window action a trouble line is about (NO-4): the picker's options, a shell, Needs
 *  you, or a browser (#2012). */
export type TroubleFrom = "start-options" | "shell" | "needs-you" | "browser" | "links";

/** What the last window action refused, and which action (NO-4). */
export type Trouble = { from: TroubleFrom; said: string };

/** The notes a relaunch or a Resume says about a chat, by the family of their cause. */
export const CHAT_NOTES = ["chat-resumed", "chat-guessed", "chat-fresh", "chat-untaken"] as const;

/**
 * **The cause of one note about a chat**, or none when the chat has nothing to say of that kind.
 *
 * A resumed chat's names the conversation it was resumed by (D-NO2-9), so a dismissal of one
 * conversation's note never hides another's. A new chat's and a guessed one's name the chat
 * alone: the core says why a conversation was lost and what was guessed in words, and exposes no
 * id of the conversation that was lost to name the occurrence by.
 */
export function chatNote(family: (typeof CHAT_NOTES)[number], chat: OpenChat): string | undefined {
  if (family === "chat-resumed")
    return chat.resumed ? `chat-resumed:${chat.session}:${chat.resumed}` : undefined;
  if (family === "chat-guessed") return chat.guessed ? `chat-guessed:${chat.session}` : undefined;
  if (family === "chat-untaken") return chat.untaken ? `chat-untaken:${chat.session}` : undefined;
  return chat.fresh ? `chat-fresh:${chat.session}` : undefined;
}

/** A resumed chat's note, for a chat that was resumed. */
const resumedNote = (chat: OpenChat) => chatNote("chat-resumed", chat) ?? "chat-resumed";

/** The waiting chat's Notice's way out that asks first (NO-3), and where a Cancel goes back to. */
export const FORGET_THIS_CHAT = "Forget this chat…";
/** The waiting chat's Notice's way to its profile's approval question (#1246), and where a
 *  Cancel goes back to. */
export const REVIEW_AND_APPROVE = "Review and approve…";

/**
 * **The chat in front, where it came back from the record with something to say** (NO-2): by
 * what its tab says, `name`, the one field the strip prints. Nothing for a chat that came back
 * with nothing to say, or was opened now, so a press on another tab moves nothing here unless
 * one of the two has a note.
 */
export type FrontNotes = { name: string; chat: OpenChat };

/**
 * **The project's standing lines, in its Inbox** (#1695, I-4; FS-W3, #7911): what stood under the
 * tab strip (NO-1 to NO-6, V91a–d), listed in the Inbox's Notices, the most important first,
 * each with its ways out. Every one is a `Notice`, and `Notice.guard.test.ts` fails on one drawn
 * any other way. A refused action's line has Dismiss, and goes by itself when that action next
 * succeeds (NO-4).
 *
 * **A component of its own, memoised, that reads the project's dismissals and this machine's
 * alerts from their stores itself**: the window hands it the element once and holds it while
 * none of its props moved (`PlaneView.tsx`), so the Inbox it is drawn in is not drawn again for
 * a draw of the window that moved none of them, such as a change to the project's settings
 * (`windowDraws.cost.test.tsx`).
 */
export const StandingNotices = memo(function StandingNotices({
  plane,
  trouble,
  onTroubleDismiss,
  front,
  olderSandbox,
  restartThem,
  openSettingsAt,
  personasAsked,
  doctor,
  newBrowserAt,
  staleClones,
  lowDisks,
  savedNotice,
  setSavedNotice,
  showView,
  keptOpen,
  closeKeptOpen,
  forgetKeptOpen,
  dormantPins,
  forgetDormantPin,
  offerOpening,
  paneless,
  centredHeld,
  nameOf,
  showChat,
  byHand,
  answerByHand,
  startNotes,
  dismissStartNote,
  askRestart,
  sandboxBlocks,
  dismissBlock,
  askWithoutSandbox,
  oweRestart,
  restartsSaid,
  answerRestart,
  showInbox,
  forgottenPins,
  undoForget,
  setForgottenPins,
  memoryUndo,
  paneUndo,
  wouldNotStart,
  askApprove,
  retryChat,
  askForget,
  setWouldNotStart,
  awayNow,
  showFinished,
  showUpdates,
  showChangesOf,
  setSentDrafts,
  settleUpdates,
  alerts,
}: {
  plane: PlaneId;
  /** What the last window action refused (NO-4), and its Dismiss. */
  trouble: Trouble | undefined;
  onTroubleDismiss: () => void;
  front: FrontNotes | undefined;
  olderSandbox: ReturnType<typeof useOlderSandbox>;
  restartThem: (sessions: readonly number[]) => void;
  openSettingsAt: (link: SettingsLink) => void;
  personasAsked: ComponentProps<typeof PersonaHostsNotice>["asked"];
  doctor: ReturnType<typeof useDoctor>;
  newBrowserAt: (address: string) => void;
  staleClones: ReturnType<typeof useStaleClones>;
  lowDisks: LowDiskLines;
  /** The record the last smart close ended on, for the quiet "Session saved" notice. */
  savedNotice: { record: SavedRecord | null } | undefined;
  setSavedNotice: (to: undefined) => void;
  showView: (asked: ViewRef, named: string) => void;
  /** `refused` is why its End chat was refused, where it was (#10931). */
  keptOpen: readonly { session: number; name: string; refused?: string }[];
  closeKeptOpen: (session: number) => Promise<void>;
  forgetKeptOpen: (session: number) => void;
  dormantPins: readonly string[];
  forgetDormantPin: (name: string) => Promise<void>;
  offerOpening: OfferOpening;
  /** The chats in no pane (#4759), whose notes are said here. */
  paneless: readonly number[];
  centredHeld: (session: number, cause: string, held: boolean) => void;
  nameOf: (session: number) => string;
  showChat: (session: number) => void;
  byHand: Readonly<Record<number, ByHandNote>>;
  answerByHand: (session: number, open: boolean) => void;
  startNotes: Readonly<Record<number, StartNotes>>;
  dismissStartNote: (session: number) => void;
  askRestart: (session: number) => Promise<unknown>;
  sandboxBlocks: ReturnType<typeof useSandboxBlocks>["blocks"];
  dismissBlock: (session: number, block: HeldBlock) => void;
  askWithoutSandbox: (session: number) => void;
  oweRestart: (session: number) => void;
  restartsSaid: Readonly<Record<number, RestartSaid>>;
  answerRestart: (session: number, act: RestartAct) => void;
  showInbox: () => void;
  forgottenPins: readonly { name: string; after: string[] }[];
  undoForget: (name: string, after: string[]) => Promise<void>;
  setForgottenPins: (
    to: (was: { name: string; after: string[] }[]) => { name: string; after: string[] }[],
  ) => void;
  /** A memory's Delete, which can be undone for a few seconds (SI-9b, ADR 0065 Q8). */
  memoryUndo: ReactNode;
  /** A pane dropped, which Undo or ⌘Z puts back (#4763). */
  paneUndo: ReactNode;
  wouldNotStart: readonly (NotStarted & { approval?: NeedsApproval | null })[];
  askApprove: (id: string, name: string, approval: NeedsApproval) => void;
  retryChat: (id: string) => Promise<void>;
  askForget: (id: string, name: string) => void;
  setWouldNotStart: (to: (was: NotStarted[]) => NotStarted[]) => void;
  awayNow: ReturnType<typeof useAwaySummary>;
  showFinished: ComponentProps<typeof AwaySummary>["onShowFinished"];
  showUpdates: () => void;
  showChangesOf: (workspace: string) => void;
  setSentDrafts: (to: (was: readonly SentDraft[]) => readonly SentDraft[]) => void;
  settleUpdates: ReturnType<typeof useInboxUpdates>["settle"];
  alerts: WindowAlerts | undefined;
}) {
  const { dismissed, dismiss, settle: settleNotices } = useDismissals(plane);
  const aboutThisMachine = useAboutThisMachine();
  return (
    <>
      {trouble && (
        <Notice
          cause={`window-trouble:${trouble.from}`}
          tone="trouble"
          onDismiss={onTroubleDismiss}
        >
          {trouble.said}
        </Notice>
      )}

      {/* What happened to the chat in front when it was put back. Only a chat that came from
          the record has either, so a chat the operator just opened says nothing. */}
      {/* Both notes name the chat by what its tab says — `front.name`, the one field the
          strip prints — and not by its recorded number, which the operator never reads
          ("5 came back" beside a tab that says "steward 5"). */}
      {front?.chat.resumed && !dismissed.has(resumedNote(front.chat)) && (
        <Notice cause={resumedNote(front.chat)} onDismiss={() => dismiss(resumedNote(front.chat))}>
          {/* No conversation id (#1646): it means nothing to the person, and the session
                record and Activity keep it. The cause still names it (D-NO2-9). */}
          <strong>{front.name}</strong> was resumed where it left off
        </Notice>
      )}
      {/* A chat reattached in the session host whose state the host could not hand over
          (#2006): what the window shows of it is right again from its next report. Why is in
          the log, not here. */}
      {front?.chat.untaken && !dismissed.has(`chat-untaken:${front.chat.session}`) && (
        <Notice
          cause={`chat-untaken:${front.chat.session}`}
          onDismiss={() => dismiss(`chat-untaken:${front.chat.session}`)}
        >
          <strong>{front.name}</strong> is back, but purlis could not bring back what it was doing
          while the window was closed. Its state here is right again from its next report.
        </Notice>
      )}
      {/* What a Resume from a session record had to guess because the record could not say
          it — its profile, its directory (SI-8e) — said beside what happened, never instead. */}
      {front?.chat.guessed && !dismissed.has(`chat-guessed:${front.chat.session}`) && (
        <Notice
          cause={`chat-guessed:${front.chat.session}`}
          onDismiss={() => dismiss(`chat-guessed:${front.chat.session}`)}
        >
          <strong>{front.name}</strong>: {front.chat.guessed}.
        </Notice>
      )}
      {/* Only for a harness. Every chat is a shell until the harness picker lands, and a
          shell has no conversation to bring back — saying so on every relaunch, forever,
          is noise about the normal case. */}
      {front?.chat.fresh &&
        front.chat.harness &&
        !dismissed.has(`chat-fresh:${front.chat.session}`) && (
          <Notice
            cause={`chat-fresh:${front.chat.session}`}
            onDismiss={() => dismiss(`chat-fresh:${front.chat.session}`)}
          >
            <strong>{front.name}</strong> came back as a new chat: {front.chat.fresh}
          </Notice>
        )}

      {/* **A smart close that ended on its record** (SI-8f): its tab has gone, so this is where
          the window says so — quietly, as news and not as a question, with the record one
          press away in its own view tab (SI-8d). */}
      {/* **The sandbox's one-time offer** to a project made before it (ADR 0067 §1, V21 1):
          a notice like the one below, answered once, never a dialog. */}
      <SandboxOffer plane={plane} />
      {/* **A sandbox setting changed under running chats** (#1428): how many keep the old
          sandbox, and the restart that gives them the new one. */}
      <SandboxChangedNotice
        older={olderSandbox}
        dismissed={dismissed}
        dismiss={dismiss}
        settle={settleNotices}
        onRestart={restartThem}
      />
      {/* **The runner this project's chats run on answered with another key** (#2752): said
          once for the project, where its pool is removed. */}
      <RunnerKeyChangedNotice
        plane={plane}
        onOpenPools={() => openSettingsAt({ group: "you.machine.pools" })}
      />
      {/* **The runner this project's chats run on was removed outside purlis** (#4149): said
          once for the project, with Start again on this pool. */}
      <RunnerGoneNotice
        plane={plane}
        onOpenPools={() => openSettingsAt({ group: "you.machine.pools" })}
      />
      {/* **A runner's link that stays down past a blip** (#7134): said once for each pool, with
          why, Try now and Check pool, while its chats' panes say Reconnecting…. */}
      <RunnerLinkDownNotice plane={plane} onCheckPool={(pool) => void checkPool(pool, plane)} />
      {/* **The project's session host has not said yet what it masks** (#10619): why a paired phone
          shows none of its chats meanwhile. */}
      <HomeWaitsNotice plane={plane} />
      {/* **A task's runner kept, since its work is not all here** (#4569): never silent, with
          Fetch again and Discard. */}
      <FreshRunnerKeptNotice plane={plane} />
      {/* **A queued request the forge no longer says of** (#9491): named, with Stop waiting. */}
      <QueuedMergeUnreadNotice plane={plane} />
      {/* **The project expects something this machine has not allowed** (ADR 0093): asked
          once, up front, where the declaration is read, never first by a tool that failed. */}
      <ProjectExpectsNotice
        plane={plane}
        onReview={() => openSettingsAt({ group: "project.sandbox" })}
      />
      {/* **The project turned the sandbox off** (#2071, SO-8): reaches each person only on
          their one Accept. */}
      <TeamSandboxOffNotice plane={plane} />
      {/* **A loosening of the project's `[policy]`** (Q308a): reaches each person only on their
          one Accept; a value it could not read is said beside it, enforced meanwhile. */}
      <ProjectPolicyNotice plane={plane} />
      {/* **What the project needs from you before its chats can work** (ADR 0130 §4): each open
          prerequisite raised as an alert of the dialog family, one at a time. */}
      <PrerequisiteDialog
        plane={plane}
        onOpenPolicy={() => openSettingsAt({ group: "project.policy" })}
      />
      {/* **Blocks are off by default** (Q308a): the upgrade to `watch`, said once on this
          machine, in a project that names no policy. */}
      <PolicyWatchAnnounced plane={plane} />
      {/* **Your answers about the personas could not be read** (#10239): why each asks again. */}
      <PersonaAnswersUnreadNotice plane={plane} />
      {/* **A persona's hosts wait for you** (#1362): asked on each machine, never told. A
          Blocking ask too (ADR 0121, amended 2026-11-12), and drawn from that ask. */}
      <PersonaHostsNotice plane={plane} asked={personasAsked} />
      {/* **A disk that holds the project's folders is low** (#10747): one line a disk, before
          anything fails for want of room. Each workspace's chip says it too. */}
      <LowDiskNotices low={lowDisks} />
      {/* The doctor's findings that stand as Notices, each with its fix (#1250). */}
      <DoctorNotices
        doctor={doctor}
        dismissed={dismissed}
        dismiss={dismiss}
        settle={settleNotices}
      />
      {/* **Where this project's browsers were at the last quit** (#2022): offered once. */}
      <BrowsersAtQuitNotice plane={plane} onOpen={newBrowserAt} />
      {/* **A workspace's repo left off its default branch, or on a moved remote** (#1985): one
          Notice per repo, with the Fix that loses no work. */}
      <StaleCloneNotices clones={staleClones} />
      {/* **A clone made outside purlis**: one Notice per workspace clone purlis did not clone
          and the person has not trusted, naming its remote, with Trust this clone. */}
      <CloneVouchNotices
        plane={plane}
        dismissed={dismissed}
        dismiss={dismiss}
        settle={settleNotices}
      />
      {/* **Old forge token lines the sign-in replaces** (ADR 0128): said once for the project's
          lines, with Open sign-in; nothing in its file or a vault is changed from here. */}
      <ForgeReplacedNotice
        plane={plane}
        dismissed={dismissed}
        dismiss={dismiss}
        settle={settleNotices}
        onSignIn={() => openSettingsAt({ group: "you.accounts" })}
      />
      {savedNotice && (
        <Notice
          cause="session-saved"
          link={
            savedNotice.record
              ? {
                  label: "Open record",
                  onPress: () => {
                    const record = savedNotice.record;
                    setSavedNotice(undefined);
                    if (record) showView(sessionView(record.path), sessionTitle(record.title));
                  },
                }
              : undefined
          }
          onDismiss={() => setSavedNotice(undefined)}
        >
          Session saved{savedNotice.record ? ` — ${savedNotice.record.title}` : "."}
        </Notice>
      )}
      {/* **A Smart close that saved its record with no pass** (#1361): the chat ran it, and
          purlis did not see /purlis-smart-close typed in its pane, so it was not ended. Never a
          silent miss: one press ends it, as End… would (#4756: a close ends nothing, so the press
          says End). Only while its tab is there. */}
      {keptOpen.map(({ session, name, refused }) => (
        <Notice
          key={session}
          cause={`smart-close-kept-open:${session}`}
          fixes={[{ label: "End chat", onPress: () => closeKeptOpen(session) }]}
          onDismiss={() => forgetKeptOpen(session)}
        >
          {name} saved its session record. purlis did not see <code>/purlis-smart-close</code> typed
          in it, so it was not ended.{refused !== undefined && ` ${refused}`}
        </Notice>
      ))}

      {/* **A pin whose workspace is gone is kept dormant** (V91c as amended): drawn in the
          title bar as a dormant chip that offers no way in, since that would be offering a
          workspace the project does not have (ADR 0034's hazard, one scope down), and never
          written away. This line hangs from that chip too (#3651); both read one dismissal. It
          is a live pin again when the workspace comes back. Forget is the operator's, with an
          Undo for this run, which stays here in the Notices centre: its chip is gone. */}
      {dormantPins
        .filter((name) => !dismissed.has(dormantCause(name)))
        .map((name) => (
          <Notice
            key={name}
            cause={dormantCause(name)}
            fixes={[{ label: "Forget", onPress: () => void forgetDormantPin(name) }]}
            onDismiss={() => dismiss(dormantCause(name))}
          >
            {dormantSays(name)}
          </Notice>
        ))}
      {/* **Every offer an extension made of its view** (#4769): one quiet note each, here in the
          Notices centre, and on the band of the chat it is about while that chat is on screen. */}
      <OfferOpeningContext.Provider value={offerOpening}>
        <OfferNotices />
      </OfferOpeningContext.Provider>
      {/* **What a chat in no pane has to say** (#4759, spec #4750): its notes, here in the
          Notices centre, each saying whose it is with Go to it, and a mark on its row while
          any stands. Its asks are the Inbox's own, from the registry, so none is drawn here. */}
      {paneless.map((session) => (
        <PanelessNotices
          key={session}
          plane={plane}
          session={session}
          name={nameOf(session)}
          onHeld={centredHeld}
          showChat={showChat}
          byHand={byHand[session]}
          answerByHand={answerByHand}
          startNotes={startNotes[session]}
          dismissStartNote={dismissStartNote}
          askRestart={askRestart}
          blocks={sandboxBlocks[session]}
          dismissBlock={dismissBlock}
          askWithoutSandbox={askWithoutSandbox}
          oweRestart={oweRestart}
          restartSaid={restartsSaid[session]}
          answerRestart={answerRestart}
          showInbox={showInbox}
        />
      ))}
      {forgottenPins.map(({ name, after }) => (
        <Notice
          key={name}
          cause={`pin-forgotten:${name}`}
          fixes={[{ label: "Undo", onPress: () => void undoForget(name, after) }]}
          onDismiss={() => setForgottenPins((was) => was.filter((one) => one.name !== name))}
        >
          Forgot the pin to {name}.
        </Notice>
      ))}

      {/* A memory's Delete, which can be undone for a few seconds (SI-9b, ADR 0065 Q8). */}
      {memoryUndo}
      {/* A pane dropped, which Undo or ⌘Z puts back (#4763). */}
      {paneUndo}

      {/* By the chat's id, never its name: two waiting chats can share a name (a split's chat
            takes its tab's), and each Notice acts on its own chat alone. */}
      {wouldNotStart.map(({ id, name, why, approval }) => (
        <Notice
          key={id}
          cause={`chat-did-not-start:${id}`}
          tone="trouble"
          fixes={[
            // Never a one-press Approve here (D-1246-5): the press opens the question that
            // shows what would run, and the approval is that question's answer.
            approval
              ? { label: REVIEW_AND_APPROVE, onPress: () => askApprove(id, name, approval) }
              : { label: "Retry now", onPress: () => void retryChat(id) },
            ...(approval ? [{ label: "Retry now", onPress: () => void retryChat(id) }] : []),
            {
              label: FORGET_THIS_CHAT,
              onPress: () => askForget(id, name),
            },
          ]}
          onDismiss={() => setWouldNotStart((was) => was.filter((one) => one.id !== id))}
        >
          <strong>{name}</strong> did not start ({why}). It is still recorded, and will be tried
          again at the next launch.
        </Notice>
      ))}

      {/* **While you were away** (#1514): what the project's tasks did while the person was
            away from the window, one line with a link to each part. It answers nothing. */}
      <AwaySummary
        away={awayNow}
        onShowChat={showChat}
        onShowFinished={showFinished}
        onShowInbox={showUpdates}
        onShowChanges={showChangesOf}
      />
      {/* What the project's chats drafted with `purlis report`, for the person to read and file
          (#5694). */}
      <ReportDraftNotices
        plane={plane}
        onGo={(session) => showChat(session)}
        onSent={(sent) =>
          setSentDrafts((was) => [...was.filter((one) => one.id !== sent.id), sent])
        }
        onUnsent={(id) => {
          // Undone, or past the day's cap (#5695): it is a draft again, and was never sent.
          setSentDrafts((was) => was.filter((one) => one.id !== id));
          settleUpdates([reportSentKey(id)], "dismissed");
        }}
      />
      {alerts !== undefined && (
        <InboxAlerts
          plane={plane}
          reading={alerts.reading}
          machine={aboutThisMachine}
          elsewhere={alerts.planes
            .filter((one) => one !== plane)
            .map((one) => ({ plane: one, name: alerts.nameOf(one) }))}
          does={alerts.does}
        />
      )}
    </>
  );
});

/**
 * **Chat `session`'s Notices, said in the Notices centre** (#4759): its pane's Notices drawn
 * there (`NoticeInCentre`), each telling `onHeld` as it comes and goes, by one function per chat,
 * so they are not drawn again for a new one each render.
 *
 * **Memoised, and handed only what is this chat's**: a pane's Notices are some thirty components,
 * so what one chat has to say draws its own again and no other chat's
 * (`noticesDraws.cost.test.tsx`).
 */
const PanelessNotices = memo(function PanelessNotices({
  plane,
  session,
  name,
  onHeld,
  showChat,
  byHand,
  answerByHand,
  startNotes,
  dismissStartNote,
  askRestart,
  blocks,
  dismissBlock,
  askWithoutSandbox,
  oweRestart,
  restartSaid,
  answerRestart,
  showInbox,
}: {
  plane: PlaneId;
  session: number;
  /** What the chat is called here, which its Notices say first. */
  name: string;
  onHeld: (session: number, cause: string, held: boolean) => void;
  showChat: (session: number) => void;
  byHand: ByHandNote | undefined;
  answerByHand: (session: number, open: boolean) => void;
  startNotes: StartNotes | undefined;
  dismissStartNote: (session: number) => void;
  askRestart: (session: number) => Promise<unknown>;
  blocks: readonly HeldBlock[] | undefined;
  dismissBlock: (session: number, block: HeldBlock) => void;
  askWithoutSandbox: (session: number) => void;
  oweRestart: (session: number) => void;
  restartSaid: RestartSaid | undefined;
  answerRestart: (session: number, act: RestartAct) => void;
  showInbox: () => void;
}) {
  const told = useCallback(
    (cause: string, held: boolean) => onHeld(session, cause, held),
    [onHeld, session],
  );
  const of = useMemo(
    () => ({ whose: name, onGo: () => showChat(session) }),
    [name, session, showChat],
  );
  return (
    <NoticeInCentre.Provider value={told}>
      <NoticeOf.Provider value={of}>
        <ChatNotices
          plane={plane}
          session={session}
          byHand={byHand}
          onByHand={(open) => answerByHand(session, open)}
          startNotes={startNotes}
          onDismissStartNote={() => dismissStartNote(session)}
          onRestart={() => askRestart(session)}
          blocks={blocks}
          onDismissBlock={(block) => dismissBlock(session, block)}
          onWithoutSandbox={() => askWithoutSandbox(session)}
          onAllowed={() => oweRestart(session)}
          restartSaid={restartSaid}
          onRestartAnswer={(act) => answerRestart(session, act)}
          asks={NO_ASKS_HERE}
          waiting={NO_ASKS_HERE}
          onShowInbox={showInbox}
        />
      </NoticeOf.Provider>
    </NoticeInCentre.Provider>
  );
});

/** No asks: a chat in no pane has its asks in the Inbox's own list (#4759), not drawn twice. */
const NO_ASKS_HERE: readonly Shown[] = [];
