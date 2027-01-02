// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * **Every standing line in the window is a Notice** (NO-1 #1223, rulings V91b, V91d, V91q).
 *
 * A Notice is a standing line about something true now (CONTEXT.md), and `Notice.tsx` is the
 * one way to draw one: its props will not take a line with no way out. Before it, each line was
 * a `<p className="came-back" role="status">` written by hand, and about thirty of the window's
 * messages left the operator reading a problem with nothing to press. This fails when one is
 * built that way again:
 *
 * - **a hand-built standing line**: any live region (a `status` or `alert` role, one picked by
 *   an expression, or `aria-live`) in any source file under `src/`, whatever its class. The
 *   ones that are not Notices (a dialog's refusal, a live count) are listed in `NOT_NOTICES`,
 *   each with why, by exact count per file, so a new one fails and a removed one is crossed off;
 * - **a hand-built way out**: a `dismiss` or `offer` button class, or a `notice*` class, named
 *   anywhere but `Notice.tsx`, or a stylesheet rule that draws `dismiss` or `offer`.
 *
 * And it **lists the debt** (V91q): every Notice whose only remedy is Copy command, a command to
 * type somewhere else. The list is `COPY_ONLY`, exactly, so adding to it is a visible change.
 *
 * Read as text, as `settings/oldFormClasses.test.ts` (DS-3e) and `paint.test.ts` read theirs:
 * jsdom computes no stylesheet, and a rendered window shows only the lines its test set up.
 */

/*
 * **Why a live region outside a Notice has no link or fix of its own: NO-8's checklist**
 * (#1233, V91n). Each dialog or tab refusal was looked at for a cheap way out, and the entries
 * below say what each got, or which of these reasons it has none for.
 */
/** The refusal of the action just pressed, in the core's sentence, beside the button that
 *  pressed it: pressing again is the retry, with what was typed kept. */
const ACTION =
  "a dialog's or tab's refusal of the action just pressed: an inline error, not a Notice " +
  "(V91n). No cheap link (NO-8): the core's sentence names the cause, and the button retries";
/** A warning a dialog asks over: its own buttons are the way out. */
const WARNING =
  "a dialog's warning about what its button would do: its own Cancel and confirm are the way out";
/** A read refusal in a tab that reads again when the project changes on disk. */
const HEALS =
  "a view tab's read refusal, inside the tab. No link needed (NO-8): the tab reads again " +
  "whenever the project changes on disk, so mending the file clears it";
/** A read refusal read once: Read again is a follow-up on NO-8's list. */
const READ_ONCE =
  "a read refusal, inside its tab or dialog. Read again is NO-8's follow-up: it is read once " +
  "when it opens, and reopening it is the retry today";
/** A vault's read, health and write refusals. */
const VAULT =
  "a vault tab's read, health and write refusals: the provider's own sentence names what to " +
  "do (sign in, unlock), and the vault's box has Read again; a write's refusal is ACTION's case";
/** An extension view's refusals. */
const VIEWS =
  "an extension view's refusals: its Refresh reads again, and the view is the extension's, so " +
  "charter has no fix of its own to offer (NO-8)";

/** A line said while something is read, or that it could not be: progress and a footnote to the
 *  surface's own answer, not something true now with a way out (#1719, lane KC's lines). */
const READING =
  "a line said while the surface reads what it shows, or that the read failed and what the " +
  "surface offers instead: a screen reader is told as the eye is, and the surface's own " +
  "controls still work, so it has no way out of its own (#1719)";

/**
 * **Every live region that is not a Notice, with why. Exact counts per file**: a new one in any
 * file fails until it is a Notice or is listed here with its reason, and a removed one is
 * crossed off. A refusal inside a dialog stays an inline error (V91n), and a live value (a count,
 * progress) is not a standing line.
 */
const NOT_NOTICES: Record<string, { count: number; why: string }> = {
  "AgentIdentityTab.tsx": {
    count: 1,
    why: READING,
  },
  "GitLabAccessTab.tsx": {
    count: 1,
    why: READING,
  },
  // Why a pinned artifact cannot be opened (#5952): its folder gone, or its read refused. Read
  // once as the tab opens; closing and pressing its icon again is the retry. Since #5954 a
  // missing, too-large or refused one carries Repin and Unpin as its way out, and an unpinned
  // one says so with nothing left to do but close the tab. A refused Repin or Unpin, and a
  // failed Regenerate, are Notices (#5978's review).
  "ArtifactRegenerate.tsx": {
    count: 1,
    why: "Regenerate's line in an artifact's bar: where its data stands, a live value (#5962)",
  },
  "ArtifactHistory.tsx": {
    count: 3,
    why:
      "an artifact's History (#5966): a refused read or comparison is an inline error in its " +
      "dialog (V91n), whose Compare is the retry; what a comparison found is said once beside " +
      "it; and the bar of a tab shown as of a version says which, beside Back to now, its way out",
  },
  "ArtifactTab.tsx": {
    count: 4,
    why: READ_ONCE,
  },
  // Why the browser did not open an artifact's link (#5956), in its link dialog.
  "ArtifactLinks.tsx": {
    count: 1,
    why: ACTION,
  },
  "About.tsx": {
    count: 2,
    why:
      "a dialog's read refusal: an inline error, not a Notice (V91n). Read again beside it is " +
      "the retry (NO-8's follow-up, #1296). And what Copy diagnostics came to, said once in the " +
      "footer (#4774): the button beside it is the retry, so it has no way out of its own",
  },
  "ActionResultNotice.tsx": {
    count: 1,
    why:
      "what the window says aloud of the newest result (#6004, WCAG 4.1.3): no card pops any " +
      "more, so the result's notice, behind its dot and under Results, is said here unseen. " +
      "Its ways out are its notice's",
  },
  "ActivityTab.tsx": {
    count: 2,
    why:
      "on a question's line (#1496): that the chat to answer in could not be asked for, in the " +
      "core's sentence beside Answer, which is the retry; and that the person's answer was " +
      "sent, said once for whoever cannot see the Answer control go. Neither stands for " +
      "something true now that has a way out of its own",
  },
  "AddDockerPool.tsx": {
    count: 2,
    why:
      ACTION +
      ". Add a pool's refusal for a Docker pool (#2679), and for a cluster pool (#3292), each in the core's " +
      "words, under the form it refused; the form, kept as it was typed, and Add pool or Check " +
      "its key are the way on",
  },
  "StatusLine.tsx": {
    count: 1,
    why:
      "what pressing the project item came to, that its directory was copied or the clipboard " +
      "refused it (#1922): said once for a screen reader beside the item, which is the retry, so " +
      "it has no way out of its own",
  },
  "WorkspaceWrites.tsx": {
    count: 3,
    why: ACTION,
  },
  "ui/notice/Notice.tsx": {
    count: 2,
    why:
      "the notice family's message part, the live region of a card Notice (#3344), and its said " +
      "part, the live region of a Notices view row (#5217, #5649; the row's age switches it off " +
      "in `Notice.tsx`): drawn live only by " +
      "`Notice.tsx`, which this guard holds as the one way to draw a standing line",
  },
  "AddVision.tsx": {
    count: 1,
    why: ACTION,
  },
  "AllChats.tsx": {
    count: 2,
    why:
      "All chats' live values (#6013): which one state its filter lists, beside its own Show " +
      "all, and how many chats are chosen, beside the very buttons that act on them",
  },
  "AnswerQuestion.tsx": {
    count: 2,
    why:
      "the refusal of the person's answer to a task's question (#1496), in the core's sentence " +
      "under the box, with what was typed kept: Send is the retry. And, where the form was " +
      "opened for a task that asks nothing now, the sentence that says so, beside Close",
  },
  "AskPersona.tsx": {
    count: 1,
    why: ACTION,
  },
  "ApprovePlane.tsx": {
    count: 1,
    why:
      "a project's approval question, saying that its yes was pressed before it had stood " +
      "(#11035): its own answers are the way out",
  },
  "BlockWaysOut.tsx": {
    count: 2,
    why:
      "what Tell the chat…'s Type it in the chat typed, and into which chats (T1-33, Q272), " +
      "and what an Allow next time label allowed, in the core's sentence (T1-34, R-291), each " +
      "said under the button just pressed and replaced by its next press: an answer to the " +
      "press, not a standing line. Why nothing was typed or allowed is `NothingDone`'s",
  },
  "inboxRowParts.tsx": {
    count: 1,
    why:
      ACTION +
      ". A grant pressed on an update that just moved, said in that update's row (#1693); a way out of a granting Notice pressed just after it was drawn or moved, said at the top of the Inbox's Notices (#1695): one line every Inbox view draws (`NothingDone`)",
  },
  "InspectorView.tsx": {
    count: 1,
    why:
      "a DevTools view's bar (#2028): that the person drives the browser while DevTools are " +
      "open, drawn by purlis outside the frame, with a refusal of their input said in it, " +
      "replaced by the next; Done on the browser closes them",
  },
  "BrowserView.tsx": {
    count: 1,
    why:
      "a browser view's bar (#2014): who drives the page under it, drawn by purlis outside the " +
      "frame, said to a screen reader as it changes. Done beside it hands the browser back, and " +
      "a refusal of the person's input is said in it, replaced by the next",
  },
  "Brief.tsx": {
    count: 3,
    why:
      READ_ONCE +
      "; and what Copy did in the Brief panel, beside its button: replaced by the next press, " +
      "not about something true now (#1494); and " +
      READING +
      ": reading the brief",
  },
  "ChangesView.tsx": {
    count: 2,
    why:
      "the repos bar's read refusal and a branch it cannot read: the Changes view has nothing " +
      "to press (ADR 0038), so their way out is the explorer's Read again on the same read (NO-4)",
  },
  "ChangeActions.tsx": {
    count: 5,
    why:
      ACTION +
      ". And what a running Push waits for, git or the forge (#10977): a live value, gone as the " +
      "push answers",
  },
  "AddToAChat.tsx": {
    count: 1,
    why: "a filter that matches no chat says so where the list was, as the list's empty line (#2910)",
  },
  "ui/empty-state/EmptyState.tsx": {
    count: 1,
    why:
      'the role a caller passes (`role="status"`) for an empty state that is a surface\'s ' +
      "answer, not a standing line: each caller is listed here by its own count",
  },
  "ui/card/Totals.tsx": {
    count: 1,
    why: "live totals' counts, said politely as they change, at most once a second (#3673): a live value, not a line",
  },
  "ui/meter/Meter.tsx": {
    count: 1,
    why: "a progress bar's value, said politely as it changes, at most once a second (#3674): a live value, not a line",
  },
  "ExplorerHead.tsx": {
    count: 1,
    why: "why the narrowed head could not read how far its branch is, after its facts: a live value, not a line (N2.1)",
  },
  "ChatAsk.tsx": {
    count: 1,
    why: ACTION,
  },
  "ChatsSection.tsx": {
    count: 3,
    why:
      "the Chats list's live count of what its filter hides, and why the key just pressed on " +
      "a row did nothing: a live value and an action's answer, replaced by the next (#1499); " +
      "and what a restart asked for from a row of a chat with no pane says, refused or " +
      "waiting, the core's answer to that press, gone when the restart is (#1462)",
  },
  "DeleteVault.tsx": {
    count: 2,
    why: ACTION,
  },
  "DeleteWorkspace.tsx": {
    count: 3,
    why:
      `${ACTION}; and, for a screen reader alone, how much git found that would be discarded, ` +
      "which lands after the question opened: part of the question, answered by it (#11105)",
  },
  "DrawingBoundary.tsx": {
    count: 1,
    why:
      "what stands in the place of a pane, a split or the window that could not be drawn " +
      "(#10944): it is the whole of that part, not a line over it, and Show it again is its way out",
  },
  "Doctor.tsx": {
    count: 2,
    why:
      "the Doctor dialog's own refusal, and what its last Fix changed or why it was refused " +
      "(FX-1): inside the dialog, over the rows it changed",
  },
  "EndingChat.tsx": {
    count: 1,
    why: ACTION + ": the end the core refused, in the End… dialog that asked for it (#10931)",
  },
  "Explorer.tsx": {
    count: 3,
    why:
      "a folder of a branch's tree that could not be read, in the tree where its entries go: a " +
      "row's own refusal, and opening the folder again reads it again (NO-4); a branch the " +
      "filter could not find files in by name, said where the files found go, and typing again " +
      "asks again (#3343); and how many file rows are picked, a live count read out as it " +
      "changes (#1151)",
  },
  "ExtensionAction.tsx": {
    count: 1,
    why: ACTION,
  },
  "Extensions.tsx": {
    count: 4,
    why:
      "an installed extension's row trouble, a colour theme's complaint (#2321) and an icon " +
      "theme's complaint, inside its row of the Extensions dialog: the row's Review and its box " +
      "are the way out (#630); and the filter's line where it matches no extension (#2910)",
  },
  "FindBar.tsx": { count: 1, why: "the find bar's match count, a live value" },
  "FinishedTasks.tsx": {
    count: 2,
    why:
      ACTION +
      ": a finished task that could not be reopened, on its row beside Reopen. The core's " +
      "sentence says why (its folder is gone, its harness named no conversation), and its " +
      "report is still on the row to read (#1485); and why Clear finished was refused, on the " +
      "row it was pressed on (#10931)",
  },
  "FirstRun.tsx": {
    count: 6,
    why:
      "the first-run page's progress and refusal, and why a new project's name or folder cannot " +
      "be used, inside its tab; and " +
      READING +
      ": reading what this machine has, or that it could not",
  },
  "MakeItAProject.tsx": {
    count: 2,
    why:
      ACTION +
      ". The offer to make a folder a project (#1822): the project being made, and the core's " +
      "refusal of it; its Make it a project and Not now are the way out",
  },
  "ForgeSignIn.tsx": {
    count: 4,
    why:
      ACTION +
      ": a forge sign-in that could not open the project its shell tab goes in; the account a " +
      "token just signed in to, said once (#1814); and " +
      READING +
      ": reading which forge tools this machine has, or that it could not",
  },
  "ForgeCiPermission.tsx": {
    count: 4,
    why:
      ACTION +
      ". The second sign-in's own lines (ADR 0128 D1.1), inside its dialog: asking, the code and " +
      "the wait for the person to allow it on the forge's page, the answer, and the core's " +
      "sentence for how it ended; Try again and Cancel are the way out",
  },
  "ForgeDeviceSignIn.tsx": {
    count: 4,
    why:
      ACTION +
      ". The browser sign-in's own lines (#729), inside its dialog: the code being asked for, " +
      "that the code was copied, the wait for the person to approve it on the forge's page, and " +
      "the core's sentence for how the flow ended; its Try again and Cancel are the way out",
  },
  "ForgeGitLabSignIn.tsx": {
    count: 2,
    why:
      ACTION +
      ". The browser sign-in's own lines (#730), inside its dialog: that it is waiting for the " +
      "browser, and the core's refusal of the sign-in; its Try again and Cancel are the way out",
  },
  "ForgeTokenSignIn.tsx": {
    count: 2,
    why:
      ACTION +
      ". The token sign-in's own lines (#1814): the scopes the host needs, re-read as the host " +
      "is typed, and the core's refusal of the token; its Sign in and Cancel are the way out",
  },
  "FirstTaskTab.tsx": {
    count: 3,
    why:
      ACTION +
      ". Its read of the start options is a Notice with Read again (#1296). And " +
      READING +
      ": the harnesses it could not look at and the branches it could not list",
  },
  "CreateOnForge.tsx": {
    count: 6,
    why:
      ACTION +
      ": a creation that failed, with Retry beside it and what was taken back (#1819); a name " +
      "that cannot be one; the owners the forge could not list, with Retry; the folder dialog " +
      "Choose a folder… could not open; the owners being asked for; and the creation's stages " +
      "while it runs, with Cancel, said as they change",
  },
  "ProjectRail.tsx": {
    count: 1,
    why:
      "how many projects a launch is still loading, said as it changes (#5323): each row's " +
      "loading mark is its description, which a screen reader hears only on reaching it, and " +
      "there is nothing to fix or dismiss while a project loads",
  },
  "ProposedChangeTab.tsx": {
    count: 1,
    why: ACTION,
  },
  "PublishProject.tsx": {
    count: 3,
    why:
      ACTION +
      ": a publish that failed, with Retry beside it, what was taken back and, for a repo the " +
      "forge kept, a link to its settings (#1820); the publish's stages while it runs, with " +
      "Cancel, said as they change; and where it was published, inside the dialog that did it",
  },
  "GetProject.tsx": {
    count: 3,
    why:
      ACTION +
      ": a clone that could not get the project, with Retry beside it (#1815); and the folder " +
      "dialog its Open a folder… or Choose a folder… could not open (#1291); and the clone's " +
      "progress while it runs, with Cancel, said as it changes",
  },
  "ImportCliLogin.tsx": {
    count: 2,
    why:
      ACTION +
      ". The offer to use an existing gh or glab login (#1376): the import in progress, and the " +
      "core's refusal of it beside the offer; its Use my login and Not now are the way out",
  },
  "GitMissing.tsx": {
    count: 3,
    why:
      ACTION +
      ". The git screen's own lines (#1813): Install's or the look's refusal, that Apple's " +
      "installer is open, and the look in progress; its Install, Check again and Not now are " +
      "the way out",
  },
  "HarnessSetupTab.tsx": {
    count: 1,
    why: ACTION,
  },
  "InboxAsks.tsx": {
    count: 4,
    why:
      ACTION +
      ". An ask's answer, or a reply, the source refused: said in that ask's own row, which stays (#1692); a task's answer given in its row that the core refused, said under its box with what was typed kept (#5651); an approved dispatch's start, step by step, in its own row until the runner answers, which then says what it started or why not (#9606)",
  },
  "RunnerWriteTab.tsx": {
    count: 1,
    why: ACTION,
  },
  "SameAskRow.tsx": {
    count: 1,
    why:
      ACTION +
      ". Allow for all that a source refused for some of the chats: said in the group's own row, which stays, naming the chat (#6009)",
  },
  "AskRules.tsx": {
    count: 1,
    why:
      ACTION +
      ". An Undo in Rules I made that could not take its rule's grant away: said in the list's own dialog, beside the rule, which stays (#6010)",
  },
  "HeldActAsks.tsx": {
    count: 4,
    why:
      ACTION +
      ". A held act's own row (one login F2): the sign-in a CI-file push waits on, with Allow CI files beside it (#8265), the question its first press asks once more, what a press that did nothing refused with, and what the second press made, said beside the row's answers",
  },
  "WorkingFor.tsx": {
    count: 1,
    why: 'aria-live="off", which announces nothing: the seconds an act has run, inside a Notice or a row, never read out as they count (#10789)',
  },
  "KillSwitch.tsx": {
    count: 1,
    why: "the kill switch's refusal, on the title bar control it belongs to",
  },
  "LinkWorkItem.tsx": {
    count: 1,
    why: ACTION,
  },
  "LayoutPanes.tsx": {
    count: 1,
    why:
      "the pane bell's polite count, said once as a notice arrives (#4754): it announces how " +
      "many the band holds, and each Notice in the band is its own",
  },
  "LiveDialog.tsx": {
    count: 4,
    why:
      ACTION +
      ". A switch whose save did not happen offers Go to Saving, where the save is mended " +
      "(NO-8's follow-up, #1296). And " +
      READING +
      ": reading the workspace, and asking the forge who can read its repo",
  },
  "MemoryArchiveTab.tsx": {
    count: 3,
    why: HEALS,
  },
  "MemoryTab.tsx": {
    count: 4,
    why: HEALS,
  },
  "NewBranch.tsx": {
    count: 1,
    why: ACTION,
  },
  "NewPersona.tsx": {
    count: 1,
    why: ACTION,
  },
  "NewProject.tsx": {
    count: 2,
    why: ACTION + "; and its progress while it copies the repo, a live value",
  },
  "NewSkillDialog.tsx": {
    count: 2,
    why:
      "New skill…'s name check as it is typed and the core's refusal (#3684), beside the fields " +
      "the person is still filling, in the dialog that stays open",
  },
  "NewVault.tsx": {
    count: 1,
    why: ACTION,
  },
  "NewWorkspace.tsx": {
    count: 1,
    why: ACTION,
  },
  "NotCloned.tsx": {
    count: 1,
    why: "a clone that failed, said on its own row beside that row's Retry (#1215): inline, per repo",
  },
  "Palette.tsx": {
    count: 8,
    why:
      "the palette's answers, counts and refusals, inside the palette dialog; and " +
      READING +
      ": Finding files…",
  },
  "PanelList.tsx": {
    count: 1,
    why: "a refusal said about one row (a Land's member, #474), inside that row: an inline error, not a line",
  },
  "Panels.tsx": { count: 2, why: "a panel's read refusal and its blocks' tone, inside the panel" },
  "PersonaLines.tsx": {
    count: 1,
    why:
      ACTION +
      ": why a press on one of a persona's lines changed nothing (#10177), under the rows, whose " +
      "buttons are the retry",
  },
  "PersonaProfile.tsx": {
    count: 3,
    why: ACTION + ". Also its read refusal: " + READ_ONCE + ". And " + READING,
  },
  "PersonaProfileMissing.tsx": {
    count: 1,
    why: "Create's refusal, inside the form its Notice's fix opened: " + ACTION,
  },
  "PinToWorkspace.tsx": {
    count: 2,
    why: "Pin to workspace's and Unpin's refusals, beside the answers: " + ACTION,
  },
  "ProfileApproval.tsx": {
    count: 1,
    why: WARNING,
  },
  "QuitWarning.tsx": {
    // A chat mid-turn, and one waiting on its own work (#5748): each a loss the answer causes.
    count: 2,
    why: WARNING,
  },
  "RemoveFromWorkspace.tsx": {
    count: 1,
    why: ACTION,
  },
  "RemovePersona.tsx": {
    count: 1,
    why: ACTION,
  },
  "RenameChat.tsx": {
    count: 1,
    why: ACTION,
  },
  "RenameTab.tsx": {
    count: 1,
    why: ACTION,
  },
  "RenameWorkspace.tsx": {
    count: 1,
    why: ACTION,
  },
  "RestartWithoutSandbox.tsx": {
    count: 1,
    why: ACTION,
  },
  "RestoringPane.tsx": {
    count: 1,
    why:
      "A chat's pane before its program has started again (`restoring.rs`): what is happening, " +
      "in the place its terminal takes, as an empty state says it. It asks nothing and offers " +
      "nothing, and it goes when the chat arrives.",
  },
  "RepoInstructionsTab.tsx": {
    count: 2,
    why:
      ACTION +
      '. Also its "Added N files to memory": what the last press answered, not a standing line',
  },
  "RepoPicker.tsx": {
    count: 2,
    why:
      "the repo picker's refusals, inside the dialog that holds it. NO-8: a forge whose CLI " +
      "is not logged in offers its login, typed in a shell tab; the rest are the forge's sentence",
  },
  "SandboxOffer.tsx": { count: 1, why: "the answer's refusal, inside the sandbox offer's Notice" },
  "PlaneView.tsx": {
    count: 1,
    why:
      "a screen reader's one polite line about a pane the keyboard did not ask for (#4767): " +
      "heard, never drawn",
  },
  "AsksRead.tsx": {
    count: 1,
    why:
      "a screen reader's one polite line about a new Blocking ask (ADR 0121 decision 25): " +
      "heard, never drawn; the ask is answered in Asks, where the ✋ leads",
  },
  "PoolSetup.tsx": {
    count: 2,
    why:
      "Pool setup's progress, said politely as it goes (#4480): reading what this machine has " +
      "and rechecking by itself. Nothing to do about either, so no way out.",
  },
  // The prerequisite modal's refusal of Accept (#7719): the Keychain's, or a digest that moved.
  "PrerequisiteDialog.tsx": { count: 1, why: ACTION },
  "poolsetup/GetHelp.tsx": {
    count: 1,
    why:
      "why Get help started no chat (#4497), beside its own button: what that press answered, " +
      "not a standing line, and the button is pressed again",
  },
  "poolsetup/NetworkPolicies.tsx": {
    count: 1,
    why: "why Check again could not ask a pool's runner about network policies, under its own line, and the button is pressed again",
  },
  "poolsetup/PoolStep.tsx": {
    count: 1,
    why: "Pool setup making a pool, said politely as it goes (#4480). Nothing to do, so no way out.",
  },
  "poolsetup/SignInsStep.tsx": {
    count: 1,
    why: "what the core said of the profiles just recorded on a pool (#4482), inside the step",
  },
  "poolsetup/TryStep.tsx": {
    count: 1,
    why: "what a press of Try it's Raise the limit came to (#9925): the limit it is now, which takes the keyboard as the notice goes, or why it wasn't kept, beside the notice whose Raise is the way out",
  },
  "poolsetup/parts.tsx": {
    count: 1,
    why: "a Pool setup step's own wait, said politely as it goes (#4481). Nothing to do, so no way out.",
  },
  "ui/code/CodeBlock.tsx": {
    count: 1,
    why: "the code family's Copy saying it copied or couldn't (#4481), heard once and never seen twice",
  },
  "SandboxChoose.tsx": {
    count: 1,
    why: ACTION,
  },
  "SavingView.tsx": {
    count: 3,
    why:
      ACTION +
      ". Also a save's own output, line by line: what the last press answered, not a standing line",
  },
  "RaiseLimit.tsx": {
    count: 1,
    why: "a refused save, inside the form the refusal it raises stands in: the form is its way out",
  },
  "ReadOnlyTerminal.tsx": {
    count: 1,
    why: "a copy the clipboard refused, said beside the read-only screen it was asked of (#3676)",
  },
  "SearchTab.tsx": { count: 1, why: "the search's progress, a live value" },
  "ui/secret-ask/SecretAsk.tsx": {
    count: 1,
    why: "what the Allow chosen does, said under the choice as it moves (#5080): about the choice in hand, not a standing line",
  },
  "SecretAskNotice.tsx": {
    count: 1,
    why: "what a picked entry does to the asked key, a live value under the picker in the ask's own row (#5073, #5080)",
  },
  "UnsavedWorkQuestion.tsx": { count: 1, why: ACTION },
  "SigningSetupDialog.tsx": {
    count: 20,
    why:
      ACTION +
      ". Set up signing's own lines (#5628, #5629, #5631), inside its dialog: each step's progress " +
      "while it runs by itself (reading, making the key, asking GitHub for a code, adding the " +
      "key, the wait on GitHub's page, the watch for a key added by hand, the check), each " +
      "step's refusal in the core's or the forge's words, the Verified line, GitLab's wait for a " +
      "first signed push, the by-hand step's key the Keychain wouldn't give (#5681) and why the forge could not be " +
      "asked for its keys on I've added it (#10931), and the email " +
      "step's reading, its no-verified-email sentence and its refusal; its Try again, Check again, Use this email, Done and Cancel are the way out",
  },
  "SkillBudget.tsx": {
    count: 3,
    why: "A reset's refusal under the table, Change…'s own refusal, and what a typed number would cost, said as it moves: each about the act in hand, gone when that is done, so not a standing line",
  },
  "SkillChangeDialogs.tsx": {
    count: 2,
    why:
      "Rename, Move and Delete's checks and the core's refusals (#3685), beside the fields the " +
      "person is still filling, in the dialog that stays open",
  },
  "SkillCopy.tsx": {
    count: 3,
    why:
      "Make my own copy's refusals (#3686), beside the fields the person is still filling: a " +
      "built-in skill's name and the built-in's description word for word (#3777), each said " +
      "as it is typed, and the core's sentence for the copy just asked for. Make the copy is " +
      "the retry",
  },
  "SkillPanels.tsx": {
    count: 2,
    why: "every studio page's reads in place (S11, #3978): the line said after a second while rows are held, and a read that failed with Try again",
  },
  "SkillSources.tsx": {
    count: 2,
    why: "the Sources page's updates still being read (#3687), and Install all's review that is more than one read, with its first part to review in place (#4024)",
  },
  "SecretField.tsx": {
    count: 2,
    why: "a pasted literal refused under the field it was pasted in, with the way to the vault beside it, and the field's own line: the vault its entry is in, or why the vaults could not be listed",
  },
  "SecretValueDialog.tsx": {
    count: 1,
    why: "a vault's refusal inside the dialog that asks for a secret's value",
  },
  "SessionPane.tsx": {
    count: 1,
    why:
      "a runner's chat reconnecting while the runner's link is down (#2496): one quiet state " +
      "over its last screen, as ruled 2026-10-17, never a Notice. It asks nothing and offers " +
      "nothing: purlis links again on its own, and it empties once the chat is reconnected. " +
      "It stays mounted, so its word is heard as it comes.",
  },
  "StartChat.tsx": {
    count: 7,
    why:
      "a dialog's refusal: an inline error, not a Notice (V91n). NO-8: the local file git " +
      "would carry offers the doctor's local-ignore fix, refused profiles link to Settings › " +
      "Harness, a sandbox it cannot apply offers its install, a start's refusal is ACTION's, a slow " +
      "start's status says what it waits for, or where its runner has got to, in the dialog's " +
      "footer, a start's step in plain words with its seconds there too (#7865), and a Start pressed early that the details turned into a grant says, there, why " +
      "nothing started (#4736, ADR 0097 §6); the turned button above it is the way on",
  },
  "ThemeDraftStrip.tsx": {
    count: 4,
    why:
      ACTION +
      ". Four: the draft strip's line that a save is not drawn and which hard floor it " +
      "breaks (#2332), that a refused kept theme's Notice waits while the draft is drawn " +
      "(#2708), what Keep or Revert answered, and Keep's question's refusal",
  },
  "TaskEnd.tsx": {
    count: 2,
    why: ACTION + ". Twice: in the one modal question, and in the second step asked in place",
  },
  "TodoTab.tsx": {
    count: 1,
    why: HEALS,
  },
  "Updates.tsx": {
    count: 4,
    why:
      ACTION +
      ". Also its warning that installing ends every chat (WARNING's case), and the channel " +
      "it moved to: what the last press answered, not a standing line",
  },
  "UseSkill.tsx": {
    count: 1,
    why:
      ACTION +
      ", drawn once under the picker or the arguments form, one shown at a time (#2775). Its " +
      "budget, pins and routing lines are the Skills view's now (S8, #3694)",
  },
  "VaultSignIn.tsx": {
    count: 5,
    why:
      ACTION +
      ". The set-up of a 1Password vault's sign-in (#1527): why the app's accounts could not " +
      "be listed, a sign-in refused as its vaults were listed, what the test just pressed " +
      "answered (passed, or the core's reason), and the refusal of the step just pressed",
  },
  "Vaults.tsx": {
    count: 2,
    why: READING + ": Reading the vaults…; and Open vault's filter that matches no vault (#2910)",
  },
  "ui/dialog/RaisedAlert.tsx": {
    count: 1,
    why:
      "an alert the app raises, saying that what it asks changed while it was open, or that a " +
      "press came before it settled (#7728): its own answers are the way out",
  },
  "ui/dialog/Dialog.tsx": {
    count: 4,
    why:
      "a dialog's role, `dialog` or `alertdialog`, picked by the dialog family's own " +
      "expression (#2910), and the footer's polite line saying what a busy answer is doing " +
      "(#9850), not a standing line: the answers themselves are its way out",
  },
  "VaultTab.tsx": {
    count: 8,
    why: VAULT,
  },
  "Views.tsx": {
    // Three: a region drawn inside another tag's attribute is that region's, counted once
    // (#2910). A Land's refusal beside its row is the row's now (`PanelList.tsx`, #2911).
    count: 3,
    why: VIEWS,
  },
  "Welcome.tsx": {
    count: 3,
    why:
      ACTION +
      ": an open refused, beside the doors and the path box that asked it; " +
      ACTION +
      ": Run chats on another machine said once it is pressed, under its row (#4484); and " +
      READING +
      ": the recent projects it could not read",
  },
  "YourRepos.tsx": {
    count: 1,
    why:
      READING +
      ": Get a project's repo list while it is asked for, or why it could not be (#1818); each " +
      "forge's own line below it has its Sign in… or Retry",
  },
  "editor/BranchTree.tsx": { count: 1, why: "the branch tree's read refusal, inside the editor" },
  "editor/CheckResults.tsx": {
    count: 1,
    why:
      "why a branch's check results could not be read, inside the list they would fill: the " +
      "core's sentence says what to do, and the comparison beside it is drawn regardless",
  },
  "editor/PieceDiff.tsx": {
    count: 5,
    why:
      "the comparison tab's whole answer when it draws no merge view: reading, the core's " +
      "refusal, or why no line is drawn (#1189). The tab's own Compare again and Open in your " +
      "editor, at its top, are the way out",
  },
  "editor/ToYourEditor.tsx": { count: 1, why: "the piece files' read refusal, inside the editor" },
  "keys/ShortcutsView.tsx": {
    count: 1,
    why: "a filter that matches no shortcut says so where the cheat sheet's list was (#2921)",
  },
  "paneDrag.tsx": {
    count: 1,
    why: "what a pane drag says to a reader as it goes (picked up, dropped, put back), heard and never drawn (#4763)",
  },
  "references.tsx": {
    count: 1,
    why: "the reference picker saying it found no chat, inside its menu",
  },
  "settings/pools.tsx": {
    count: 3,
    why:
      ACTION +
      ". This is my own refused on its row (#4071), which the switch " +
      "pressed again retries. A runner whose key changed has a Notice of its own. And where " +
      "a change of a pool's runner has got to (#10241), while it runs: how it ended is a Notice. " +
      "How it ended on a pool, or a tab, that is not the one shown is heard and never drawn " +
      "(#10265): the pool's line says it, and the pool's own Notice is the way on",
  },
  "phone/AskPage.tsx": {
    count: 7,
    why:
      "an ask on a phone, inside its card (#9763): that it changed while it was open, what came " +
      "of the answer, where an answer kept to send later stands (#9765), that one is on its " +
      "way, that the chat no longer waits, that the computer is not reached, and why an Allow " +
      "did nothing yet; the card's own answers and Back are the ways on",
  },
  "phone/Approvals.tsx": {
    count: 3,
    why:
      "what this phone approves with (ADR 0136 as amended 2026-12-26), beside the control it is " +
      "about: why the phone is reading only, with its Open Settings or Pair again; that the " +
      "computer waits for a press; and what came of making a new key, over its Continue",
  },
  "phone/ChangesPage.tsx": {
    count: 1,
    why: "a file's change being opened, in the place it is drawn in (#9763)",
  },
  "phone/Inbox.tsx": {
    count: 1,
    why:
      "where each answer sent later stands (#9765), at the foot of the phone's Inbox, gone by " +
      "itself a day after it came",
  },
  "phone/Standing.tsx": {
    count: 1,
    why:
      "what the home says of itself and of the person, under the title of each of the phone's " +
      "tabs (#9763, #10099): the computer is not reached, Quiet is on, they are away. The phone " +
      "can change none of them",
  },
  "phone/Phone.tsx": {
    count: 1,
    why: "a chat opened on a phone that the computer no longer has (#9763), its Back beside it",
  },
  "phone/ChatActs.tsx": {
    count: 1,
    why:
      "what came of a message or a stop sent from a phone (#9912), inside the chat's page, " +
      "beside the field and buttons that send again",
  },
  "phone/NewChat.tsx": {
    count: 1,
    why:
      "what came of a start from a phone (#9914), under the message it was made with, which stays " +
      "there to be tried again",
  },
  "phone/Conversation.tsx": {
    count: 3,
    why:
      "a chat's conversation on a phone (#10104), in its own column: that older messages could " +
      "not be read, under the button that asks for them again, and that newer ones could not or " +
      "the computer is not reached, which the page reads again by itself, and that the chat has " +
      "ended, so it is read on the computer",
  },
  "phone/Reading.tsx": {
    count: 5,
    why:
      "a read of the home's, in the place it is drawn in (#9763): under way, not answered, or " +
      "not shown yet (#10619), each with its Try again, or holding what could not be masked or " +
      "too large to send (#9913), which is read on the computer",
  },
  "phone/ScreenPage.tsx": {
    count: 6,
    why:
      "a chat's terminal screen on a phone, in the place it is drawn in (#9918): being read, on " +
      "the computer alone, too large to send, over with its run, or followed no more, with its " +
      "Follow it again; and that the lines above it could not be read, under the button that " +
      "reads them again",
  },
  "phone/Announced.tsx": {
    count: 1,
    why:
      "what removing a pairing came to (#10101), said aloud over the phone's screens and drawn " +
      "by the one that follows, beside what to do next",
  },
  "phone/UnlockStep.tsx": {
    count: 1,
    why: "the phone's unlock for one answer (#9763), with its Try again and Cancel under it",
  },
  "phone/UsageDataQuestion.tsx": {
    count: 2,
    why:
      "the phone's question about Usage data (#10713): that an answer was not kept, above the two " +
      "buttons that give it again, and that one was, where the card was, until the person goes on",
  },
  "phone/UsageDataPage.tsx": {
    count: 1,
    why:
      "why an answer about Usage data was not kept on a phone (#10714), or what it holds not read, " +
      "under the choice it is about",
  },
  "settings/PairPhone.tsx": {
    count: 6,
    why:
      ACTION +
      ". Pairing a phone (#9760), inside its dialog: the code being made, how many " +
      "connections were refused, that a phone scanned it, which phone waits for its number, that " +
      "it is paired, and why it ended; its New code, Cancel and Done are the ways on",
  },
  "settings/phones.tsx": {
    count: 2,
    why:
      "what the phones' route does now (#9759), or why it listens on nothing, a polite line " +
      "under the switch and beside the network and port that change it; and that a phone's new " +
      "key changed before the press (ADR 0136), beside the buttons to press again",
  },
  "settings/heldBack.tsx": {
    count: 1,
    why: "what the press on what phones aren't shown just did (#10619), a polite line under that press",
  },
  "settings/olderChats.tsx": {
    count: 1,
    why: "what a press on an older chat just did (#10585), a polite line under the list it is in",
  },
  "settings/HostForge.tsx": {
    count: 2,
    why:
      "a machine's forge tokens (#10267): why the machine could not be asked, beside Check tokens " +
      "again; and why a pasted token was not taken, inside its dialog",
  },
  "settings/PoolChooseProfiles.tsx": {
    count: 1,
    why:
      ACTION +
      ". What choosing a new pool's profiles said (#4048), beside the Sign in and Not now that " +
      "did it; the pool's own lines follow it",
  },
  "settings/PoolKept.tsx": {
    count: 4,
    why: "what a pool's own settings say politely as they go (#10265): a field being saved, a cluster's context saved, how its machine is reached being read, and that machine checked and saved. Why one was refused is a Notice, or stands under its field.",
  },
  "settings/PoolLimits.tsx": {
    count: 2,
    why: "why a pool's limits could not be read, inside its fold beside Read again; and a limit's refusal, a polite line under its box, which typing or Reset clears",
  },
  "settings/PoolProfiles.tsx": {
    count: 3,
    why:
      ACTION +
      ". A pool's profiles refusing (#2049), in the core's words: its Check sign-ins again is the way on;" +
      " what adding or removing one of them said (#4047), beside the buttons that did it; and" +
      " what a profile's Sign out said (#4043), beside its line",
  },
  "settings/PoolSignIn.tsx": {
    count: 5,
    why:
      ACTION +
      ". A profile's sign-in on a pool's runner (#4042), inside its strip: the step it is on, said " +
      "as it changes, and the one line of what went wrong, in the core's or the runner's words; " +
      "its Try again, Cancel and Open in terminal are the way out; and whether Copy code put the " +
      "device code on the clipboard (#4045), beside the button; and that the runner has said " +
      "nothing for 30 s at a step purlis waits on (#7939), above Try again and Cancel; and that " +
      "the runner was not replaced, and why (#8650), above Replace the runner… and Close",
  },
  "settings/oneLogin.tsx": {
    count: 4,
    why:
      ACTION +
      ". The Accounts group's one-login rows (ADR 0128): what Use this application, Copy a request " +
      "and Remove just did, what Confirm is asking the forge, then its answer, and a refusal said " +
      "in the dialog that asked, beside the press that retries it",
  },
  "settings/accounts.tsx": {
    count: 2,
    why:
      ACTION +
      ". The Accounts group's lines (#1814): a sign-out's or a read's refusal, and what was " +
      "just done; its Sign in with a token and Sign out are the way on",
  },
  "settings/signing.tsx": {
    count: 4,
    why:
      ACTION +
      ". The Signed commits card's read refusal (#5628), in the core's words; another device's " +
      "key Remove refused, beside its row; and what Replace key or Remove signing came to, with " +
      "a refusal's keys page (#5632). Set up signing, Remove and Open its keys page are the ways on",
  },
  "settings/readiness.tsx": {
    count: 3,
    why:
      ACTION +
      ". The Ready for all users group's lines (one login, slice D): the read's refusal, why " +
      "nothing was checked, and the verdict of what was; its Check again is the way on",
  },
  "settings/profiles.tsx": {
    count: 2,
    why:
      ACTION +
      ". The Profiles group's lines (#2034): the list's read refusal, and what was just done; " +
      "its Add profile, Import again and Remove… are the way on",
  },
  "settings/Collection.tsx": {
    count: 3,
    why:
      "a collection's Undo answer and a refused Remove with its users (ST-3): inline, inside " +
      "Settings, beside the entry they are about; a refused Add is its form's summary (#3291); " +
      "and a hosts table's line that says what its Confirm or Remove did, under it (#2919, R72)",
  },
  "settings/RawToml.tsx": {
    count: 2,
    why: "Edit as TOML's own answer and refusal, inside Settings (NO-7, #1232)",
  },
  "settings/Cover.tsx": {
    count: 1,
    why:
      "the needs-you hand's new count, said aloud while Settings covers the question band " +
      "(#10000, spec #9987 story 44): heard and never drawn; its way out is the hand",
  },
  "ui/popover/WindowNote.tsx": {
    count: 1,
    why:
      "that Settings, asked for from a tab window, waits for the dialog or menu open over the " +
      "window (#10250): it goes as that closes, which is its way out",
  },
  "settings/SettingsTab.tsx": {
    count: 1,
    why: "Settings' read refusal, inside its tab (NO-7, #1232)",
  },
  "settings/components.tsx": {
    count: 3,
    why:
      "the settings set's filter count and a row's refusal, inline, per field: an alert on its " +
      "own, a polite line quiet under its form's summary in a form (#3291)",
  },
  "settings/themeParts.tsx": {
    count: 3,
    why:
      READING +
      ". Settings › Theme's Parts row (#2947): reading the parts manifest, that it could not be " +
      "read, and the filter's line where it finds no part, which the filter's own field clears",
  },
  "settings/themeGallery.tsx": {
    count: 3,
    why:
      ACTION +
      ". Settings › Theme's lines (#2331): the gallery's read refusal, standing in for its " +
      "cards, what Duplicate as my theme just made, and the values an option's pick dropped " +
      "(#2527); the cards, the group's buttons and the options' choices are " +
      "the way on",
  },
  "settings/diagnostics.tsx": {
    count: 1,
    why:
      "Diagnostics' detailed remote log line under its switch, when the hour it is on for ends " +
      "(#7864): a live value said as the switch turns, the switch itself being the way on",
  },
  "settings/thisMachine.tsx": {
    count: 1,
    why: "This machine's read refusal, standing in for its list inside Settings (ST-2; NO-7, #1232)",
  },
  "ui/field/Field.tsx": {
    count: 2,
    why:
      "a field's error line under its box, why its value is refused, in either of the family's " +
      "boxes (#2905), polite; and a form's one alert summary of a refused send (#3291)",
  },
  "ui/status/StatusBar.tsx": {
    count: 1,
    why: "what a move from the bar's menu did: the keyboard stays on the row, so it is said (#3030)",
  },
  "ui/table/TableBar.tsx": {
    count: 1,
    why: "how many rows of a table are chosen, a live value said as it changes (#2911)",
  },
};

/**
 * Notices whose only way out is Copy command (V91q's debt): `file: cause`, each with why the
 * window has no fix of its own.
 *
 * - `slow-start` (NO-4): the relaunch without the session bus. The launch is already made, and
 *   the window cannot start charter again in another environment for the operator.
 */
const COPY_ONLY: string[] = ["App.tsx: slow-start"];

const SRC = join(process.cwd(), "src");

function files(dir: string, keep: (name: string) => boolean): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return files(path, keep);
    return keep(entry.name) ? [path] : [];
  });
}

