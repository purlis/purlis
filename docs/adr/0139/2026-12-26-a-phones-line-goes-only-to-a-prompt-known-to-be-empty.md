# A phone's line goes only to a prompt known to be empty, 2026-12-26

Amends
[ADR 0139](../0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md),
for #9764. A message from a phone is handed to a chat by the chat's own hook, at the turn a line of
purlis's own starts. This says when that line is typed. Step two, typing into a terminal from a
phone, keeps the safeguards of §3.

**The line is typed only where the chat is at rest and its prompt is known to be empty.** Everywhere
else nothing is typed, and the phone is told at once what to do on the computer.

What a prompt holds is read from the keys the person sent on this computer and from what purlis
itself typed there. It is never read from what the terminal shows.

## Known to be empty

- The chat was started by this window, and every key since was followed: letters, a paste of one
  line, Backspace, and Ctrl+C in a chat at rest.
- A line that was sent is taken: a turn of the chat's own has begun since.

## Known to hold something

- **Words the person typed and has not sent**, whichever turn they were typed in. Enter, Backspace
  or Ctrl+C clears them.
- **A prompt purlis typed for the person to send.** Enter or Ctrl+C clears it. Backspace does not,
  because purlis does not follow how much of it is left.

## Not known

- After a key that is not followed: Escape, an arrow, Tab, a new line in the prompt, a paste of
  several lines, a line over 4096 bytes. It may have changed the words or opened a menu.
- After Ctrl+C while the chat is not at rest, unless the prompt was already known to be empty. It
  may stop the turn and leave the words.
- After keys the session host did not take.
- In a chat a relaunched window reattached to, whose earlier keys it did not see.

A line the person sends there makes it known again, once its turn begins. The end of a turn does not.

Keys sent while the harness shows a prompt of its own may go to that prompt. A digit alone is an
answer to it. An option picked with an arrow and Enter leaves the chat's prompt as it was known
before.

## Held until the chat's own next turn

**A line the person sent holds a phone's line back until the chat's own next turn begins.** The line
may be a command of the harness's own, whose menu no hook reports, and one sent during a turn may run
only once that turn is over. So neither the end of a turn nor a helper's hook clears it.

A line that begins no turn of its own keeps the phone's line back until the person sends one that
does. The phone is told to send the chat a message at the computer, which is that line.

## What this does not decide

- Lines purlis types about reports go by the keys since a turn last began or ended (#10565).
- What a chat reattached after a relaunch, or one whose home has no window, does without a line sent
  at its pane (#10601).
