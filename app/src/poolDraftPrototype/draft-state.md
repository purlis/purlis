# A new pool is a draft: its state, the upgrade and the build

Design only, for the person to rule on. Nothing here is built. The prototype is
`app/src/PoolDraft.prototype.html`; its Stored state button shows the file below as you click.

## What is stored

A new file, `<config>/pool-drafts.json` (Machine, device-bound, private as `pool-setup.json` is):

```
{"version": 1, "moved": true, "drafts": [{
  "id", "name"? | "suggested",            // typed, or purlis's; one of the two
  "place"?: "docker" | "remote-docker" | "native" | "cluster",
  "cluster"?: {"kubeconfig", "context", "pluginDir"?, "pool"?, "operatorKey"?, "image"?, "vouchWait"?},
  "machine"?: {"route", "identity"?, "tls"?, "dockerContext"?, "trusted"?},
  "owned"?, "runner"?: {"runs", "image"?, "cpus", "memory", …}, "profiles"?, "skipped"?,
  "admin"?, "made"?,                       // as today: who was asked, the signing key made here
  "put"?: {"<context>": {"cluster": "<uid>", "parts": […], "pool"?}},   // what it left there
  "pool"?, "replaces"?,                    // its row in runners.json; the pool it takes over from
  "work"?: {"kind", "since"}, "refused"?: {"at", "reason"}
}]}
```

- **Choices are stored; what is found is read again.** As today, the cluster, Docker or the machine
  always wins over the file. `put` is the exception: only the draft knows what it installed itself.
- **Each place keeps its answers**, so going back to a place finds them. A trust or a key goes when
  its machine or cluster changes.
- **`work` is written before work starts and removed when it ends.** One found at launch means purlis
  closed in the middle: the draft says so, reads what is there and offers to go on.
- **The suggested name is kept**, so discarding one draft never renames another. It is made again
  only when the cluster or machine it came from changes.
- **A lock of its own, held only to write.** The pools' lock is held for minutes by an add, so a
  second draft could not save a keystroke under it.
- `operatorKey` is the public half, and pasting it still proves nothing until purlis compares it.

**A draft is never a place to run a chat.** Making the runner writes its row in `runners.json`, because
links, sign-ins and removal need it, with `"draft": "<id>"` on the row. The core holds it: the function
every picker, setting and `purlis` command lists pools through leaves such a row out, and starting a
chat on it is refused. Only the draft's own test chat passes. The test chat's success removes the mark
and the draft in one step under the pools' lock, `runners.json` first; a draft whose pool has no mark is
dropped at the next read.

**Discarding** runs today's Remove for the runner. If the machine or cluster doesn't answer, the draft
stays and offers the same "forget it here" that Remove does. Cluster parts and a cluster Pool are never
removed by purlis: the question lists them, with the commands.

## The upgrade

`pool-setup.json` keeps what is about pools (`skipped`, `tried`, `tried_from_chats`) and
`operator_image`. The rest is the one kept setup, moved on the first read:

| Today's setup                                     | Becomes                                                      |
| ------------------------------------------------- | ------------------------------------------------------------ |
| Nothing chosen                                    | No draft                                                     |
| Anything chosen, no pool made                     | One draft, with every answer, `admin`, `made` and `declined` |
| It made a pool, and no chat has started on it     | That pool stays a pool, "Not tried yet", as today            |
| It made a pool that is tried                      | No draft                                                     |

A pool already in the list is never turned back into a draft, as chats may be set to run on it. The
drafts file is written first, with `moved`, and the old keys are cleared after it, so a crash between
the two moves nothing twice. A file that can't be read is refused, never read as empty. An older purlis
ignores the new file and shows no setup under way; it also doesn't know the `draft` mark, so it would
offer a draft's pool. That goes in the release notes.

## The build, in three pull requests

1. **The state moves; nothing looks different.** `pool-drafts.json`, its lock, the upgrade and its
   entry in `docs/plane-format.md`. Every `poolsetup` function takes a draft's id, and the window and
   `purlis pool setup` pass the only one. Add a pool… still replaces it. Tests: each row of the table
   above, a crash between the two writes, two drafts written at once.
2. **Drafts in the list.** The `draft` mark and its two gates, several drafts, the suggested name, the
   form (structure A) for a cluster and Docker here, work that outlives Settings with its time and
   Stop, failures with one action, changing an answer, discarding. The stepper goes.
3. **The other places, and one set of fields.** Another Docker machine and an SSH host in the form;
   a pool's Settings drawn from the same fields; Move to another place, which is #10316's "change the
   machine". With it #10316's other leftover: one table names every kept key and its control, and a
   test fails when a key has none.

Two things need new core work, not only a new screen: **Stop** (each kind of work has to end its command
and say truthfully what it left) and **kubeconfig files found in `~/.kube`** (today one path is given).
Both are in the second pull request. `KUBECONFIG` is still never read (#3292).
