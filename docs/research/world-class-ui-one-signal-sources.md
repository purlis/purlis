# Every source of today, sorted by the one-signal card

The full list behind [the proposal](world-class-ui-one-signal-proposal.md) for
[#10912](https://github.com/purlis/purlis/issues/10912). The names are the families in the audit's
appendices A to C ([#10896](https://github.com/purlis/purlis/issues/10896)). Sorted from the audit's
description of each, not from running it. A "+" marks a source that changes its place.

**Same need, one entry:** where several sources say one fact, the first name in the group is the one
entry, and the others go.

## Needs you: a row in Asks, counted on the hand

**The 31 asks that hold something, as today:** `permission`, `terminal`, `question`, `task-question`,
`dispatch`, `pass-on` (while its tasks wait), `sandbox-host` (while a connection is held),
`sandbox-expects`, `persona-allow`, `workspace-removal`, `proposed-change`, `runner-write`,
`runner-dispatch`, `pool-move`, `sign-in`, `sandbox-only`, `signing`, `browser`, `browser-needs-you`,
`browser-site`, `browser-login`, `secret-fill`, `secret`, `run-grant`, `pool-login`, `pool-tool`,
`confirmation`, `budget`, `looping`, `merge-hold`, `held-act`.

**Their pane notices** are the same asks, drawn in the pane: `dispatch-grant`, `browser-sites`,
`paused`, `terminal-prompt`, `task-permission`, `sandbox-blocked` and `sandbox-blocked-tasks` (while
held), `signing-refused`, `sandbox-hosts` (a persona's).

**Added:**

| What is held | Entry, and the sources it replaces |
| --- | --- |
| + A chat of the person's own that stopped before it finished | one entry per chat, with Go on and Dismiss: `chat-failed`, `chat-did-not-start`, `chat-lost-with-the-host`, `memory-ended` (when it ended the chat's program). Several with one cause, such as a session host that ended, are one row. Also a failed task that no running chat waits for. Not a chat the person stopped or ended, and not a turn that finished |
| + A chat whose turn ended on a refusal | one entry per chat: `sandbox-write`, `sandbox-local`, `sandbox-host` with nothing held, `vault` (`vault-refused`), `let-chat-push`, `trust-clone`, `trust-clones`. Only when the refused call was the last call of the turn |
| + Every chat on this machine | `session-host-failing` |
| + Chats of a project, by its runner | `runner-gone` (`pool-runner-removed`, `pool-runner-elsewhere`); `runner-key-changed` (`pool-key-changed`); `pool-pin-changed`; `project-not-held`. Only for a project that is open and runs there; else a line in Notices |
| + Chats of a signed-out profile | the `sign-in` ask (`pool-sign-in-again`, `pool-signed-out`, a `chat-move` that waits for a sign-in) |
| + Pushes, saves and requests on one forge | `forge-sign-in-ended` (`forge-sign-in-needed` in every chat, `save-request-sign-in`, `forge-sign-in-pin-changed`, `-renewal-failing`, `-everyday-holds-workflow`, `-scopes-unknown`, `-second-sign-in-refused`). Only when an open project uses that forge |
| + A project's save | one entry per project: `save-blocked-secret`, `saving-resolving` (`saving-resolve-offered`), `saving-remote-changed` (`saving-remote-not-saved`), `save-request-red`, `save-request-cannot-merge` |
| + A project's chats, by its policy | `policy-prerequisite`, while it is open. Its row opens the dialog it has today, and only there, in the window, is it accepted |
| + A paired phone | `phone-new-key` |
| + Work about to be lost | `disk-full`, once for the machine and not once per chat |

## Worth knowing, went wrong

**In Updates, with the red dot until seen** (about the person's chats and work): `task-failed` (no dot
while the chat that asked still runs and reads the report), `stuck`, `refused-away`, `smart-close`,
`report-undelivered`, `commit-refused`, `root-update-refused`, `question-failed`, `merge-to-check`,
`doctor` (+ "push ask lost", which is kept today and never drawn).

**In Notices, with the red dot until mended or dismissed** (about the setup): `doctor-finding` (a fail),
`runner-link-down` (purlis tries again by itself), `fresh-runner-gone`, `queued-merge-unread`,
`sandbox-answers-unread`, `policy-unreadable`, `alert` (bad ones),
`alerts-unread`, `alerts-stopped`, `session-bus`, `engine-sandbox` (an ask while a chat waits for a
browser), `stale-clone-unread`, + `pools.read`, + `pool-code-file-unreadable`,
+ `dispatch-seals-unread`, + `dispatch-standing-unread`, + `dispatch-project-unread` (with
`dispatch-grants-unread`), + `dispatch-nevers-unread`, `host-forge-not-revoked`, `vault-token-left`.

**Behind the pane's bell, coloured until dismissed** (it is about that chat): `mcp-failed`,
`skills-missing`, `memory-ended` (when the chat went on), `undeclared-program`, `chat-move-failed`, + the
refusals above when the chat went on after them. For a chat not on screen, its row says "2 new blocked".

## Worth knowing, nothing wrong: listed, no mark

**In Updates:** `task-done`, `turn-finished` (one line per chat, not per turn; none when it ended on a
question), `arrived`, `sandbox`, + `away-summary`, + `arrived-files`, + `report-draft`,
+ `smart-close-kept-open`. Under Project: `sandbox-browser-sites`, `sandbox-presets`,
`dispatch-grants`, `dispatch-grants-gone`, `sandbox-hosts` (the project's).

**In Notices, with their button:** `sandbox-offer`, `sandbox-changed`, `sandbox-team-off`,
`nevers-new-key`, `nevers-unvouched`, `doctor-finding` (no fail), `fresh-runner-kept`, `stale-clone`,
`clone-vouch`, `forge-sign-in-replaces`, `pin-dormant`, `project-gone`,
`vaults-waiting`, `pool-mints-without-asking`, `session-host-not-in-the-background`,
`crash-reports-asked-again`, `not-restored`, + the asks `old-harness-plugins` and
`pool-setup`, + `pool-limit-waits`, + `pool-holds-work` (`devices-kept-runner`),
+ `devices-held-runner`, `skill-updates`, `set-aside`.

**Behind the pane's bell:** `draft-ready`, `tasks-share-a-folder`, `by-hand`, `start-found`,
`try-again`, `sandbox-policy`, `skills-changed`, `chat-unsent`, `task-quiet`, `mode-differs`,
`forge-lock-open`, `view-offer` (+ no longer in Notices too), `restart-by-hand`, `persona-grants`. A chat
in no pane has these in its card.

**In Asks:** `chat-quiet` (never counted), `quiet-summary`.

**In the title bar:** the app update, once it is ready to install.

## Results of the person's own act: said where they pressed

**Failed, stays until retried or dismissed:** `window-trouble`, `result` (refused), `input-refused`,
`restart`, `chat-not-hibernated`, `forge-lock-accept-refused`, `asks-snooze-trouble`,
`held-act-ended`, `pool-image-not-changed`, `pool-answer-not-kept`, `pool-unreachable`,
`pool-context-refused`, `pool-connection-refused`, `pool-replace-failed`, `pool-code-reset-failed`,
`pool-older-runner-not-removed`, `pool-setup.where`, `pool-setup.pool`, `dispatch-limits`,
`lock-press-refused`, `allowed`, `network`, `devices-pool-removed`, `devices-held-runner-not-done`,
`devices-kept-runner-not-gone`, `saving-update-left`, `all-chats-trouble`, `dispatch-worktree-kept`,
`work-item-save-refused`, `artifact-regenerate-failed`, `artifact-repin-refused`,
`artifact-unpin-refused`, `agent-identity-action`, `gitlab-access-action`, `persona-mark`,
`browser-proof-refused`, `discard-trouble`, `human-edit-untold`, `phone-mark`,
`skill-studio-switch-refused`, `persona-skill-add`, `skill-grade`, `router-grade`, `skill-grade-stop`,
`router-grade-stop`, `skill-grade-resume`, `skill-grades-start`, `skill-grades-stop`,
`skill-publish-cannot-push`, `-through-a-fork`, `-refused`, `-local`, `-stopped`.

**With Undo, 8 seconds:** `pin-forgotten`, `memory-deleted`, `memory-moved`, `layout-changed`,
`ask-ignored`, `asks-snoozed`, `lines-dismissed`, `skill-change`, `report-sent` (10 seconds).

**Worked, said only if the place does not show it:** `result`, `answer-said`, `network-allowed`,
`port-allowed`, `dispatch-done`, `dispatch-grants-answered`, `pool-image-changed`, `pool-forgotten`,
`policy-accepted`, `sandbox-blocked-tasks-allowed`, `dispatch-merged`, `task-changes-told`,
`skill-publish-opened`, `persona-profile-made`, `agent-identity-removed`, `gitlab-access-removed`,
`pool-forget-logins` (asks before the choice is kept).

## Part of a page or pane that is open: stays there, once

**The page could not be read, said in place of its content:** `pool-connection-unread`,
`pool-setup.read`, `devices-not-read`, `workspace-read`, `repo-refused`, `branches-read`,
`vaults-unread`, `activity-unread`, `question-trail-unread`, `dispatches-unread`,
`task-changes-unread`, `first-task-unread`, `session-record-unread`, `agent-identity-not-read`,
`gitlab-access-not-read`, `skill-policy-unread`.

**On the row it is about:** `pool-newer-runner`, `pool-code-file-newer`, `pool-setup.left`,
`dispatch-project-not-checked`, `grantable-dropped`, `grantable-holds`, `saving-no-forge`,
`save-request-waits`, `agent-identity-one-login`, `gitlab-access-one-login`,
`persona-profile-missing`, `check-reporter-fault`, `phone-mark-late`, `skill-need`, `skill-review`,
`skill-banner`, `draft-out-of-date`, `studio-chat`, `skill-source-unconfirmed`,
`skill-policy-applies`, `skill-grade-plan-changed`, `router-grade-plan-changed`,
`skill-grade-running`, `router-grade-running`, `skill-grade-not-listening`,
`router-grade-not-listening`, `skill-grade-ended`, `router-grade-ended`, `skill-grade-end`,
`router-grade-end`, `skill-grades-running`, `skill-grades-not-listening`,
`skill-grades-stopped-short`, `settings-workspace-gone`, `settings-no-workspace`, `not-remembered`,
`no-machine-store`.

**The pane's own state, where its terminal stood or in its head:** `chat-ended`, `chat-hibernated`,
`chat-move` (waits for the turn), `restart-not-yet`, `restart-waits-for-the-turn`, `restart-running`,
`engine-download` (in the browser's pane).

## Only a record: in the chat's Activity, Doctor or the changelog, never announced

`session-saved`, `chat-resumed`, `chat-untaken`, `chat-guessed`, `chat-fresh`, `chat-moved`, `resumed`,
`browser-ask-ended`, `question-closed`, `task-question` (an agent answered it), `browsers-at-quit`,
`slow-start`, `session-host-another-build`, `policy-watch-announced`.

**Never:** `alerts-elsewhere` (that project's own number says it), `chip-explained` and
`where-you-answer` (first-time tips: the place itself has to explain itself), `specimen-notice` (a
sample, not an event).
