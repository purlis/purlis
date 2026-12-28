# Amended 2026-12-28: a home opens its projects with no window

*Amends ADR 0134 (#10618).*

- **A session host is the home of the projects a full device opened on it.** It keeps them in a list
  on its own disk, opens them as it starts, and holds them with no window. Only `purlis serve` is
  one, and it never had the 10-minute grace period of ADR 0068 §2, which is the host's that a
  desktop's window starts. That one is the home of nothing, and its grace period is as it was.
- **One host is the home on a machine, whatever versions run side by side** (ADR 0068 §8). A project's
  hooks are heard at one socket, so a second home would leave the first one's chats unheard. The home
  holds a lock beside the list for as long as it runs. A host that finds it held opens nothing, says
  so, and opens the projects once the other has ended. So does one that finds the lock free while a
  chat another version's host started still runs in a project of the list: that host failed, and is
  started again to hear it. A host that cannot tell asks again until it can.
- **Being a home does not keep an old version's host.** Kept by the machine as a service, it stops
  as it does with no project (#6704): once a newer version is installed to start in its place, and
  for 60 seconds no chat ran in it, no device held a project of it and no link from a desktop was
  open. A `purlis serve` a person started by hand makes way for no version: it is the home until
  they stop it.
- **The list is not an approval.** One gate decides whether a project may open, the same code for a
  desktop's window and a home. At every start each project of the list is held to what the person
  approved on that machine, and opened only at the folder it was approved at. One that was never
  approved, does more than was approved, is a link now or is another project stays closed, and says
  why to whoever asks and in the host's log. So does one whose chats' hooks could not be heard.
- **A folder is one project's at a time.** Where another project was opened in the folder, it is let
  go of first. While a chat or a window has it open, the one there now stays closed and says so.
- **An approval lasts as long as the machine remembers the project**: the newest 64 that are not
  pinned. One that has gone from there stays closed at the home's next start until it is approved
  again.
- **A project nobody approved there is asked about, and only a full device answers.** The device is
  shown what the project contributes, and its yes names exactly that, of that project in that
  folder. If any of it changed in between, nothing is approved and nothing opens. An approval that cannot be kept opens nothing.
- **A window that holds the project too finds it as it is**: one hook channel, one decider and the
  same chats. Letting go of it leaves it with its home.
- **A runner paired with a desktop is the home of no project**, from the moment it is paired: one that
  was a home lets go of its projects, and their chats go on. What it holds is its desktop's. A host
  that cannot tell whether it is one opens none, and no link between hosts carries these commands.
