# Amended for #10464 and #10465, what a chat that outlives its host keeps, 2026-12-26

The amendment for #10269 left a taken-back chat without `purlis secret exec` and without its forge
route (its item 9), and this gives it both. It also settles what that work left open: whether what
is kept can be changed (#10495), how such a chat's end is told (#10514), and what a host started by
hand says (#10452). Each item is **decided in implementation, confirmed by the person on
2026-12-27** (D-10464-1 to D-10464-9). The rest of the amendment for #10269 stands.

1. **A chat taken back runs its secrets' tools again.** The host keeps what it composed the chat
   with, its persona, folder, harness and compiled sandbox, beside the rest it keeps in memory. It
   names tools, vaults and keys, and holds no value of any. The next host holds the chat to it, and
   to what the chat's proxy allows now. One that does not read back whole, or that another version
   of purlis wrote, is not used: `secret exec` in that chat is still refused and says to restart it.
   *D-10464-1.*
2. **Its forge route is opened again behind what the chat holds**: the path of `gh`'s socket, its
   sentinel, the path of its certificate file and its proxy's port. The door its proxy hands forge
   connections to, and the secret the two prove to each other, are new. *D-10464-2.*
3. **The kind of route it had, or none.** A route of the host's own (#10267) is not replaced by the
   desktop's, nor the desktop's by the host's. One that cannot be opened again stays closed until
   the chat is started again, which the host's log says, and its proxy still tunnels to no forge
   host. *D-10464-3.*
4. **The host's own is never wider than it was.** It serves the repos the chat had that the host's
   credential still names, each known by the forge's own id: one made since at the same path is
   another repo. A branch protected as the chat started stays protected, besides those the project
   protects now. With no repo left there is no route. *D-10464-4.*
5. **The host's own gets a new certificate authority.** The last one's key was in the last host's
   memory alone. The chat's copy of the certificate is written over in place, and the programs it
   starts from then on trust the new one. *Rejected:* keeping the key with the rest. It would be
   the one key that signs for a forge host, and it is needed nowhere else. *D-10464-5.*
6. **The desktop's is carried only to the window that started the chat**, by the name that window
   gives each of its links. While it has no link, `gh` and git are told the desktop is not reached.
   *D-10464-6.*
7. **No folder of a route outlives its chat**, on a host it started on or one that took it over: a
   chat's wiring, which only a sweep removed before, is held and removed with its route. The folders
   keep their names, which a chat was given, and those name the host that made them. So a host that
   takes a chat over notes itself in each, and every sweep leaves a folder that a running process
   made or holds. A host that takes over removes the rest, and a chat that starts with a route
   removes what is left in its project. A purlis that sweeps in the seconds between a crash of a
   host and its next start can still take the folders of its chats, whose routes then stay closed.
   *D-10464-7.*
8. **What is kept is sealed as it is written** (#10495): nobody who holds it can change it, make it
   longer or shorter, or seal it further. The next host refuses one without all four seals, and that
   chat is ended and settled as a crash's. A host from before this kept its own unsealed, and its
   chats are refused the same way. It costs no chat: only a restart of one version hands chats over,
   and an update starts beside the old version. *D-10464-8.*
9. **How it ended is told to a window that links later** (#10514). Where a taken-back chat's session
   said it was over before its program went, the host says "exit code not known, after its session
   ended" where a signal's name goes. This window shows such a chat as done, and one from before
   shows it as failed, as it did. So the session protocol keeps its version. **Closing a chat that
   could not be taken back** deletes what it recorded of its turns, as closing any chat does. The
   host remembers where such a chat worked in memory alone, so a close after yet another restart
   still leaves those records. *D-10464-9.*

**A host started by hand on Linux says that its chats end with it** (#10452), and names `purlis
serve --install` as what keeps them. In a container it says nothing: its command is started so.
