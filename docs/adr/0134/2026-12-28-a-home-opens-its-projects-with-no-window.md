# Amended 2026-12-28: a home opens its projects with no window

*Amends ADR 0134 and, for a home, the grace period of ADR 0068 §2 (#10618).*

- **A session host is the home of the projects a full device opened on it.** It keeps them in a list
  on its own disk, opens them as it starts, and holds them with no window. The 10-minute grace
  period does not end a project at its home, nor the host that holds one.
- **The list is not an approval.** One gate decides whether a project may open, the same code for a
  desktop's window and a home. At every start each project of the list is held to what the person
  approved on that machine. One that was never approved, does more than was approved, is a link now or
  is another project stays closed, and says why to whoever asks and in the host's log.
- **A project nobody approved there is asked about, and only a full device answers.** The device is
  shown what the project contributes, and its yes names exactly that. If the project changed in
  between, nothing is approved and nothing opens. An approval that cannot be kept opens nothing.
- **A window that holds the project too finds it as it is**: one hook channel, one decider and the
  same chats. Letting go of it leaves it with its home.
- **A runner paired with a desktop is the home of no project.** What it holds is its desktop's. A host
  that cannot tell whether it is one opens none, and no link between hosts carries these commands.
