# Amendment 2026-12-04: a pool runner's chat takes its project from the desktop's start

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D9 (desktop
forwarding), after the amendments of 2026-12-03, "a runner's chat forwards its forge calls over
its link" and "a runner opens doors for its chat's forge route on the desktop". This is pull
request C of #8734, and settles that issue's item 5. Decided in implementation by the steward
(D-8734-13 to D-8734-15).

## The decision

1. **A chat on a pool's own runner gets its route from this desktop's start of it
   (D-8734-13).** A pool's runner serves any project's chats, so its pairing names no project,
   and nothing the runner says can name one. The project is the one this window starts the chat
   in, and the chat id and run id are the ones this start minted: the desktop's own record of
   the start, never the runner's word. The route is made with `guard_pool_runner`, held to the
   same gates as a fresh runner's: the runner must be paired, a project whose every repo is
   pinned is refused with or without the sandbox, a chat run without the sandbox gets no route,
   and the runner holds at most `MOST_ROUTES_PER_RUNNER` live routes. A chat put back is held to
   a route of the project this window holds it in (`guard_pool_runner_reattached`), and is owed
   a restart where the route had to be made again, as a fresh runner's chat is.
2. **The route is made for the pool's runner as a link to the pool reaches it now
   (D-8734-14).** `pairings::pool_runner_of` reads the runner store through the same function
   the window's host relays a link to the pool by (`runnerlinks::reaches`): a cluster pool's
   runner, or the Docker pool's runner where new chats start. **A chat put back** takes the runner its own link reached, as that runner's
   host named it (`runner_reached_by`): a draining runner it was left on, never the pool's
   runner now. A forge stream is carried only into the route of its own run, and only for the
   runner that route was made for. Where a starting chat's link reaches another runner than the
   start read (the pool's runner drained in between), that chat's forge streams are refused, not
   carried, and nothing restarts it: its forge calls fail until the person starts it again. Both
   runners are read from the same store within the start, so this needs a drain to begin in that
   moment.
3. **A pool runner's link is bound to the key it was proved with (D-8734-15).** A Docker pool's
   runner is named in the host's answer to `relay_to` as a cluster's runner is,
   `<pool>/<runner>@<key>`. What only names the runner (draining, the tab's runner, a browser's
   runner) reads the name without the key. What judges the runner a link reached for its chat's
   logins, secret fills and pool tools (`poollogins::Bound::over_the_link`) takes the runner kept
   under that name only where its key is the one the name carries, as a cluster's runner is
   judged. A host from before this names a Docker runner with no key, and is judged by its name
   as before.

## Consequences

- #8734's second acceptance criterion holds: a chat on a Docker pool's runner reaches its
  project's forges through the person's sign-in on this desktop.
- A pool runner shared by many chats holds at most `MOST_ROUTES_PER_RUNNER` routes at once; a
  chat over the limit keeps the token connections it had.
