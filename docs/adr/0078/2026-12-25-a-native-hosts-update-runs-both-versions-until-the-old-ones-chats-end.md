# Amended 2026-12-25: a native host's update runs both versions until the old one's chats end

**Ruled by the person on 2026-12-23** (ruling 7 on #7180: *an update puts the new binary beside the
old*). **Built by #10269.** It amends the amendment of 2026-12-23, *a native SSH host runs chats
without a container*, whose item 6 said the pool keeps one runner. Every item is *decided in
implementation, to be confirmed* (D-10269-1 to D-10269-6).

**Why.** A desktop's update left the machine on the version it was added with for good. Replacing
the host there would have ended every chat on it.

1. **An update installs the desktop's version beside the one there and has the machine keep a host
   of each.** New chats start on the new one. The old one's host keeps its chats until they end,
   then it is let go of (item 4), and a later install prunes it (#6688). (D-10269-1)
2. **It moves at every later version.** A Docker pool moves only where its runner must (amended
   2026-12-20), because a new runner has a new, empty home and its profiles are signed in again.
   Here both versions share the account's sign-ins, code and conversations, so a move costs
   nothing. An older desktop moves nothing. (D-10269-2)
3. **A runner is named by its version**, `<pool>-<8 hex digits>`, from its first chat to its last.
   Both versions read the machine's one device id, link key and list of peers, so a key no longer
   says which of them a link reached. The pool's own name reaches the one new chats start on.
   (D-10269-3)
4. **An old version is let go of once it lists no chat, or once its machine says its host has
   stopped.** The machine's service manager gives up its host first: its row here is all that
   names it, so a pool removed later could not take it back, and it would start at every boot.
   Nothing is unpaired, since the version after it is the same peer. Nothing is fetched
   first either: its chats' work stays on the machine, which the pool still reaches, so no chat is
   told that anything went with its runner. A machine that doesn't answer keeps it. (D-10269-4)
5. **What fails leaves the pool on the version it runs**, and takes the new version's service back
   where this update placed it. The next look tries again. (D-10269-5)
6. **What a machine is moved to is an image or a purlis** (`driver::Release`), as its driver runs
   containers or not. A driver given the other moves nothing. (D-10269-6)

**Not here:** a push in flight or a forge token across an update (#10386).