/** Every source file the window is drawn from: not tests, which name the classes to deny them. */
const sources = () =>
  // A test and a story draw what they test, not a line of the window.
  files(SRC, (name) => /\.tsx?$/.test(name) && !/\.(test|stories)\.tsx?$/.test(name)).map(
    (path) => ({
      name: relative(SRC, path),
      text: readFileSync(path, "utf8"),
    }),
  );

/**
 * Every JSX opening tag in `source` whose name `named` takes, as its tag name and its attribute
 * text. Braces are counted, so an arrow's `>` inside `onClick={() => …}` does not end the tag.
 */
function tags(source: string, named: (tag: string) => boolean): { tag: string; attrs: string }[] {
  const found: { tag: string; attrs: string }[] = [];
  for (const start of source.matchAll(/<([A-Za-z][\w.]*)(?=[\s>/])/g)) {
    const tag = start[1];
    if (!named(tag)) continue;
    let depth = 0;
    let at = (start.index ?? 0) + start[0].length;
    for (; at < source.length; at++) {
      const char = source[at];
      if (char === "{") depth++;
      else if (char === "}") depth--;
      else if (char === ">" && depth === 0) break;
    }
    found.push({ tag, attrs: source.slice((start.index ?? 0) + start[0].length, at) });
  }
  return found;
}

