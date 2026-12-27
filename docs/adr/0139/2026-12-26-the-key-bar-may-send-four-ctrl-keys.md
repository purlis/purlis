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
| Ctrl+U | Clear the line being written | Yes, but see *The person's own words* |
| Ctrl+L | Draw the screen again | Yes |
| Ctrl+C | Interrupts, and quits some harnesses | **No** |
| Ctrl+D | Ends the input, and quits some harnesses | **No** |
| Any other Ctrl key, and Shift+Tab | | **No**, as before |

- **What a key does belongs to the program that reads it**, and another program may use it for
  something else. Before #10569 ships the list, each key is tried in each harness and
  shell that a chat's terminal may run. **A key is not offered where it does any of these:**
  - it quits the harness or changes its permission mode;
  - it sends the line. In some shells Ctrl+O runs it;
  - it opens a mode where typed text goes elsewhere. After Ctrl+R in a shell, what is typed is a
    search, and Enter sends an older line. After Ctrl+O a harness may show a view with no prompt.

  So the list is the most a phone may be offered, and in some harnesses it will be shorter.
- **They are named keys, like Enter and Escape.** The phone sends the name, and the home makes the
  byte. The home refuses any Ctrl key not on the list, whatever the phone's page shows.
- **Adding a key to the list is a new amendment.**
- **To stop a chat, the phone has Stop**, which asks first. It needs no Ctrl+C.

## The person's own words

§3 does not say what the prompt may hold when a phone types. The work on a phone's messages does
(#10600): purlis types its line only into a prompt it knows to be empty, going by the keys sent at
the computer and by what purlis typed, never by what the terminal shows.

**The same rule holds for these four keys. A key from the phone never replaces or clears words typed
at the computer.** While the prompt is not known to be empty, the key bar draws the four as off, and
the home refuses them whatever the bar shows.

**One thing is left open for #10569.** Read strictly, this leaves Ctrl+U nothing to clear, because a
line the phone itself put in the prompt also makes it not empty. Whether Ctrl+U may clear a prompt
known to hold only the phone's own words is settled with the ruling below. Until then it is refused.

## What does not change

**Typing from the phone is the phone's second step, #10569, and that step still waits for its own
ruling**, as ADR 0139's status says. This amendment is not that ruling. It says which keys the step
may have if it is built, and builds nothing. Every safeguard of §3 holds for these keys as for any
other: off until it is turned on at the computer, opened with Face ID, refused while an ask is open
or at a secret prompt, held to the rate limit, and logged before it reaches the terminal.
