# A prompt is known over the home's own restart, 2026-12-30

Amends
[The window asks its session host whether a prompt is empty](2026-12-30-the-window-asks-its-session-host-whether-a-prompt-is-empty.md)
and
[A prompt is known to be empty by proof](2026-12-29-a-prompt-is-known-to-be-empty-by-proof.md), which
both say that a chat the next host takes back is never known, for #10601.

A session host that systemd starts again leaves its chats running, and the next one takes them back
(ADR 0068 as amended). Until now their prompts were *not known* for the rest of the run, so after
such a restart a phone's message went to none of them.

**This is so for a restart of one version, and not for an update.** Each version of a server's host
has a systemd unit of its own, and systemd keeps a chat for that unit alone. So a new version starts
beside the old one and is handed none of its chats
([ADR 0068, as amended for #10464](../0068/2026-12-26-amended-for-10464-and-10465-what-a-chat-that-outlives-its-host-keeps.md)).

## What the next host is told

**One value for a chat: nothing, or something.** With it goes the name of the chat's harness, whose
rules the next host follows. Never the words, how many there are, when a key was typed, or anything of
a question or a shell.

**It goes into the memory systemd already holds for each program**, sealed, and into no file
([`plane-format.md`](../../plane-format.md)). A chat can neither read nor write it.

**It is said once, as the host is told to stop and be started again:**

1. The host takes no more keys for the chat. A key that comes later is refused, and who sent it is
   told that it was not typed.
2. It waits until every key it took is in the chat's terminal, one second for all chats together.
3. It writes the value down.

If the value can't be written, the chat takes keys again and its prompt is *not known*. Everything
written down at any other time says nothing of the prompt, so after a crash it is *not known*.

**The last host says it only of a chat at rest whose line nothing else bears on.** It says nothing
after a line whose turn has not begun or has just ended, where the next turn may be one that no line
began, after a Ctrl+S, after a key it could not follow, in a paste that has not ended, or while a
question may be shown.

**The next host removes the value before it uses it**, and before anyone may type. It counts only for
the same chat, run, process and start time.

**What the chat does in between makes it *not known*:**

- **The last host hears a line of the chat's after it wrote the value down.** It writes the chat down
  again without the value, before it answers that hook or any later one of the chat's. A hook that gets
  no answer keeps its line.
- **A hook of the chat's kept a line that no host heard**, whatever the line is. The next host looks
  before it uses the value, each time it is asked about the prompt or a key is typed, and as it drains
  the line. One found before the value is used leaves the prompt *not known*. One found later does so
  until a turn of the chat's own ends, or its session starts anew, in the next host's hearing.
- **The chat is sandboxed.** Its hooks can't keep a line, so nothing would tell of one that was lost.
  Its prompt is *not known* until a turn of its own ends, or its session starts anew, in the next
  host's hearing.

**A copy of a line the next host heard is no such line**
([#11121](https://github.com/purlis/purlis/issues/11121)). With no window a hook keeps a copy of each line,
though the host heard it. The host knows a copy by the id the line was delivered under and by all it
says, and only where it checks under the chat's own key. It remembers a line once it has taken in what
the line says of the prompt, and never from a drain.

**What it can't tell counts as a line that no host heard:**

- a line with no id, cut, changed, signed under another key, or that can't be read;
- a line the host before it heard, or one it has itself let go of: it remembers the last 4096 lines of all
  chats together;
- a line that a hook is still writing, or that is still being heard;
- a line that comes or goes while the host looks;
- any line, where the chat's hooks kept more than 64 files.

**What the last host did not say is taken at its worst.** An Escape may have been typed before, so a
last letter taken back leaves the prompt *not known*. Work of the chat's own may have been out, so only
a prompt heard as it was sent takes a line.

A host older than this passes over the value. One that finds none reads *not known*.

## A paste

**A paste that has begun counts as words until it has ended.** Then it is followed as usual.

**It ends only by its end marker, by a key that could not be delivered, or by a new run of the chat's
program** (#11139). A turn that begins or ends does not end it. The end marker of a later paste does.

**A Ctrl+S inside a paste counts as words put aside too.**

**Not measured:** what Claude Code and Codex do with a paste whose end marker never comes, or comes much
later. What was measured of them is whole pastes alone
([ADR 0061](../0061/2026-09-27-02-a-prompt-is-read-whole-and-the-operator-s-input.md)).

## A home with no window

With no window there is nobody at the pane, so the host's word alone decides. Whatever comes to type a
phone's message there keeps to this:

- **A phone's message is typed only where the host knows the prompt to be empty and the chat is at
  rest.** It looks and types in one step.
- **At *something* or *not known* it is not typed**, and the phone is told why.
- **The home never types to find out or to clear the prompt.** A Ctrl+C, a Ctrl+U or an Escape may stop
  a turn, answer a question or throw away the person's words.
- **The way out is to end the chat and start it again on its conversation.** Its prompt is then empty,
  and known to be.

**This is the steward's ruling, and the person may overturn it.**
