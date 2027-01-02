# A new pool is a draft with a file of its own

**Ruled 2026-12-30** by the operator: a new pool stands in the pools list as a draft from the moment
its setup starts, and is gone on with after Settings is closed. This record is accepted when the pull
request that adds it is merged. It says how a draft is kept. Showing drafts in the list, and more
than one at a time, come in later pull requests.

## Context

`pool-setup.json` held two things: the one setup under way on the machine, and what each pool had
proved or had skipped. A second setup replaced the first, a file that could not be read lost both,
and every write waited on the pools' lock, which an add on Docker holds for as long as it takes.

## The decision

1. **One file per draft**, `<config>/pool-drafts/<id>.json`. One that is damaged, or that a newer
   purlis wrote, costs that draft alone. It is named, never read as empty and never written over.
   Keys a build does not know outlive its writes, until the cluster or machine they were said of is
   another one.
2. **The drafts have a lock of their own, held only to write.** No draft waits on the pools' lock.
   Where both are taken, the pools' lock is first.
3. **What a pool has proved or had skipped stays in `pool-setup.json`**, so no draft can lose it.
4. **Every change names the draft and what the window showed of it.** An answer it changes that has
   moved since is refused. Two changes to different answers both stand. A press keeps the draft it was
   made on to its end: a draft started meanwhile is left as it is.
5. **Work is written into the draft before it starts**, a list with each part's own start id, and each
   is cleared when it ends, by that start alone. The same part never runs twice. A start holds a lock
   while it runs, so work found with nothing holding it means purlis closed in the middle.
6. **Discarding a draft removes its file**, and so all it owns: the machine and its trust, the wait
   for an admin, the operator's image. *Add a pool…* carries the machine, the wait and the image over
   to the new draft, and while a pool is being added, the machine without its trust. purlis's own
   copies of a machine's TLS files go once no pool and no draft names them and they are a day old,
   and never while a pool is added or a machine contacted.
7. **No credential is kept.** An address that carries one is refused, and a refusal is kept without
   what was typed.
8. **A draft goes once its pool is made.** The pool's own row takes over, and
   `<config>/pool-setup-on.json` says which pool Pool setup is open on. A cluster pool's own steps
   read its cluster through the kubeconfig copy the pool keeps.
9. **A draft that can't be read stops nothing else.** Pool setup names it, and the person starts
   another.

**The upgrade** moves the one setup into a draft on the first read. The draft is written first and
the old keys are cleared after it. Its id is made of what was moved, so a crash between the two moves
nothing twice, and where the old keys can't be cleared, a mark beside the drafts says that this setup
was moved. An older purlis writes the old file under the pools' lock, so the move takes both locks,
and waits for a later read where the pools' lock is held. A pool already in the list is never turned back into a draft, as chats may be set to
run on it: it stays *Not tried yet*. An operator image or a machine with nothing else beside it is
what a replaced setup left, and makes no draft.

## Rejected

- **One `pool-drafts.json` for all.** One bad write would lose every pool being set up.
- **The pools' lock for drafts too.** A second draft could not keep a name while the first is added.
- **Refusing any change to a draft that moved at all.** An install that ends would refuse the name
  being typed.

## Consequences

An older purlis ignores the drafts and shows no setup under way. One that keeps a setup in
`pool-setup.json` again has it moved, as another draft, by the next newer one.
