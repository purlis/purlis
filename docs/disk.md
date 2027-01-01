# Disk: who holds it, and what gives it back

The plan for purlis keeping its own disk in check, on the Mac and on runner pools. Written
2026-12-27 against `main` at 938276a48b. The person confirmed every decision the same day, as
written. **Built today** below says what already works; everything else is planned.

The rules for branch folders on the Mac come from the Repos view map (#7990) and its tickets. This
page adds what that map left open: runners, images, caches, small disks, and what happens to build
outputs when a chat ends.

## The problem, in numbers

| Where | What was seen |
| --- | --- |
| The Mac, 2026-11-28 (#7990) | 168 branch folders held 253 GB; the disk was 93% full |
| The Mac, 2026-12-19 (#6388) | Four active tasks took free space from 93 GB to 43 GB in about 80 minutes; their `target/` folders were 49, 16, 13 and 9 GB |
| A pool server, 2026-12-27 (#10742) | Its 387 GB disk was 98% full. One runner with no chat running held 329 GB of branch folders, mostly `target/`. Three older runners and two unused images were still there. A send of code failed, and the person cleaned up over SSH |

Build outputs are nearly all of it. They are also the one thing that can always be made again.

## Three kinds of bytes

1. **Work**: uncommitted changes, commits that are nowhere else, stashes, and ignored files no build
   wrote, such as `.env`. purlis never deletes work to make room, however full the disk is.
2. **Kept for the person**: conversations and sign-ins. They leave a runner only by being carried to
   another, or by the person's own act.
3. **Rebuildable**: build outputs, package and compile caches, and images. Losing them costs time
   and nothing else. Only these are cleared to make room.

## Who holds what, and what gives it back

| Bytes | Where | Owner | Given back when |
| --- | --- | --- | --- |
| Build outputs (`target/`, `node_modules/`, `dist/`) | in each branch folder, Mac and runner | the host of that disk | the chat ended and `target/` is unused for an hour; or the disk is low and they are the longest unused |
| Branch folder, Mac | `workspaces/<ws>/.worktrees/` | the app | it is a **finished folder** (ADR 0110) |
| Branch folder, runner | the same path, in the runner's home | the runner's session host | its chat ended, and the desktop has fetched everything in it |
| Trash | `<data>/app-state/<clone key>/trash/` | the app, or the runner's host | at once, in the background |
| Compile cache (sccache) | `<data>/cache-homes/<project key>/sccache/` | sccache, and the host of that disk | sccache drops the least recently used entries past the size limit purlis sets, 10 GiB for a project's together, or 2 GiB for each folder where there are more than five; all of it goes with the package caches below |
| Package caches (cargo, npm and others), and the tools mise installed for a project's chats | `<data>/cache-homes/<project key>/` | the host of that disk | the project is gone; or the disk is still low once build outputs were cleared, no chat of the project started for 30 days and none is open |
| Conversations and sign-ins on a runner | the runner's home volume | the person | they are carried to the pool's current runner, or the person discards them |
| An older runner: container and home volume | the pool's Docker engine | the desktop that made it | it has no chat, its work is fetched and its conversations are carried |
| Runner images | the pool's Docker engine | the desktop that pulled them | no kept runner and no pool uses them |
| A workspace nobody uses | `workspaces/<ws>/` | the person | #7618, a separate effort |

## Built today

**On the Mac**

- One test says whether a folder is finished, for every caller (`crates/purlis-core/src/finished.rs`).
- `purlis worktree prune` removes a workspace's finished folders (`prune.rs`, a front end over
  `sweep.rs`). An ended task's folder goes when its chat closes, its task merges or its project
  opens (`dispatchplace.rs`, `tidy`).
- A removal is written down first, moved to the trash, and deleted by a child process that checks
  each entry (`sweep/intent.rs`, `sweep/trash.rs`, `sweep/deleter.rs`). A folder that changed since
  it was judged is set aside, and `purlis doctor` lists what was left (`doctor/removed.rs`).
- A folder set aside can be put back while git still has its record, or deleted after a question that
  says what changed. Only the person does either, and only what the question showed is deleted
  (#8170, `sweep/setaside.rs`).
- What a removal keeps (its record, its month in Removed, the hidden ref with its commits) goes after
  30 days, once a day, and only once the clocks agree (#8161, `sweep/expiry.rs`).
- What counts as low goes by the disk's size (D-DISK-7, `sweep::Limits::on_disk`).
- Sizes, free space and low disk are measured (`measure.rs`, `measure/disks.rs`,
  `measure/volume.rs`), and the title bar says when the disk is low, on the chip of each workspace
  with a folder there and in the Notices centre (`LowDiskNotices.tsx`).
- A task's asking chat is told by purlis, once a fall, when the disk the task works on is under the
  floor, and the task's row and pane say so (#9010, `taskdisk.rs`). A task on a pool is told of the
  same way (#10756): the pool's runner says what is free over the link the app already keeps, so the
  task's chat need not start a command.
- **A pool's disk shows on its page, and one Notice says when it is low** (#10756, D-DISK-13,
  `purlis_core::pooldisk`, `app/src-tauri/src/pooldisks.rs`): what is free, then what holds the rest
  by kind, the largest first. The runner's host measures its own folders (`disk_held`, protocol
  1.142); the desktop reads older runners' homes and runner images from the engine, whose sizes count
  a layer two images share in each. It looks at most every ten minutes, never while every window is
  hidden, and only over a link it already keeps, since a link wakes a suspended runner. A part never
  read says "not read". One read before keeps its number and says when it was read, for as long as
  the app runs. Low and almost full go by D-DISK-7's limits. Pools on one engine share one Notice, and
  a pool that had no room for a send or a start has that Notice alone.
- Heavy builds take a slot, so chats do not all build at once (`buildslots.rs`). Slots limit
  processors, not disk.
- A chat's new task with a branch folder of its own waits while its disk is below the floor, and
  waiting tasks start one per reading once free space is a step past it (`diskwait.rs`, #8208). While
  one waits, a new one joins behind it whatever the disk has, and so does another open project's on
  the same disk. The person can start one anyway. Only a task a chat dispatches with a folder of its
  own waits: a handoff opens a chat the person reads, so it never does, and nor do the person's own
  New chat and New branch. What was taken back meanwhile holds at the start: a grant, a lock, a start
  without the sandbox. One cancelled, or dropped by "Start fresh", reads as cancelled to the chat that
  asked. The waiting tasks take at most half of the record a launch reads, some 40 with the longest
  briefs: past that a dispatch that would wait is refused, and says so. One that begins to wait has
  every folder swept at once, and the clearing below follows that sweep. **It is switched off**
  (`sweep::TASKS_WAIT_AS_SHIPPED`) until #8217 shows the waiting tasks.
- An optional shared compile cache on macOS (`sandbox/compile_cache.rs`). purlis states its size
  limit (`SCCACHE_CACHE_SIZE`, #10751): 10 GiB for a project, shared out evenly over its personas'
  and levels' cache folders, and never less than 2 GiB for one. **The floor wins**: up to
  five folders stay within the 10 GiB, and each one more may add 2 GiB (six 12 GiB, ten 20 GiB).
  sccache keeps to it as a chat's own server starts, so a folder made later is made room for at the
  others' next starts.
- The caches of a project that is gone are removed (`leftovers.rs`, `sweep_homes`).
- One function clears a folder's build outputs and keeps the folder (`sweep/clearing.rs`,
  `sweep::clear`). It refuses anything git does not call a build output now, a folder a chat is
  using, a build in progress, and anything outside the folder. The sweeper calls it on the Mac, and
  a runner's session host on a runner (below).
- Which folders' build outputs may go, in what order, and until when, is one pure function
  (`sweep/order.rs`), for the Mac and a runner. Both also read when an output was last used in one
  way, as deep in a `target/` as a build writes.
- **The sweeper clears build outputs by itself**, with no first yes (#8207, #10749,
  `sweep/clearing/run.rs`). An ended chat's `target/` goes once it is unused for an hour, whatever the
  free space, merged or not; its other build outputs go only while the disk is low. While the disk is low those of every folder no chat worked in for an hour go
  too, and at the floor an ended chat's do not wait the hour. With room on the disk a folder no chat
  ended in keeps its outputs, merged or not. One disk and one folder at a time: commits on their
  base, then ended chats, then the longest unused, then the largest. The folder a chat left is read again an hour later. It
  waits until this computer's clock has been steady for half an hour. A chat standing in a folder
  cleared for low disk is told at its next turn.
- **The person can have the build outputs of chosen folders cleared** (#10750,
  `sweep/clearing/chosen.rs`), of any kind and whatever the free space. The list says first what goes
  and what stays, and each folder is judged again before anything goes. The rules above hold for the
  person too: a chat or a build in the folder, a use within the hour, another folder's link into an
  output, and the half hour after purlis starts each keep it, with a sentence. A folder on another
  disk stays. The window does not show it yet (#8219).
- **An idle project's caches go last** (#10751, `sweep/caches.rs`), by one function for the Mac and
  a runner. Once a run read every folder on the disk and cleared what may go, and the disk is still
  low, the cache home of a project goes if no chat of it started for 30 days and none is open: the
  longest idle first, until free space is a step past the threshold. A home is renamed aside in one
  step and then deleted, so a chat finds a whole one or none, and its next start makes a new one.
  No start waits while a home is looked through: who is open is asked before that look and again
  after it.
  The app judges its own project by who is open in it, and any other by whether an app holds it, its
  record of open chats names one, or a session host runs a program in it. What cannot be read, a
  start in the future, a write in the last hour and a cache cargo holds each keep the caches.
- **Whether a chat ended is read the same way on the Mac and a runner** (`sweep/ended.rs`). On the
  Mac the chat's closed record says so. A folder whose records, claim or tasks cannot be read, or
  that another chat or a working task may be using, keeps its outputs as an open chat's.

**On a runner**

- **Before it takes a send of code or starts a chat, a runner makes room** (#10752,
  `crates/host/src/makingroom.rs`, `sweep/runner/room.rs`): below its floor, or where the send names
  more bytes than are free, it clears by the same look as below, at most 20 seconds in all
  (`MAKING_ROOM_WITHIN`), and one clearing serves every send and start that waits. Still short, it
  refuses `no_room` before the send's first byte, or before anything of the start is made, and names
  the three largest of branch folders, caches, repositories, and conversations with sign-ins, by
  size (`sweep/runner/holders.rs`). One that could not be measured in time is left out, and
  while they are measured again it names what was measured last (#10756). A shell is
  never refused, a send that brings no bundle waits for no room, and free space that cannot be read
  refuses nothing. The folder a chat is to stand in is not cleared for its own start. A send the
  person cancels stops waiting at once, and the clearing runs to its end. The window says a refusal
  in one Notice for the pool (`poolroom.rs`), and a start's wait for its answer leaves out the time
  the runner says it makes room.
- An older runner is removed with its home once no chat is on it, its work is fetched and its home
  holds no conversation (`app/src-tauri/src/poolfollow.rs`, `pools::drain`). One whose
  home holds a conversation that could not be carried waits for the person, and so does a home left
  by a container removed outside purlis, even with every conversation carried: nothing can say what
  work it holds. Of several older runners of a pool, the newest one's conversations go first, for a
  look and for Bring back (#10831).
- Devices shows what each pool's runner homes hold (`dockerpool::homes_held`).
- A runner image this desktop pulled leaves its engine once no pool, runner or container there uses
  it (`pulledimages.rs`, #10755).
- A runner's session host clears its chats' build outputs by itself, with no desktop linked
  (`sweep/runner.rs`, `crates/host/src/clearing.rs`, #10748): an ended chat's `target/`
  once it is unused for an hour, and while the disk is low the longest unused first. It looks as it
  starts and then every minute, or every two while the disk is low. Only the project copies in purlis's data home
  are read. After an update, chats that ended under the older version's host count as open and idle,
  so their outputs go only while the disk is low.
- A stopped runner of a Docker pool has its build outputs cleared for it (`pools/clearing.rs`,
  `dockerpool/clearing.rs`, #10754): a short-lived container of the pool's image runs that same
  look over its home, once a stop, and again when an ended chat's hour is over or the engine's disk
  is low. A start of the runner stops the clearing first. No look at the pools waits
  for a clearing, and one pass over the stopped runners goes at a time. A runner whose container is
  gone, and one of another kind of pool, is not cleared so.
- A runner's session host clears the caches of its idle projects too, by the same function, once its
  clock has been steady for half an hour (#10751). Room for a send or a start is made of build outputs
  alone, and never waits for caches to be deleted. A stopped runner keeps its caches: the one look
  over its home cannot tell how long they were idle. A chat its host does not know to have ended
  keeps them.
- An ended chat's folder leaves a runner once its work is fetched (`sweep/runner/fetched.rs`,
  `sweep/fetched.rs`, #10328): the desktop names the commit it has, as a chat ends, at each fetch
  that settles and before a task starts on the branch, and the runner's host decides. What keeps a
  folder is listed in ADR 0078's amendment of 2026-12-30.

That explains the pool server: its 329 GB was left by chats no longer running, on a machine where
nothing looked for it.

## Decisions

### Who cleans, and by which rules

- **D-DISK-1. The host of a disk cleans that disk.** The app cleans the Mac. A runner's session host
  cleans its own home, also while no desktop is linked. The desktop cleans what only the Docker
  engine can see: containers, volumes and images. A runner that is stopped, or too old to clean
  itself, is cleaned by a short-lived container the desktop runs over its home, as its sign-ins are
  carried today. *Confirmed by the person on 2026-12-27.*
- **D-DISK-2. One set of rules, in `purlis-core`'s `sweep`.** The app and the runner's host call the
  same functions with the same limits, so a runner gets no cleaner of its own. *Confirmed by the
  person on 2026-12-27.*

### Build outputs

- **D-DISK-3. Each branch folder keeps its own `target/`. purlis does not share one.** Cargo locks a
  build folder while it builds, so chats sharing one would wait for each other. Chats would also
  overwrite each other's results, and one chat could change a program another chat runs. ADR 0086
  already turned down a shared target. The cost of clearing comes down through sccache instead,
  which Cargo's own guide points to for sharing builds. Look at this again when Cargo ships its
  planned [cache across workspaces](https://rust-lang.github.io/rust-project-goals/2026/cargo-cross-workspace-cache.html).
  *Confirmed by the person on 2026-12-27.*
- **D-DISK-4. When a chat ends, its build outputs can go.** A chat has ended when it is closed, or
  its task has ended. Once they have been unused for an hour, its folder's build outputs are cleared
  whatever the free space, merged or not. The folder and its branch stay. At the floor (D-DISK-7)
  they do not wait the hour. Opening the chat again costs one full build. This goes further than the
  Repos view's D3.3, which clears an unmerged folder only when the disk is low. *Confirmed by the
  person on 2026-12-27.*
  *Narrowed 2026-12-30 as it was built (#10749):* with room on the disk only `target/` goes. An
  output in use is never touched (rule 3), and for `node_modules/`, `dist/` and the other kinds
  purlis cannot tell: a dev server in the person's own terminal writes nothing there and holds no
  lock. Those go while the disk is low, in D-DISK-6's order.
- **D-DISK-5. Clearing build outputs needs no first yes.** The Repos view asks for one yes before
  purlis removes folders by itself, and D17.5 put clearing behind the same yes. Clearing loses no
  work, and a runner has no list to say yes on. The yes stays for removing folders. Built by #10749.
  *Confirmed by the person on 2026-12-27.*
- **D-DISK-6. When the disk is low, the longest unused go first.** The order is: folders whose
  commits reached their base, then ended chats, then open chats idle for an hour; within each, the
  longest unused, then the largest. Clearing stops once free space is one step past the threshold.
  *Confirmed by the person on 2026-12-27.*

### Limits

- **D-DISK-7. The limits scale down on a small disk.** Today's numbers suit a big disk and would
  keep a 40 GB one low for ever. Disks of 200 GB and more are unchanged. Built by #8347
  (`sweep::Limits::on_disk`). *Confirmed by the person on 2026-12-27.*

  | Limit | Before | Now | On 1 TB | On 100 GB | On 20 GB |
  | --- | --- | --- | --- | --- | --- |
  | Low | 50 GB or 10%, the larger | 50 GB or 25%, the smaller, and never under 10% | 100 GB | 25 GB | 5 GB |
  | Floor | 15 GB | 15 GB or 10%, the smaller | 15 GB | 10 GB | 2 GB |
  | Step | 5 GB | 5 GB or 5%, the smaller | 5 GB | 5 GB | 1 GB |

- **D-DISK-8. Short of room, purlis makes room first and only then says no.** Before a send of code
  or a start, the runner's host reads its free space. If the disk is below the floor, or the send
  needs more than is free, it clears build outputs by D-DISK-6 and reads again. If it is still
  short, it refuses, naming the free space and the three largest holders. On the Mac a task waits
  for disk instead (#8208). *Confirmed by the person on 2026-12-27.*

### Runners and pools

- **D-DISK-9. An ended chat's folder leaves the runner once its work is on the desktop.** The
  desktop names the folder and the commit it has fetched. The runner's host removes the folder only
  if no chat is in it, its branch is at that commit, and it holds no uncommitted change, stash or
  ignored file a build did not write. In any doubt it stays, without its build outputs. *Confirmed
  by the person on 2026-12-27.*
- **D-DISK-10. purlis carries an older runner's conversations itself.** A stopped older runner
  that held a conversation waited for **Bring back conversations**, so it could stay for days. purlis
  does that copy as the runner drains, as it already does for sign-ins. The person is asked only
  about what could not be carried. This changes the ruling of 2026-11-02 (#4633). *Confirmed by the
  person on 2026-12-27.*
- **D-DISK-11. purlis removes only images it pulled, one at a time, by digest.** It does so once no
  pool, kept runner or container uses one, and never by force. It never runs `docker system prune`
  or `docker builder prune`: the machine may be shared, and pools pull images rather than build
  them, so any build cache there is somebody else's. #10742 asked for the build cache to go too;
  this narrows it. *Confirmed by the person on 2026-12-27.*

### Caches

- **D-DISK-12. Caches are kept, and bounded.** They are what makes a cleared folder cheap to build
  again, so they go last. The compile cache gets a stated size limit. When the disk is still low
  after build outputs are cleared, the cache home of a project goes if no chat of it started for 30
  days and none is open. *Confirmed by the person on 2026-12-27.*

### What the person sees

- **D-DISK-13. Low disk is said before anything fails, and says what holds the space.** The title
  bar's workspace chip says it for the Mac, and the pool's row and Pool page say it for a pool. Both
  name the disk, its free space and its largest holders by kind: branch folders, build outputs,
  caches, older runners, images. *Confirmed by the person on 2026-12-27.*
- **D-DISK-14. purlis reports a full disk; the chat does not have to.** A chat on a full disk may be
  unable to start any command (#9010). At the floor, the host that runs a task tells its asking chat
  once, and the person sees the Notice. *Confirmed by the person on 2026-12-27.*

No new ADR is needed. Every choice here can be undone by a later release, because it clears only
what can be made again or is already somewhere else. The tickets for D-DISK-5, 7 and 9 each amend
the ADR they change (0110, 0086 and 0078) in the pull request that builds them. D-DISK-10 changes a
ruling of the person's, so ADR 0089 already has its
[amendment](adr/0089/2026-12-27-purlis-carries-an-older-runners-conversations-itself.md).

## Safety rules

A change that breaks one of these is wrong, whatever it frees.

1. **Work is never deleted to make room.** Pressure clears rebuildable bytes only.
2. **What cannot be read is kept.** An unreadable status, record, claim or home keeps its folder or
   runner, and says why.
3. **A build in progress is never touched.** An hour without a turn does not prove a folder is idle:
   a build can outlast it in the background. An output is in use while a chat's build slot is held
   there, or while Cargo's own lock in it is taken.
4. **Nothing is deleted through a link, or outside the folder**, and nothing another folder links
   into.
5. **A folder leaves a runner only at the commit the desktop says it has fetched.** The runner
   checks that itself, on its own disk, at that moment.
6. **An older runner is removed only when nothing on it is owed**: no chat, no commit to fetch, no
   conversation left to carry.
7. **On an engine, purlis removes only what this desktop made or pulled**, by id or digest.
8. **Each clearing is written down** with what went, why and how much, and said where the person
   looks.

## The order of work

"Decisions" names the decisions a ticket builds, all confirmed on 2026-12-27. The others follow
rules already ruled on.

| # | Ticket | Blocked by | Decisions |
| --- | --- | --- | --- |
| 1 | The title bar says when the disk is low, before anything fails (#10747) | nothing | |
| 2 | `sweep::clear` clears a folder's build outputs safely (#8206) | nothing | |
| 3 | The disk limits scale down on a small disk (#8347) | nothing | D-DISK-7 |
| 4 | A runner clears an ended chat's build outputs by itself (#10748) | #8206, #8347 | D-DISK-1, 2, 4, 5, 6 |
| 5 | The Mac clears build outputs at the floor, and after the yes when the disk is low (#8207) | #8206 | |
| 6 | An older runner is kept until its chats' conversations are carried over (#10737) | nothing | |
| 7 | An older runner's conversations are carried by purlis (#10753) | #10737 | D-DISK-10 |
| 8 | A pool's engine keeps only the runner images in use (#10755) | nothing | D-DISK-11 |
| 9 | A runner that cannot clean itself has its build outputs cleared for it (#10754) | #10748 | D-DISK-1 |
| 10 | A runner makes room before a send of code or a start (#10752) | #10748 | D-DISK-8 |
| 11 | An ended chat's folder leaves the runner once its work is fetched (#10328) | #10748 | D-DISK-9 |
| 12 | An ended chat's build outputs are cleared on the Mac, with no first yes (#10749) | #8207, #10748 | D-DISK-4, 5 |
| 13 | A full disk is told to the asking chat by purlis (#9010) | nothing | D-DISK-14 |
| 14 | Caches have a size limit, and an idle project's go (#10751) | #8207 | D-DISK-12 |
| 15 | Devices: Disk held says not read, or size not known (#3856) | nothing | |
| 16 | The Pool page lists older runners and removes one by hand (#10184) | nothing | |
| 17 | A pool's disk shows in the window, with a Notice (#10756) | #10752, #3856 | D-DISK-13, 14 |
| 18 | Clear build outputs, when the person asks (#10750) | #8207, #8164 | |
| 19 | A new task waits for disk below the floor (#8208): built, switched off until row 20 | nothing | |
| 20 | Free space and the notices in the Repos view (#8217), which also switches row 19 on | #8208, #8189, #8206, #10747 | |

Removing finished folders by themselves on the Mac stays with the Repos view's phase 3 (#8190),
which starts once #8171 is done.

**Tickets 2 to 5 give the most back.** #8206 and #8207 no longer wait for the Repos view's third
phase: below the floor no yes is needed, and every part they need for that has landed. What does
need the yes switches on when #8194 lands.

**Read, and left as they are:** #9647 (how long a fresh runner's check may take) still waits for the
person's ruling, though smaller homes make the check faster. #10509 and #1391 do not change what
holds the disk; a hibernated chat counts as open and idle. #9403 (a prune that never answers on 465
folders) stays a bug of its own. #7618 is about whole workspaces; its lighter step, dropping build
caches of idle workspaces, is covered by D-DISK-4 and D-DISK-12.
