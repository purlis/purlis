# Amended 2026-12-28: a home starts a chat with no window

*Amends ADR 0134 (#10618), and ADR 0087's D-2036-2 for a home.*

- **One decider starts a chat, on a desktop and at a home.** What the core decides for a window's
  start it decides for a home's: the number, the profile's key and the first message. Who may start
  one is as it was: a device kind that is refused at a desktop is refused at a home.
- **A number is dealt once, whoever deals it.** The home keeps the highest it dealt in a file of its
  own, `app/chat-records/dealt.json`, before the program starts. The record of open chats stays the
  window's alone to write. Both read both, a window before each number it deals. Where the home cannot
  tell which numbers were used, or cannot keep one, it starts nothing and says why. A window passes
  over a `dealt.json` it cannot read, with a line in its log, as somebody is there to see a number
  dealt twice.
- **A home takes a number only from a window or its relay**, which deal the numbers of what they
  start, only near the last one dealt, and never one a closed chat had, but for that chat.
- **A home reads the key a chat's profile hands its program**, from its own machine's vaults, under
  the same grants to the chat's persona as a window's start. It is read once nothing else can refuse
  the start. Its value is known to the masks before the program exists, and is in the program's
  environment alone: in no launch, answer, event or log. A key that cannot be read starts nothing, and
  the refusal names the profile and the key; why is in the home's own log alone. Whether this host is
  the home is asked again just before the read, and where that cannot be told none is read. What a
  chat was handed is forgotten where its program does not start, unless it takes up its own
  conversation again, and once it is closed. Nobody is there to fill a missing one, so no Secret ask
  is raised.
- **What is kept to take a chat back holds no environment it doesn't need.**
- **Only a home reads one.** A paired runner, a relay and the host a desktop's window starts refuse
  such a profile as before.
- **A server with no desktop session has no keyring**, so a key kept in one cannot be read there. The
  home's own sealed store is #10608's; until then such a start is refused.
- **A first message goes on the harness's command line.** Every harness purlis starts has a way to
  take one there. A start whose harness has none is refused with it, and it is never typed at the
  pane unseen.
- **A start at a home waits for no prerequisite** (ADR 0130 §5). It does not say how it was made, so
  by the rule there it starts at once, under the policy in force, as a start a host composes did
  before.
- **A home may start a chat of its own accord**, with no device linked (`start_as_home`, for #2226):
  by the chat's names alone, which is all it can be given, under every check a device's start is under.
