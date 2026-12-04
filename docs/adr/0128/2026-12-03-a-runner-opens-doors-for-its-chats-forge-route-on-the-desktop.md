# Amendment 2026-12-03: a runner opens doors for its chat's forge route on the desktop

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D9 (desktop
forwarding), after the amendment of the same day, "a runner's chat forwards its forge calls over
its link", which this is pull request B of (#8734). Decided in implementation by the steward
(D-8734-7 to D-8734-12).

## The decision

1. **The desktop makes a runner chat's route at its own start of the chat (D-8734-7).** Once the
   chat's fresh runner is known, the window makes its route with `for_runner`, for that runner
   (its device and the key pinned at its pairing, read from the runner store's row for the
   chat), and with the chat id and run id this start minted. The route is held until the chat is
   open, and then stops with its session, as a desktop chat's does. A chat on a runner gets no
   desktop route of its own any more: such a route served nothing, and it would hold the run
   against its runner's route. **Only a chat's fresh runner gets one** in this pull request: a
   pool's own runner names no project in its pairing (pull request C). The project is the one
   the fresh runner's pairing names, which is the checkout this window wrote into it when it made
   the runner for this chat, so it is the project the chat was started in. A chat the person
   runs there without the sandbox gets none: nothing on the runner would be wired to it. One put
   back is read by what its run started under, not by what a start would decide now, so the
   person's one-run opt-out holds past a relaunch, and a level changed since takes nothing from
   the run it was. This machine having no sandbox of its own is no lift of the runner's.
   **A project whose every repo is on a forge the administrator pinned (D3g) is refused**: the
   chat is not started, since on the runner it would reach those forges with the runner's own
   tokens. That holds with or without the sandbox: one run without it is refused as well. A
   project with some repos pinned gets a route serving the others, as a desktop chat's does.
   A route the window cannot read into the start, or one whose runner's host is before 1.107 and
   ignores it, is let go of at once, so it holds no place of the runner's routes.
2. **A runner chat put back is held to its runner's route (D-8734-12).** A window that takes back
   a chat still running on its runner keeps the route it holds for the run, or, where the app
   that started the chat took its route with it, makes one anew for that runner and hands it to
   nothing: the running program holds the old route's sentinel, which the new one refuses. The
   chat is owed a restart on its conversation, whose start carries a route of its own, as a
   desktop chat put back is (#7962).
3. **The start carries the route, and only to that runner (D-8734-8).** `StartProgram.forge`
   (session protocol 1.107) holds the route's sentinel, its certificate authority (public), the
   hosts it serves and the repos recorded for the run. It travels on the window's link to the
   runner's host, which the link authenticates, and is in no `Debug` line. A start without it is
   the start it was before.
4. **The runner opens doors of its own for the chat, in the shape of the desktop's (D-8734-9).**
   A `gh` socket and a loopback `CONNECT` door with a hand-off secret the runner mints, in a
   private folder (`0700`) under the runner's forge route folder, with the certificate beside
   them. Both doors read a head within its limits before a stream is opened, and answer as the
   desktop's door does, in the same words: `400` to a head past its limit or its deadline, and,
   at the `CONNECT` door, `405`, `407`, and `403` to a host the route does not serve. The
   chat's sandbox is wired to them exactly as a desktop chat's is wired to the desktop's
   (`with_forge_route`). Each connection to a door is carried to the window on a forge stream of
   the link its start came on, under its run; a connection the link cannot carry is answered
   `502`, in the same words whichever door it came in by, and a stream that does not open
   within its deadline, or that takes no head once open, is answered the same. The app's own
   relay reads a `CONNECT` target as the doors do, in their words. The `CONNECT` door checks
   the run's hand-off and refuses a host the route does not serve before any stream is opened,
   and passes the window's answer back with the door's proof. The doors are held with the
   chat's confinement and go with it: they end every connection they still carry before they
   stop accepting, and one accepted as they go is ended as it is named, so none outlives their
   folder.
5. **A runner holds at most 64 forge connections per chat at once (D-8734-10).**
   `MOST_CONNECTIONS`, a security limit beside the head limits (`MOST_HEAD`, and `HEAD_WITHIN`,
   one deadline for a whole head however slowly it comes): a connection past it is ended, and
   one that ends gives its place back.
6. **The desktop looks a link's runner up once (D-8734-11).** The runner a relayed link reached is
   read from the runner store at its first forge stream and kept for the link; whether it is
   still paired is asked of every stream. The store's rows are read by one walk for both the
   pairings and the relayed name, so the two cannot disagree.

Where the runner cannot open its doors, or its host opens no forge streams, the chat keeps the
token connections it had, as D9 says for a runner with no route.

## What did not change

Every forge decision is still the desktop proxy's: the runner's doors carry bytes and check only
the hand-off and the host list. No credential of the person's reaches the runner. Nothing new is
stored: the doors, their folder and the route live as long as the chat's run, so there is no new
tier.

## Seams under test

- `StartProgram.forge` round-trips, is absent when not set, and its sentinel is in no `Debug`.
- The runner's doors: a plain connection carried, a proven `CONNECT` to a served host carried as
  a plain `CONNECT` with the proof on its answer, 407 without the proof, 403 to another host,
  502 with no window, the cap, and the folder removed when the doors go.
- The runner host opens forge streams on the link the start came on, only for a start that
  carries a route, and holds the doors with the confinement.
- The core's composition wires a sandboxed start that carries a route to doors held with it, and
  leaves one whose host opens no streams as it was.
- The desktop holds a runner route until the session takes it, makes none for an unpaired runner,
  a run with no project or a chat run without the sandbox (started or put back), refuses a
  project whose every repo is pinned with or without the sandbox, serves only the unpinned hosts
  of one with some pinned, gives a put-back chat's restart a route of its own, holds a chat put back
  to its runner's route and owes it a restart where the route was made anew, and builds the
  start's route from the route's own sentinel, certificate, hosts and repos; a link's runner is
  looked up once.
- The runner's doors answer `400` and `405` to what is not a `CONNECT`, give up on a head at one
  deadline, end what they carry when they go, and a connection the link cannot carry is answered
  `502`.
- Not yet carried end to end: a `gh` call from a runner's chat through the desktop's proxy, which
  the issue's acceptance asks for, is left to pull request C, where it is run against a real
  runner.
