# A phone shows chats by default, 2026-12-24

Amends
[ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md),
and §2 of
[ADR 0139](../0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md)
(*Which screens*), for #9917.

A phone read a chat only where this window had started it, as a new conversation, in a sandbox that
held its whole program and kept every vault out. Most chats on a real computer are not that, so the
phone showed nothing of them.

**The operator's ruling:** *"Show chats by default, mask vault secrets, no whole chat withheld."*
The person opens the app with Face ID, and the computer is theirs. purlis is strict about what a
phone does and loose about what it reads.

## What a phone reads

- **Every chat a harness runs, in the run the phone saw** (`forphone::may_read`): resumed, taken back
  from the session host, on a runner, or outside a sandbox. A shell tab is still not read.
- **Its report** is what it said last, in this run or in the one it goes on from.
- **Its conversation** is what purlis heard of this run. Where the chat was resumed or taken back,
  the phone says that the earlier messages are on the computer. Where nothing was heard yet, the
  conversation is empty and is not withheld.
- **Its changes and its screen**, with a line, a row or a file in doubt hidden by itself
  ([ADR 0139, as amended the same day](../0139/2026-12-24-what-is-in-doubt-hides-its-own-rows.md)).

## What does not change

- Every text is masked before it leaves the window, and an entry that cannot be is withheld alone.
- What a phone does still needs what it needed: this is about reading only.
- A read of another run than the phone saw is refused.

## What this costs

**The masks know the values purlis read since it started, and the shapes of credentials.** A value
that a chat came by in another way, or before purlis was restarted, and that has no such shape, is
shown as it stands. The old rule left out the chats where that could happen. The ruling accepts it
for a phone the person has paired and unlocked.
