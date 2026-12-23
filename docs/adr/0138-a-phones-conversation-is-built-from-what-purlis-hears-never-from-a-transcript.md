# A phone's conversation is built from what purlis hears, never from a transcript

Status: **accepted** (2026-12-21) by the operator, who ruled: accept the recommended plan. The
conversation is a turn record built from what purlis hears, masked with `forphone`, kept in
memory per run and never read from a harness transcript file; the first version holds at every
level, with the limits as written. Ticket #9917; the read it
decides the source of is #10104 (client protocol 1.5). It leans on
[ADR 0073](0073-a-harness-is-declared-as-data-and-a-chat-runs-it-at-one-of-three-levels.md)
(three levels), [ADR 0076](0076-a-run-moves-only-by-a-named-cause-and-a-chats-state-is-read-from-its-runs.md)
(nothing parses harness output to decide anything),
[ADR 0079](0079-search-runs-on-derived-sqlite-indexes-one-per-project-clone-and-one-per-machine.md)
§6 (a harness's own transcript files are not read), [ADR 0080](0080-a-level-3-chat-is-an-acp-client-session-and-its-acp-adapter-program-is-the-users.md)
(a level-3 chat draws its transcript in its pane) and
[ADR 0135](0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) (a client reads
long things by id). Nothing here changes code.

Amendments are files of their own, in [`0138/`](0138/).

## The question

A chat opened on the phone should read as a conversation: what was asked, what the chat did and
answered, the tasks it started and its asks. Where may that text come from, for each harness and
each level, when purlis never parses harness output to decide anything?

## What purlis already holds

| What | Where it comes from | Kept |
|---|---|---|
| **A chat's last message of each turn** | The `Stop` hook's `last_assistant_message`: Claude Code and Codex hand it; purlis's own opencode plugin sends it | The window's ledger, in memory, the last 4 per chat (`dispatched::SAID_KEPT`), masked again whenever a vault value is read |
| **What the person typed** | The `UserPromptSubmit` hook's `prompt` (Claude Code, Codex; opencode's `chat.message` through purlis's plugin) | Not kept: only salted digests, for skill and curation marks |
| **The commands a chat ran** | `PreToolUse` / `PostToolUse` | For a task alone: its last 20 command lines, one line each, masked (`dispatched::Ran`) |
| **A message sent from a phone** | The phone's `Send` act, with its id | The act's record; the text is delivered, not kept |
| **Asks and their answers** | Hooks, the level-3 protocol, purlis's own asks | Open asks in the snapshot; answers in the audit store, as metadata |
| **Tasks started and their reports** | purlis's dispatch records | The ledger and the plane |
| **The branch's changes** | git | Read on demand (1.2) |
| **A level-3 chat's turns** | Typed items of ACP or the harness's own protocol: messages, tool calls, plans | Drawn in the pane; not kept by purlis |

The phone already reads a chat's report and changes (1.2, #9913). The window masks them, because
only it holds the vault values it read (`secrets::forphone`). It sends them only for a chat it
started itself, as a new conversation, in a sandbox that keeps every vault out, and only what the
chat said since that start (`forphone::may_read`). Anything it cannot be sure of answers *open it
on your computer*.

## The options

**A. Only what purlis already keeps.** Messages sent, final messages, asks, task starts and ends.
No new source.

**B. A turn record from hooks and the protocol.** A, plus the person's prompt and a one-line
entry per command or tool call, from fields the harness's hooks already hand purlis by name; at
level 3, the protocol's typed items. Kept by the window, in memory, for the run.

**C. The harness's own transcript file, for display only.** Claude Code's session file
(`transcript_path` in every hook), Codex's session log, opencode's stored messages, each read and
turned into entries, never used to decide.

**D. A conversation archive purlis writes.** B's entries, masked and written to disk so they
survive a restart (ADR 0079's transcript archive, KN-31).

The terminal screen is not an option here. It is the chat's third tab, **Screen**, shown as drawn
and masked; reading turns out of it would be parsing output.

| | A. What purlis keeps | B. Turn record | C. Transcript file | D. Archive |
|---|---|---|---|---|
| **Masking** | `forphone` per text, as the report is today | Same, per entry | Same masks, but over text purlis never saw arrive: tool output, files read, a resumed conversation's past. Far more to miss | Same as B, masked at write and again at read |
| **Shows** | What the chat answered at each turn's end; not what was asked at the computer | What was asked, what it ran, what it answered | Everything, tool output included | B, across restarts |
| **Size and paging** | Small: a few messages | Bounded in memory per run; pages of entries | Files of many megabytes; paging over a format purlis does not own | Bounded on disk; pages |
| **Breaks per harness** | Nothing new | A hook field renamed: caught by the nightly harness run (TS1), as the report is | A format change, silently, at any release; a harness that keeps no file, or keeps it elsewhere | As B |
| **Level 1** | Only purlis's side | Only purlis's side | A file might exist, but nothing says which | As B |
| **Cost** | Least | Small: one more read, one ring of entries per chat | A parser per harness and version, kept forever | B plus a new store, retention and deletion |
| **New store** | None | None | None, but reads files outside purlis | A Machine-tier store |

C is what ADR 0079 already refused for search, for the same reasons: the files are not masked,
they are in the harness's format and place, and a harness may move or delete them. It also
weakens the phone's read rule: a transcript holds what earlier runs and tools saw, not only what
came through purlis since the chat's start.

## The decision

**A phone's conversation is the turn record: what purlis hears through each harness's hooks, its
level-3 protocol, and its own acts and records. purlis never reads a harness's transcript file
for it. The record is display only: nothing in it moves a run, answers an ask or decides
anything.**

1. **The window keeps it and masks it**, as it keeps and masks a report today. It is held in
   memory, per run, and written nowhere. The session host relays reads and holds none of the
   words.
2. **The read rule is the report's.** A phone reads the conversation only of a chat that
   `forphone::may_read` allows, and only what was heard since that chat's start. For any other
   chat it is told to open the conversation on the computer.
3. **Each entry is masked on its own**, when kept and again when read. An entry that cannot be
   masked is sent as *withheld*, and the rest still reads.
4. **Display only.** Entries come from named hook fields and protocol items purlis already
   receives. No entry is read to choose a state, an answer or a next step (ADR 0076).

### What each harness gives

| Harness and level | What was asked | What it did | What it answered | Asks, tasks |
|---|---|---|---|---|
| **Claude Code, level 2** | `UserPromptSubmit.prompt` | `PreToolUse`: tool and command line | `Stop.last_assistant_message` | yes |
| **Codex, level 2** | `UserPromptSubmit.prompt` | `PreToolUse` | `Stop.last_assistant_message` | yes |
| **opencode, level 2** | `chat.message`, by purlis's plugin | tool events, by the plugin | the plugin's last message | yes |
| **Any harness, level 3** (ACP, Codex app-server, opencode server) | the prompt purlis sent | typed tool calls and plan | typed message items | yes |
| **A remote chat** | what purlis sent | what its vendor reports | what its vendor reports | yes |
| **Any harness, level 1** | messages purlis sent | nothing | nothing: "Its words are on its screen" | yes |

### First version, for every harness

- **Entries:** a message sent (from a phone or by purlis, *waiting* until the next turn starts,
  then *delivered*); a prompt typed at the computer; a command run, one line, as `Ran` is today;
  the chat's answer at each turn's end; an ask and how it ended; a task started and its report's
  first line.
- **Level 3 in the first version** keeps only each turn's prompt, tool call titles and final
  message, so every level reads the same.
- **Limits:** the last 200 entries or 256 KiB per chat, whichever comes first; an entry's text at
  most 8 KiB, cut with *the rest is on your computer*. A page is at most 50 entries and 64 KiB,
  well under a read's frame.
- **Never sent:** a command's output, a file's contents beyond the diff (1.2), anything typed
  into a terminal, a shell, a vault value, or a secret purlis handed out.

### Later

1. **Streaming at level 3**: a turn's message as it is written, followed and not polled.
2. **The archive (D)**, once KN-31 builds it, so a conversation survives a restart and a resumed
   chat can be read. It names its tier then, Machine, device-bound.
3. **A resumed chat**: readable only once purlis can show it handed out every secret the earlier
   runs had, which the archive makes possible.
4. **Tool output, short and masked**, for level-3 tool calls that type it, if the operator asks.

## Protocol 1.5, sketched

Not made here. #10104 makes it. All fields are optional, so 1.3 and 1.4 phones and homes keep
working (ADR 0135 §7).

```text
FromClient::Read { id, read: ReadOf }
ReadOf    { chat, run, what: Reads::Conversation, page?: Page }   # new kind; page new, optional
Page      = { before: EntryId } | { after: EntryId }              # none: the newest page

ReadShown::Conversation {
  entries: [Entry],          # oldest first, at most 50 and 64 KiB
  earlier?: EntryId,         # set where older entries are still held
  from_start: bool,          # false where older entries were dropped
}
Entry { id: EntryId, at: u64, turn?: String, kind: EntryKind }
EntryKind =
  | Sent      { text, by: "phone" | "purlis", act?: u64, state: "waiting" | "delivered" }
  | Asked     { text }                      # a prompt typed at the computer
  | Ran       { line, exit?: i32, failed: bool }
  | Answered  { text }                      # the turn's final message, Markdown
  | Ask       { ask, title, outcome? }
  | Task      { chat, name, ended?: { outcome, says? } }
  | Withheld  {}                            # this entry could not be masked
```

A phone follows by reading again with `after` when its snapshot shows the chat's turn or last
activity moved; no new follow frame. A kind a phone does not know is skipped. The answers a read
already has (`OpenOnYourComputer`, `TooLarge`, `Gone`, `Refused`) keep their meaning.

## What this costs

- **purlis now keeps the person's prompts in memory**, where it kept only digests. They are
  masked and never written, but they are words it did not hold before.
- **The conversation is lost when the window restarts**, until the archive. A phone then shows
  what came after.
- **Many chats are not readable**: any chat resumed, taken back from the session host, or started
  outside the sandbox. This is the report's rule, kept on purpose.
- **Masks find what purlis handed out and what looks like a credential.** A secret the chat read
  from a file in the repository, in no known shape, would show. That holds for today's report as
  well.
- **A hook field can change in a harness release.** The nightly harness run measures each field
  this record uses, as it does for the report.

## Rejected

- **Reading the harness's transcript file (C)**, even for display only: unmasked, in a format
  purlis does not own, and it breaks the read rule's promise of *since this chat's start*.
- **Only what purlis keeps today (A)**: it cannot show what was asked at the computer, so the
  screen does not read as a conversation.
- **Parsing the terminal's screen into turns**: that is parsing output. The screen stays a tab of
  its own.
