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
  two equal lines, only the second report proves anything.
- The host saw every key since the chat's program started. After one it did not see, nothing makes
  the prompt known for the rest of that run: the key may have been a Ctrl+S.

An interrupt, an idle notice and a turn's end prove nothing. A key after the proof is followed by the
rules as they were.

**After a Ctrl+S**, two later lines are still needed, and only lines reported whole count.

**Only for Claude Code and Codex**, whose prompts were measured. Any other harness keeps the rules as
they were.

## What the host may hold

Until now the host held how much was typed at a prompt, and never the words. **That changes: for a
Claude Code or Codex chat, the host holds the line being typed until Enter.** It must, to compare it
with what the harness reports.

- It is held in memory alone, and only up to the longest line followed. Past that, the prompt is not
  known.
- It is held only for the harness's own chat, never a shell, and never while the harness shows a
  question.
- It is wiped at Enter, when the prompt is cleared, when what it holds stops being known, and when the
  program ends.
- It is in no file, log, event or crash text, and is not handed to the next host. A chat the next host
  takes back is not known.

After Enter, the host keeps a digest of the line until the report comes. The hook reports a digest of
the prompt, never the prompt. Both are keyed by the chat's prompt key, which is made anew for each
start and never logged. The report's digest is dropped before the report is kept anywhere
([`plane-format.md`](../../plane-format.md)).
