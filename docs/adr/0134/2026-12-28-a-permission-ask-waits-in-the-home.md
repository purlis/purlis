# Amended 2026-12-28: a permission ask waits in the home where no window takes it

*Amends "Consequences": what the window decides today has to move into the home. This is the first
part of the permission asks (#10619, under #10606).*

- **The home raises, masks, holds, lapses and answers an ask itself** where no window takes the
  hook's line. It uses the registry the window uses (`HookAsks`) and the same text and choices
  (`purlis_core::askshown`), both written once, in the core.
- **The session host keeps two givers of asks apart**: a window, whose asks go as its link does,
  and a project's home, whose asks stay while the host holds the project. A list replaces only its
  own giver's, and no window's list takes over an ask the home holds.
- **Whose ask it is comes from the home's own record** (`TellHome`). A chat the home was not told
  of is not its to hold, so a runner's chat's asks stay the window's. A hook that names another
  harness than its chat was started as is left to its pane.
- **An answer counts once**, for the ask it names, from a client whose link the host itself
  admitted. A phone's is carried out under the lock its removal takes. An ask that was withdrawn,
  or whose chat ended, takes none. One that timed out takes one, kept for the chat's same request.
  A client whose answer came second is told who answered first.
- **The last word on a request is the person's latest.** Where a window takes a request, the home
  drops its own ask of the same request that timed out, and any answer kept for it. A window whose
  link to its host ended drops its own the same way, but for a runner's chats, which ask in a window
  alone.
- **A home's list is never refused for its length.** Past what a host holds of a project, the asks
  that timed out are left out first, the oldest first, and then the newest that wait.
- **Nothing leaves unmasked, and what the home cannot mask it does not show.** The home knows only
  the values its own process read. The window says for each chat whether the home's masks know
  every value the chat may repeat (`ChatFacts::masks_know`), and none says so yet. Until one does,
  the ask is a mask alone with its choices in purlis's words, and the chat is named by its number:
  any client that may answer can deny it, and only a window can allow it.
- **Nothing new is kept on disk.** The event log gets the same two lines, raised and answered, with
  no word of what was asked.

**Not yet:** with a window open, the window still takes the line first and decides, as before, and
an ask it took goes when it closes. A window that opens while the home holds an ask does not draw
it. Moving the window to being a client
of the home, and giving the home the window's masks, are the next parts of #10619.
