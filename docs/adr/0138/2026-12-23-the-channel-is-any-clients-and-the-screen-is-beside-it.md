# The channel is any client's, and the screen is beside it, 2026-12-23

Amends [ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md),
for #9918, as
[ADR 0139](../0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md)
§1 rules.

- **`Asked` means that the person prompted the chat, wherever they did.** At the computer is only
  where it happens today.
- **A client that does not know a `Sent` entry's `by` still draws the message.** It reads the word
  as `other`, and no home sends that one.
- **The screen may show what was typed at the computer.** A phone that watches a chat's terminal
  (client protocol 1.6) sees what that terminal shows, masked, and so a prompt as it is typed. No
  entry of the conversation is made from it.
