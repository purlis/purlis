# Amended for #9913: a phone reads what its screens show, 2026-12-19

Amends ADR 0068 §5 as amended for #9764 ([a phone stops and sends](2026-12-18-amended-for-9764-a-phone-stops-and-sends.md)).
It builds on [ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §2,
which has a client read a report, a diff and a chat's masked screen by id when it shows them.
This first version reads the report and the diff. **The terminal screen comes later, with the
chat view**: until then the home sends none, and the phone says to open the chat on the
computer.

## What every screen shows

- **The window says it, and the host holds it in memory.** For each project it holds, the window
  gives its host the project's name, each open chat's name, each chat that finished a turn and
  waits for the person, and whether the person is Quiet or away (session protocol 1.119,
  `phone_summary`). The host carries them in every phone's snapshot and changes (client protocol
  1.2). What a link said goes with the link.
- **Only to a host that takes it, and only while a phone is paired.** The window gives none to a
  host before 1.119, and none while the host says no phone is paired with it. It makes the
  summary on a thread of its own, so no ask waits on it.
- **Names are masked as a read is below**, a project's and a chat's alike, and a name that cannot
  be is left out. A chat's name is given only where a read of the chat would be sent.
- **A finished chat shows the first line of what it said last** only where a read of the chat
  would be sent, and only what the window heard it say since this start, masked; elsewhere it is
  listed with none of its words.
- **A phone of client protocol 1.1 is sent no change it does not know.**

## A read of a chat

- **Only when the phone asks, and only for the run it saw.** A read names the chat by the id the
  host lists it by, and its run; the window checks both. Nothing read is part of a snapshot or a
  change, kept, written or logged by the host, and a read is no action: it is not recorded. A
  phone has at most two reads at work at once.
- **The window reads it and masks it.** The host holds no chat's words and none of the vault
  values the window read, so it masks nothing itself. It hands the read to one window that holds
  the chat's project (`read_for_a_phone`, answered `phone_read`), the one that linked last. With
  none, the read is refused.
- **Only of a chat whose every secret came to it through that window.** The window started the
  chat itself, since it began, as a new conversation; composed its sandbox, which holds the
  chat's whole program and keeps every vault's storage from it; and the chat runs in it. A chat
  taken back from the session host after the window started again, one whose start resumed an
  earlier conversation (a Restart, or a relaunch after the app restarted or was updated), one a
  runner composed, and one whose sandbox holds only the commands it runs are not read: the phone
  says to open it on the computer.
- **A report is what the chat said last since this start, as the window heard it.** What an
  earlier run said, and what the session host hands back of what an earlier window heard, is not
  sent: a chat whose last words are those is answered as one to open on the computer.
- **What is masked:** every value the window's process read from a vault, and every
  credential-shaped stretch, after a line's carriage return is read as its end and every
  character that draws nothing is taken out.
- **Files in the changes view are shown as they are, as on the computer**, with the masks above.
- **A change is sent as its hunks**, each with three lines around it and a stretch shorter than
  four lines between them sent whole, and the number of lines on each side. A file is never sent
  whole. Each side is masked whole before its lines are cut, so a stretch over several lines
  withholds the change.
- **Nothing is sent where purlis is in doubt, and the phone says to open it on the computer.**
  That is so where the window could not remember a value it read; where the text holds a control
  character other than a line's end or a tab; where a stretch to mask runs over a line's end;
  where the masked text still holds what a mask finds; for the changes of a chat with no branch
  of its own; and where the window answers with another kind of read than was asked.
- **A read larger than half a control frame as JSON, or not made within ten seconds, is answered
  as too large**, and the phone says to open it on the computer.
- **A phone removed while a read is at work is sent nothing of it.**
