# Amendment 2026-12-03: a runner's chat forwards its forge calls over its link

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D9 (desktop
forwarding) and Open item 11, and closes the open item of the amendment of 2026-11-24, "the
desktop reads its runner pairings" (no cap on routes per peer). From #8734, which builds it in
three pull requests: (A) the stream and the desktop's side, (B) the runner's side, (C) a pool's
own runner. Decided in implementation by the steward (D-8734-1 to D-8734-6).

## What was open

D9 says a runner's chat sends any forge call it cannot answer over the runner's existing
authenticated connection to the desktop, carrying the runner's identity and the chat id, and
that the connection's name and key handling are ADR 0078's, to be confirmed (Open item 11).
Nothing carried such a call: `ForgeRoutes::for_runner` was built and called by nothing, and it
took the chat id on the runner's word (#7363). A pool's own runner names no project in its
pairing, so it could never be served.

## The decision

1. **The connection is ADR 0078's link between hosts, confirmed by reading the code
   (D-8734-1).** The desktop dials; the runner answers; Noise `XX` proves both link keys, and
   the desktop's host checks the runner's against the key it pinned at pairing
   (`hostlink`). The window reaches a runner through its own host's relay (`relay_to`), and the
   name the relay answers with carries that pinned key (`<pool>/<runner>@<key>`,
   `runners::Kept::reached`). **No new listener is opened on either side.**
2. **A forwarded call is a forge stream of its own on the link (D-8734-1).** The runner opens
   one stream for each connection its chat made to its forge route, as it opens a code stream:
   `FORGE` (`0x03`), then which door the connection came in by (`plain`, the `gh` socket, or
   `connect`, the `CONNECT` door git and `glab` reach through the chat's egress proxy), then the
   run. After that header the stream carries the connection's bytes both ways, untouched.
   **A control message would not do**: a control frame holds at most 1 MiB, and a push the
   route reads may be 32 MiB. The desktop's host relays a forge stream **to the window's own
   link alone**, as it relays a code stream, and no other client hears of it. Session protocol
   1.106.
3. **Who sent a stream is the link's, never the stream's (D-8734-2).** The window takes the
   runner's device and key from the store row whose `reached` name its relayed link reported,
   and from nowhere else. A stream says no device, no key, no chat, no project and no repo.
4. **A stream names a run, and the desktop serves it only through the route it made for that
   run (D-8734-2).** It is served where **the runner is still paired**, and **the run's route is
   live and was made for that same runner**, by its device and its key: a runner paired again
   under the same device with another key is another runner. Otherwise it is refused.
   **From pull request B, the route of a runner's run is made by the desktop's own start of
   the chat**, with the chat id and the run id that start minted and the project it started
   the chat in, so **the runner's word names neither the chat nor the project** (this closes
   #7363's concern for forwarding once B lands). Until then nothing makes such a route, and
   every forge stream is refused. A fresh runner's pairing still names its one chat and its
   checkout, and a start for another chat or another project is refused, as before.
5. **The desktop serves a stream through the run's own doors (D-8734-3).** A `plain` stream is
   carried into the run's `gh` socket, and a `connect` stream into the run's door relay, the
   one the app's own git uses (`sandbox::egress::relay`), which proves the run's hand-off to the
   door. So the sentinel, the allowlist, the recorded repos, the administrator's pin, the push
   gate and the held acts apply to a runner's chat exactly as to a desktop chat, through the
   same code. **A repo the desktop did not record for that run is refused by its proxy**, as
   for any chat: the runner has no way to name one.
6. **A refusal is said, in HTTP (D-8734-4).** Both doors start with an HTTP request, so a
   stream the desktop will not serve is answered `403` with a sentence and ended. The sentence
   says the desktop does not route this run's forge calls; it does not say which check failed.
7. **At most 32 live routes per runner (D-8734-5).** `MOST_ROUTES_PER_RUNNER`, a security
   limit (it bounds what one runner can make this machine hold: each route holds two
   listeners, a folder and a relay). A start for a runner that already has that many live
   routes is refused before anything is made; the same run starting again replaces its own
   route and is not counted twice. The cap is checked under the same lock as the check of who
   owns a run, so two starts cannot both pass it.
8. **A pool's own runner takes its project from the desktop's start (D-8734-6, pull request
   C).** A pool's runner serves any project, so its pairing names none. The route of a chat on
   it takes its project from the desktop's own record of which project it started that chat
   for, never from the runner. A fresh runner's pairing names its checkout as well, and the two
   must agree.

**Where this departs from D9's words.** D9 has each forwarded request carry "the runner's
identity and the chat id". A forge stream carries neither: the runner is the link's, and the
chat is the desktop's own record of the run (decisions 3 and 4). What a stream could say of
either would be the runner's word, which is the thing D9 says is not trusted.

## What did not change

The route's proxy, allowlist and refusals are the desktop's, unchanged. A runner holds no forge
sign-in, and no credential of the person's crosses the link: the desktop's doors put the
credential on the far side of the proxy, as for a desktop chat. Headless use keeps its token
connections (D9). Nothing is stored: a route, its sentinel and its streams live in memory, so
there is no new tier.

## Seams under test

- The forge stream's header, written and read, and `accept_any` telling it from a view's and a
  code stream.
- The relay joins a forge stream to the window's link, and to no other client's.
- `ForgeRoutes::forwarded` refuses an unpaired runner, a run made for a desktop chat, for
  another runner or for the same device under another key, and a run with no live route; a
  runner's start is refused over the cap.
- `forwarded::serve` answers every refusal with the same `403`.
- A runner's route is its project's own proxy, which refuses a repo the desktop did not
  record. This is the proxy's own test, read through the route `forwarded` names; no stream is
  carried end to end until pull request B gives the runner its side.
- `pairings::peer_reached` knows a runner by the name its relayed link reported, and a
  cluster's or fresh runner only with the key it was pinned with.
