# Amended for #9913: a phone reads what its screens show, 2026-12-19

Amends ADR 0068 §5 as amended for #9764 ([a phone stops and sends](2026-12-18-amended-for-9764-a-phone-stops-and-sends.md)).
It builds on [ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §2,
which has a client read a report, a diff and a chat's masked screen by id when it shows them.
The session protocol number below (1.119) follows 1.118, which #9947 takes.

## What every screen shows

- **The window says it, and the host holds it in memory.** For each project it holds, the window
  gives its host the project's name, each open chat's name, each chat that finished a turn and
  waits for the person, and whether the person is Quiet or away (session protocol 1.119,
  `phone_summary`). The host carries them in every phone's snapshot and changes (client protocol
  1.2). What a link said goes with the link.
- **A finished chat shows the first line of what it said last**, masked as a read is below, or
  nothing of it where it cannot be.
- **A phone of client protocol 1.1 is sent no change it does not know.**

## A read of a chat

- **Only when the phone asks, and only for the run it saw.** A read names the chat by the id the
  host lists it by, and its run. Nothing read is part of a snapshot or a change, kept, written or
  logged by the host, and a read is no action: it is not recorded.
- **The window reads it and masks it.** The host holds no chat's words and none of the vault
  values the window read, so it masks nothing itself. It hands the read to one window that holds
  the chat's project (`read_for_a_phone`, answered `phone_read`), the one that linked last, with
  what the chat's terminal shows where the read is of its screen. With none, the read is refused.
- **What is masked:** every value the window's process read from a vault, and every
  credential-shaped stretch.
- **Nothing is sent where purlis is in doubt, and the phone says to open it on the computer.**
  That is so where the window could not remember a value it read; where the text holds a control
  character other than a line's end or a tab; where a stretch to mask runs over a line's end;
  where, on a screen, a value runs on from one line into the next; where the masked text still
  holds what a mask finds; for a chat that does not run in its sandbox, which may have read a
  secret in a process of its own; for the changes of a chat with no branch of its own; and where
  the window answers with another kind of read than was asked.
- **A phone removed while a read is at work is sent nothing of it.**
