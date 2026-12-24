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
The person opens the app with Face ID, and the computer is theirs. What a phone does is held to the
same rules as before. What it reads is shown, masked.

## What a phone reads

- **Every chat a harness runs, in the run the phone saw** (`forphone::may_read`): resumed, taken back
  from the session host, on a runner, or outside a sandbox. A shell tab is still not read, and
  nothing of what it says or where it works is told in a list either.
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

## What the masks know

- **What the window read or stored**, as before.
- **What a `purlis` command read or stored in a chat**, sandboxed or not: the command tells the
  window the value over the chat's own hook socket (`VaultValueRead`,
  `crates/purlis-core/src/secrets/tells.rs`) before it goes on. The window remembers it as it
  remembers its own, as digests and never as itself, and nothing is written down on the way. The
  command goes on whether or not the window took it, and waits for it at most two seconds.

## What this costs

The masks hide the values purlis has read since it started and what has a credential's shape. The
ruling accepts that bound for a phone the person has paired and unlocked.