const html = (tag: string) => /^[a-z]/.test(tag);
/** An attribute text with what its expressions hold left out (`{…}` stays `{}`): a tag's own
 *  attributes, and not those of an element passed in one of them (a dialog's `summary`). */
function ownAttributes(attrs: string): string {
  let depth = 0;
  let own = "";
  for (const char of attrs) {
    if (char === "{") {
      if (depth === 0) own += char;
      depth++;
    } else if (char === "}") {
      depth--;
      if (depth === 0) own += char;
    } else if (depth === 0) own += char;
  }
  return own;
}

/** A live region: a `status` or `alert` role (or one picked by an expression), or `aria-live`. */
const live = (attrs: string) => {
  const own = ownAttributes(attrs);
  return /\brole=(?:"(?:status|alert)"|\{)/.test(own) || /\baria-live=/.test(own);
};

/** The class names an attribute text's `className` can hold: every string in its value. */
function classNames(attrs: string): string[] {
  const value = /className=(?:"([^"]*)"|\{([\s\S]*)\})/.exec(attrs);
  if (!value) return [];
  const strings =
    value[1] !== undefined
      ? [value[1]]
      : [...value[2].matchAll(/"([^"]*)"|'([^']*)'|`([^`]*)`/g)].map(([, a, b, c]) =>
          (a ?? b ?? c ?? "").replace(/\$\{[^}]*\}/g, " "),
        );
  return strings.flatMap((one) => one.split(/\s+/)).filter(Boolean);
}

