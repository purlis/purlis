# Amended for #10078: a phone is given every open chat's name, 2026-12-20

Amends ADR 0068 §5 as amended for #9913 ([a phone reads what its screens show](2026-12-19-amended-for-9913-a-phone-reads-what-its-screens-show.md)).
It replaces that amendment's line *"A chat's name is given only where a read of the chat would be
sent."* Nothing else in it changes.

## Why

A read of a chat is sent only for a chat the window started itself since it began, as a new
conversation, whole in a sandbox it composed that keeps every vault out. A Claude Code chat on its
own sandbox is never whole, and after the app restarts or updates every chat is one taken back
from the session host. Very few chats pass that check, so the paired phone was given almost no names,
and it listed every chat as *Chat N*. A list where every chat looks the same is no help to the
person.

The check is there for a chat's **words**, which may hold a secret this window never saw. A chat's
name is not its words: it is the label the person gave it, or purlis's own default (the persona
or harness and the chat's number, such as `steward 3`). The phone already gets every chat's asks,
masked, with no such check.

## What changes

- **A chat's name is given for every chat the window has open**, masked as a read is. A name that
  cannot be masked is still left out, and the phone shows *Chat N* for that one.
- **What a chat said stays behind the read check**: a finished chat's first line, its report, its
  changes and its screen are sent only where a read would be, as before.
- **The phone is given nothing more**: a chat's name and its project's name, as client protocol
  1.2 already carries them. No protocol changes.
