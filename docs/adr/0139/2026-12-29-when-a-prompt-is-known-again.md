# When a prompt is known again, 2026-12-29

Amends
[A phone's line goes only to a prompt known to be empty](2026-12-26-a-phones-line-goes-only-to-a-prompt-known-to-be-empty.md),
for #10601. That rule stays: a phone's line is typed only where the chat is at rest and its prompt is
known to be empty. This says more exactly when it is.

## A turn that was stopped

The amendment of 2026-12-26 kept a prompt known to be empty through a Ctrl+C in a turn. It does no
longer. **After a turn is interrupted, by the person or by purlis, what the prompt holds is not
known**, whether it was empty before or not: the harness may put the last line sent back there.

It is known again once the person sends a line after a minute at rest, and that line's turn begins.

## Ctrl+C at rest

Ctrl+C is read as clearing the prompt only where no turn can be running:

- The last turn ended a minute ago, or the harness has said since that the chat sits idle. A hook may
  stop a turn from ending, and it then goes on with nothing said.
- No turn of the chat has gone on that way, and none has ended with work of the chat's own out.
- No line is still to be taken, and none was let go of that may still run.

Anywhere else, what the prompt holds is not known after it.

## A chat thought to be in a turn

A turn that is stopped says no end. So that a chat is not refused for the rest of its run, it is read
as in no turn once its harness says it sits idle. Without that word, a line sent after a minute at
rest counts as one sent at rest.

## Words put aside

Ctrl+S may put the words in the prompt aside, and they come back once the next line is sent. The
prompt is known again once two later lines are taken.

## Keys at a question the harness shows

An arrow and Enter still leave the chat's prompt as it was known. Letters typed after the arrow do
not: they may be in the chat's prompt.