/** The classes only `Notice.tsx` may name: its look and its ways out. */
const noticeOnly = (name: string) =>
  name === "dismiss" || name === "offer" || name === "notice" || name.startsWith("notice-");

/**
 * The Notices in `source` whose only remedy is Copy command, by cause: a `copy` with no fix and
 * no link. A Dismiss beside it does not count, because it hides the problem and fixes nothing.
 */
function copyOnly(source: string): string[] {
  return tags(source, (tag) => tag === "Notice")
    .filter(({ attrs }) => /\bcopy=/.test(attrs) && !/\b(?:fixes|link)=/.test(attrs))
    .map(
      ({ attrs }) =>
        /cause=(?:"([^"]*)"|\{`([^`]*)`\}|\{([^}]*)\})/.exec(attrs)?.slice(1).find(Boolean) ?? "?",
    );
}

/** The Notices in `source` built with a spread (`{...props}`), by cause. */
function spreadNotices(source: string): string[] {
  return tags(source, (tag) => tag === "Notice")
    .filter(({ attrs }) => /\{\s*\.\.\./.test(attrs))
    .map(
      ({ attrs }) =>
        /cause=(?:"([^"]*)"|\{`([^`]*)`\}|\{([^}]*)\})/.exec(attrs)?.slice(1).find(Boolean) ?? "?",
    );
}

