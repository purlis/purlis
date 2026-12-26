# The key bar may send four Ctrl keys, 2026-12-26

Amends
[ADR 0139](../0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md)
§3, *What is typed*, for #10569. The operator ruled that the phone's key bar may have a short Ctrl
list, without Ctrl+C and Ctrl+D. The list below is the one drawn in the prototype they accepted
with
[ADR 0140](../0140-a-phone-may-fit-a-chats-terminal-to-its-width-while-it-is-open-there-and-the-computer-wins.md).

§3 left every Ctrl key out, because in some harnesses one changes the permission mode or quits.
That is true of some of them, not of all.

## Which keys

| Key | What it is there for | From the phone |
|---|---|---|
| Ctrl+O | Expand what the harness has folded | Yes |
| Ctrl+R | Search earlier lines | Yes |
| Ctrl+U | Clear the line being written | Yes |
| Ctrl+L | Draw the screen again | Yes |
| Ctrl+C | Interrupts, and quits some harnesses | **No** |
| Ctrl+D | Ends the input, and quits some harnesses | **No** |
| Any other Ctrl key, and Shift+Tab | | **No**, as before |

- **What a key does is the harness's own**, and another harness may use it for something else. Before
  #10569 ships the list, each key is tried in each harness we ship. One that quits a harness or
  changes its permission mode there is not offered for that harness.
- **They are named keys, like Enter and Escape.** The phone sends the name, and the home makes the
  byte. The home refuses any Ctrl key not on the list, whatever the phone's page shows.
- **Adding a key to the list is a new amendment.**
- **To stop a chat, the phone has Stop**, which asks first. It needs no Ctrl+C.

## What does not change

**Typing from the phone is the phone's second step, #10569.** This amendment adds keys to that step
and builds nothing. Every safeguard of §3 holds for these keys as for any other: off until it is
turned on at the computer, opened with Face ID, refused while an ask is open or at a secret prompt,
held to the rate limit, and logged before it reaches the terminal.
