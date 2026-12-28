# Amended 2026-12-28: a home opens its projects with no window

*Amends ADR 0134 (#10618).*

- **A session host is the home of the projects a full device opened on it.** It keeps them in a list
  on its own disk, opens them as it starts, and holds them with no window. Only `purlis serve` is
  one, and it never had the 10-minute grace period of ADR 0068 §2, which is the host's that a
  desktop's window starts. That one is the home of nothing, and its grace period is as it was.
- **One host is the home on a machine, whatever versions run side by side** (ADR 0068 §8). A project's
  hooks are heard at one socket, so a second home would leave the first one's chats unheard. The home
  holds a lock beside the list for as long as it runs. A host that finds it held opens nothing, says
  so, and opens the projects once the other has ended. Being a home does not keep an old version's
  host: it stops once its last chat has ended, as it does with no project.
- **The list is not an approval.** One gate decides whether a project may open, the same code for a
  desktop's window and a home. At every start each project of the list is held to what the person
  approved on that machine, and opened only at the folder it was approved at. One that was never
  approved, does more than was approved, is a link now or is another project stays closed, and says
  why to whoever asks and in the host's log.
- **An approval lasts as long as the machine remembers the project**: the newest 64 that are not
  pinned. One that has gone from there stays closed at the home's next start until it is approved
  again.
- **A project nobody approved there is asked about, and only a full device answers.** The device is
  shown what the project contributes, and its yes names exactly that. If the project changed in
  between, nothing is approved and nothing opens. An approval that cannot be kept opens nothing.
- **A window that holds the project too finds it as it is**: one hook channel, one decider and the
  same chats. Letting go of it leaves it with its home.
- **A runner paired with a desktop is the home of no project.** What it holds is its desktop's. A host
  that cannot tell whether it is one opens none, and no link between hosts carries these commands.