describe("the window's standing lines", () => {
  it("are all Notices, but for the live regions listed with why", () => {
    const counted: Record<string, number> = {};
    for (const { name, text } of sources()) {
      if (name === "Notice.tsx") continue;
      // A card's message drawn `live` is a live region too (#3344): only Notice may draw one.
      const n = tags(text, (tag) => tag !== "Notice").filter(
        ({ tag, attrs }) =>
          live(attrs) || (tag === "NoticeMessage" && /\blive\b/.test(ownAttributes(attrs))),
      ).length;
      if (n > 0) counted[name] = n;
    }
    const listed = Object.fromEntries(
      Object.entries(NOT_NOTICES).map(([name, { count }]) => [name, count]),
    );
    expect(counted).toEqual(listed);
  });

  it("have their ways out drawn by Notice alone", () => {
    const named = sources()
      .filter(({ name }) => name !== "Notice.tsx")
      .flatMap(({ name, text }) =>
        tags(text, html)
          .flatMap(({ attrs }) => classNames(attrs))
          .filter(noticeOnly)
          .map((one) => `${name}: ${one}`),
      );
    expect(named).toEqual([]);

    const rules = files(SRC, (name) => name.endsWith(".css")).flatMap((path) =>
      [
        ...readFileSync(path, "utf8")
          .replace(/\/\*[\s\S]*?\*\//g, "")
          .matchAll(/([^{}]+)\{/g),
      ]
        .map(([, selectors]) => selectors.trim())
        .filter((selectors) => /\.(?:dismiss|offer)\b/.test(selectors))
        .map((selectors) => `${relative(SRC, path)}: ${selectors}`),
    );
    expect(rules).toEqual([]);
  });

  it("name their ways out on the Notice, never spread into it", () => {
    // The debt list reads a Notice's own attributes, so one whose ways come in a spread could
    // be copy-only and never be listed (NO-6).
    const spread = sources().flatMap(({ name, text }) =>
      spreadNotices(text).map((cause) => `${name}: ${cause}`),
    );
    expect(spread).toEqual([]);
  });

  it("whose only way out is Copy command are listed as debt", () => {
    const debt = sources().flatMap(({ name, text }) =>
      copyOnly(text).map((cause) => `${name}: ${cause}`),
    );
    expect(debt).toEqual(COPY_ONLY);
  });

  it("include the mode-differs Notice, with its way out", () => {
    // R-243 (T1-44): a mode purlis didn't set is a standing fault, drawn as a Notice with its
    // cause key and a way out, never as a line by hand.
    const drawn = sources()
      .flatMap(({ text }) => tags(text, (tag) => tag === "Notice"))
      .filter(({ attrs }) => /cause=\{`mode-differs:/.test(attrs));
    expect(drawn).toHaveLength(1);
    expect(drawn[0].attrs).toMatch(/\b(?:fixes|link|onDismiss)=/);
  });

  it("include the forge-sign-in-needed Notice, with its way out", () => {
    // ADR 0128 (#7290): a forge sign-in a chat's route found missing or ended is a standing
    // fault, drawn as a Notice with its cause key and a way out, never as a line by hand.
    const drawn = sources()
      .flatMap(({ text }) => tags(text, (tag) => tag === "Notice"))
      .filter(({ attrs }) => /cause=\{`forge-sign-in-needed:/.test(attrs));
    expect(drawn).toHaveLength(1);
    expect(drawn[0].attrs).toMatch(/\b(?:fixes|link|onDismiss)=/);
  });

  it("would be caught if one came back", () => {
    // The readers above are what the guard rests on, so they are held to what a screen writes.
    const lines = (source: string) =>
      tags(source, (tag) => tag !== "Notice").filter(({ attrs }) => live(attrs));
    expect(lines(`<p className="came-back" role="status">Gone.</p>`)).toHaveLength(1);
    // The reviewer's injection into SessionBusNotice.tsx: any class, a live role.
    expect(lines(`<p className="warning" role="status">The bus is gone.</p>`)).toHaveLength(1);
    expect(lines(`<p className={bad ? "trouble" : "came-back"} role={r}>x</p>`)).toHaveLength(1);
    // The review of #5978: a refusal written as an alert paragraph, its role before its class.
    expect(lines(`<p role="alert" className="artifact-refused">No.</p>`)).toHaveLength(1);
    expect(lines(`<p role="alert">purlis could not repin it</p>`)).toHaveLength(1);
    expect(lines(`<span aria-live="polite">3 found</span>`)).toHaveLength(1);
    expect(
      lines(`<AlertDialog.Description role="alert">No.</AlertDialog.Description>`),
    ).toHaveLength(1);
    // A muted sentence with no live role is not a standing line, and a Notice is the way to draw one.
    expect(lines(`<p className="came-back">Prose.</p>`)).toHaveLength(0);
    expect(lines(`<Notice cause="x" onDismiss={hide}>Gone.</Notice>`)).toHaveLength(0);
    const arrow = `<button className="dismiss" onClick={() => go(a > b)}>Dismiss</button>`;
    expect(tags(arrow, html).flatMap(({ attrs }) => classNames(attrs))).toEqual(["dismiss"]);
    expect(
      copyOnly(`<Notice cause="slow" copy="env X=1 charter" onDismiss={() => hide()}>x</Notice>`),
    ).toEqual(["slow"]);
    expect(
      copyOnly(`<Notice cause="slow" copy="env X=1 charter" fixes={[retry]}>x</Notice>`),
    ).toEqual([]);
    expect(copyOnly("<Notice cause={`gone:${name}`} copy={command}>x</Notice>")).toEqual([
      "gone:${name}",
    ]);
    expect(spreadNotices(`<Notice {...ways} cause="alert:x" at="inbox">x</Notice>`)).toEqual([
      "alert:x",
    ]);
    expect(spreadNotices(`<Notice cause="x" link={go}>x</Notice>`)).toEqual([]);
  });
});
