# A prompt is known to be empty by proof, 2026-12-29

Amends [When a prompt is known again](2026-12-29-when-a-prompt-is-known-again.md), for #10601. It
rests on [what the harnesses leave in their prompts](2026-12-29-what-the-harnesses-leave-in-their-prompts.md).

It applies to the session host's own copy of what each prompt holds. Nothing reads that copy yet:
whether a phone's message is typed is still the window's answer, by the rules as they were.

## The proof

A line sent during a turn left the prompt not known until the person sent another at rest. The host
now also knows it from the harness: **the prompt is empty when the harness reports that it took
exactly the line the host typed**. Had anything else been in the prompt, it would be in the report.

All of this must hold:

- The report is the whole prompt, and equals the whole line the person's keys made. Only white space
  at both ends may differ. A line with a paste, a key that can't be followed, or text purlis put there
  is never a whole line.
- No key was written after that line's Enter.
- No line sent before it, and not yet reported, has the same words or could not be followed whole. Of
  two equal lines, only the second report proves anything. The host keeps the lines not yet reported,
  up to 32. Past that, nothing is proven for the rest of that run.
- The host saw every key since the chat's program started. After one it did not see, nothing makes
  the prompt known for the rest of that run: the key may have been a Ctrl+S. **Bytes that don't say
  whose they are count as a key not seen.**

**A chat the next host takes back is not known for the rest of its run**, whatever its harness: keys
may have gone in between the two hosts.

An interrupt, an idle notice and a turn's end prove nothing. A key after the proof is followed by the
rules as they were.

**After a Ctrl+S**, two later lines are still needed, and only lines reported whole count. The words
put aside come back as the first line's turn ends, so the second counts only if it was sent once that
turn was over: with no work of the chat's own out, and a minute after its end or once the harness said
it sits idle. A hook may stop a turn from ending, and it then goes on with nothing said.

**Only for Claude Code and Codex**, whose prompts were measured. Any other harness keeps the rules as
they were.

## What the host may hold

Until now the host held how much was typed at a prompt, and never the words. **That changes: for a
Claude Code or Codex chat, the host holds the line being typed until Enter.** It must, to compare it
with what the harness reports.

- It is held in memory alone, and only up to the longest line followed. Past that, the prompt is not
  known.
- It is held only for the harness's own chat, never a shell, and only where it may prove something:
  none is held once a key was not seen, in a chat taken back, or past the 32 lines.
- It is never held while the harness may show a question: from the moment it asks until a turn begins
  or ends.
- It is not held before the run's first report of a prompt or of its session's start, nor after a line
  that starts with `/` or was not followed whole, until the next such report. Either may show a dialog
  no hook tells of, such as a sign-in.
- It is wiped at Enter, when the prompt is cleared, when what it holds stops being known, and when the
  program ends.
- It is in no file, log, event or crash text, and is not handed to the next host.

**What is left**: a dialog the harness opens on its own later in a run, with no hook that says so. What
is typed there is held as a line would be, in memory alone, until Enter.

After Enter, the host keeps a digest of the line until the report comes. The hook reports a digest of
the prompt, never the prompt. Both are keyed by the chat's prompt key, which is made anew for each
start and never logged. The report's digest is dropped before the report is kept anywhere
([`plane-format.md`](../../plane-format.md)).
