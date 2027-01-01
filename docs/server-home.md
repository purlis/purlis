# A home on a server

The spec of a purlis home that runs on a Linux server (#10605, milestone M84 · Server home). The
operator agreed the decisions in it on 2026-12-26. This text is accepted when the pull request that
adds it is merged. Nothing here is built yet.

- The decisions, and what was rejected:
  [ADR 0143](adr/0143-a-home-can-run-on-a-server.md), and
  [its amendment of 2027-01-01](adr/0143/2027-01-01-how-the-seal-is-opened-and-what-stays-outside-it.md)
  on the seal.
- How a server home is sealed and unlocked: [the design note](server-home-seal.md).
- What a phone may decide:
  [ADR 0134, amended 2026-12-26](adr/0134/2026-12-26-what-each-phone-preset-may-decide.md).
- The words **server home**, **locked home**, **unlock**, **recovery code**, **full device**,
  **phone preset**, **big action** and **root action**: [`CONTEXT.md`](../CONTEXT.md).

## Destination

A person's home runs on a Linux server. The laptop can be closed or off: the chats keep running,
keep asking, and take answers from any paired device. The Mac window and the phone are both
clients of that home.

## How it runs

- **One purlis daemon, as an ordinary user, never root.** `purlis home` runs it under a systemd
  user unit with lingering on, so it outlives every sign-out. An account that can't linger is
  refused, with the command an administrator runs.
- **It decides by itself.** Everything a chat can wait on is decided or held in the home. The
  window is one way to answer, never a part the home needs.
- **It clones each project from its forge**, with a forge sign-in of its own. Nothing is copied
  from the laptop without the person's yes.
- **A project homed on the laptop stays there.** Cloned on the server too, it has two homes with
  separate chats, and they meet in the forge (ADR 0134). While its laptop is off, a project whose
  home is the laptop can't be reached.

## What lives where

| In the server home | On a machine with a screen |
|---|---|
| Projects, clones and branch folders | The window: its size, theme and layout |
| Chats, their history, and every ask | A desktop editor opened on a file |
| Settings, policy, grants, limits, phone presets | Desktop GUI programs |
| Vaults, and the harness and forge sign-ins | The password manager's desktop link |
| The list of devices and what each may do | Watching or taking over a browser |
| Whether a chat's prompt is known to be empty (#10601) | Theme previews |
| Its pools and their runners | |
| Notifications: who is told, and of what | |

**The prompt value of #10601** says *empty*, *holds unsent words* or *not known*, and never what the
words are. A phone's message is typed only at a prompt known to be empty. With no window, nobody
types at the pane to clear a *not known*, so the home follows the keys itself.

- **Built:** the session host follows every key it types into a chat, by the window's own rules, and
  holds the value in memory. A window says whose bytes it sends. Bytes that don't say leave the
  prompt *not known*: for the rest of the run in a Claude Code or Codex chat, and until the person
  sends a line in any other.
- **Built, for Claude Code and Codex:** the host also knows the prompt is empty when the harness
  reports that it took exactly the line the host typed. For that it holds the line being typed, in
  memory alone, until Enter, and not once a hook tells of a question. There, one key the
  host did not see leaves the prompt *not known* for the rest of the chat's run
  ([ADR 0139, as amended](adr/0139/2026-12-29-a-prompt-is-known-to-be-empty-by-proof.md)).
- **Built: the window asks the host** as it types a phone's message. The window's own copy still
  decides, and the host's is added to it: it lets a message through where the window did not follow
  the chat from its start and the host knows the prompt to be empty, and it keeps one out where the
  host knows that something is there
  ([ADR 0139, as amended](adr/0139/2026-12-30-the-window-asks-its-session-host-whether-a-prompt-is-empty.md)).
- **Which restarts it outlives:** the host's value stays when a window crashes or its link ends while
  the chats run on, and when systemd starts the same version of the session host again. An update is no
  such restart: the new version takes over none of the chats. The value does not stay when purlis quits,
  which ends every chat, nor when the host crashes: a chat the next host takes back is then *not
  known* for the rest of its run.
- **Built: the home keeps the value across its own restart**, on Linux under systemd. As it stops it
  takes no more keys and writes *empty* or *holds something* into the memory systemd holds for each
  chat, and into no file. The next host uses it once
  ([ADR 0139, as amended](adr/0139/2026-12-30-a-prompt-is-known-over-the-homes-own-restart.md)).
- **With no window**, a message is typed only where the host knows the prompt to be empty and the chat
  is at rest. The home never types to clear a prompt. The way out of *not known* is to end the chat and
  start it again on its conversation.

## How a client reaches it

| Route | When | Who uses it |
|---|---|---|
| **SSH** | first | The window. `purlis bridge` on the server pipes the connection to the home's local socket (ADR 0078 §2), and the window proves its device key to the home inside it. The server opens no new port |
| **Listening on an address** | off until the person turns it on | A phone on the same private network, by ADR 0136's route |
| **Relay** | a later milestone | A phone from anywhere |

- **SSH carries, the device key admits.** A client that comes in without a paired key gets no answer
  but pairing.
- **Whoever can sign in to the server's account is the person**, as ADR 0136 §1 reads it on a
  computer. A process of that account can reach what the home has open. So removing a device has two
  parts: its key leaves the home's list, and its SSH key leaves the account. The window says the
  second part, with the key to remove where it knows it. While the home is locked, the account alone
  opens no secret.
- **Until the relay, a phone reaches a server home only over a private network** where the person
  turned listening on.
- **The first device** is paired from the server's own account: by the setup the window runs over
  SSH, or by a `purlis home` command in a shell there. No other device exists to confirm it, so
  the SSH sign-in vouches, as it does for a runner (ADR 0078). A locked home pairs nobody.
- **Every later window waits for a full device to confirm it**, over SSH too. Where no full device is
  left, the person stops the home, unlocks it with the recovery code in a shell on the server, and
  that shell can remove and pair devices for the next 10 minutes. The code itself still only unlocks.
- **A phone's preset is raised only by a full device**, or when one confirms the phone's own ask.
  Waiting never raises it.
- **A phone is paired from a full device**, which shows the code and takes the number (ADR 0136 §4).
  A paired phone may ask to add another phone, which is a root action and waits.
  A full device also turns listening on and picks its network (ADR 0136 §5).
- A key can be removed from the home's list or by the device itself.

## One window, several homes

The window is a client of every home it is paired with: the laptop's own and each server home. They
are shown side by side, and each project is marked with its home. A home that is locked or can't be
reached says so on its own rows, and the others go on.

Homes never talk to each other. Only the window puts them together, and an action goes to the one
home that holds the project.

## A home and a pool on one machine

- **A server home runs its own chats in place**, natively. It never links to itself as a runner.
- **For a container per chat it keeps a Docker pool of its own** on the same machine. Each container
  is a runner with a key of its own, as on a desktop today, and the home decides for it (#10630).
- **A home that is itself in a container runs native chats only.** It isn't given the engine's
  socket, which would be root on the server.
- **Other pools stay runners behind it.** A pool by itself never becomes a home.
- **One account runs one daemon.** Where the laptop already uses that account as a native SSH
  pool, setup lets the pool's chats finish and removes the pool first, or uses another account.
  A Docker pool the laptop keeps on that server has its own runners. It may stay, and stays the
  laptop's.

## Locked after a reboot

A server home starts **locked**.

| | Locked | Unlocked |
|---|---|---|
| What it answers | *locked*, and what an unlock needs, the server's proof included | everything, by each device's rights |
| Secret stores and the device list | sealed | open to the home |
| Harness and forge sign-ins | not used | used |
| Chats | none starts | those that were open come back |

- **Who unlocks it:** any full device, or a phone at Standard or Full, with Face ID.
- **A device can tell the real server before it sends the seal's key.** The proof comes from outside
  the disk: a key in a TPM or a Secure Enclave, or a pin the person confirms on a device. The
  recovery code needs none, since it is typed in a shell on the server.
- **A locked home gives one answer, whatever was asked:** *locked*. A device that may unlock is also
  given what it needs to unlock, the server's proof included. A caller on the network with no paired
  key gets no answer ([each answer](server-home-seal.md#what-a-locked-home-answers)).
- **What a phone sees at a locked home:** at Read and answer, only *locked*. At Standard or Full, an
  unlock with Face ID and nothing else.
- **A phone does not unlock an older home**, one that is behind what the phone remembers, as after a
  restore. A full device or the recovery code does.
- **A frozen phone can't unlock.** Freezing takes its right to unlock, and unfreezing gives it back.
  A phone past its daily cap can.
- **A locked home sends no notice.** The devices it would tell are in the sealed list. The window and
  the phone say *locked* when they next reach it. So after a reboot with nobody looking, the chats
  wait.
- **The recovery code** is made at setup and shown once, to print. It unlocks a server home and does
  nothing else: it pairs no device and answers no ask. A full device can make a new one, which ends
  the old one.
  - It is 128 random bits, made by the home and never chosen. Its wrapped copy can be tried by anyone
    who holds the disk, so its strength is the seal's.
  - It is typed at `purlis home unlock`, in a shell on the server. The command reads it from the
    terminal unseen, and never as an argument.
- **So one lost device never locks the person out.** Setup is done only once the code exists.
- **Every store that holds a secret is sealed**, a harness's sign-in files and a plain-file vault
  included. [The table](server-home-seal.md#every-store-that-holds-a-secret) names each one. The
  home's link key stays outside.
- **What stays outside the seal** is only what a link and an unlock need:
  - the home's link key, and the route's setting, so it can listen;
  - for each paired device, its public link and device keys (ADR 0136 §6), so it can be told
    *locked*;
  - for each device that may unlock, a public key made for that, and the seal's key wrapped to it;
  - the seal's key wrapped to the recovery code;
  - the seal's id, the generation and the format's version;
  - the signatures, and the handovers from each generation's signing key to the next;
  - for each change a device ordered, that device's public device key.

  These hold no name, preset or freeze, and grant nothing else.
- **A phone's unlocking key is one of its own**, in the Secure Enclave, usable only with Face ID. The
  approval key of #10616 signs and can't open anything. A changed face ends both. Pairing again gives
  the home a new key to wrap to, so it is done while the home is unlocked.
- **Removing or freezing a device, or taking its right to unlock, changes the seal's key.** The home
  wraps the new one to the devices left, by their public keys, so none has to be there. A copy kept
  from before opens nothing on the server.
- **The seal's key changes in the first step** of a freeze or a removal. The browsers' kept logins,
  which can be large, are written again under a new key of their own in the second, and the answer
  says which step is done.
- **A restart, a crash or an update of the daemon does not lock it** where its chats are kept too.
  systemd holds the seal's key with the chats' terminals, in memory. A reboot or a stopped service
  locks it. So does a home that keeps crashing: when systemd gives up on it, it drops both, and the
  chats come back after an unlock.
- **Unattended restart is opt-in**, turned on from a full device. It keeps the seal's key on the
  server, and the switch says what that gives up: anyone who can read the server's disk can then
  open its secrets.

**What the lock does not cover:** the clones and the chat history on the server's disk. Disk
encryption covers those, and setup says so.

## Signing in with the laptop off

The home runs the sign-in, and any open client shows it. The token goes to the home and stays there,
and the home renews it. No client is sent it.

| Way | For | What the person does |
|---|---|---|
| **Device code** | GitHub, and each harness that has one | reads a code on the client and approves it in a browser anywhere |
| **A page and a pasted code** | a harness with no device code, as Claude Code today | opens the page on whichever device is open, a phone included, and pastes the code it gives into the client. The client passes it to the home once, and neither keeps or logs it |
| **The browser's answer, carried** | where an account has the device code off, as Codex allows | signs in from the window, which carries the answer to the home as it does to a runner today |

A sign-in that ended raises one ask, and its chats go on once it is renewed.

**Renewing keeps the account.** Renewing is Standard's and a new account is a root action, so the
home checks whose the new sign-in is. One of another account is dropped, and the ask stays. Where a
harness can't say whose it is, the sign-in counts as a new account.

## Browsers

A chat's browser runs headless on the server. A page that needs the person waits as an ask and
says it needs a client with a screen. The window shows that browser and lets the person take it
over. Streaming a browser to a phone comes later.

## Updates that keep chats

- **One press from a full device updates the home.** The new version takes the running chats over
  from the old one (ADR 0068 §7), mid-turn included, and the home stays unlocked.
- **Where the hand-over can't run**, each chat ends at its next turn end and resumes on the new
  version. The client says which chats before the press.
- **The home is one systemd unit across versions.** Today each version of a runner's host has a unit
  of its own, and systemd keeps the terminals for that unit alone, so nothing passes between
  versions. A home's unit keeps its name, and an update changes the program it starts. The terminals
  and the seal's key then stay with the unit.
- **A failed update goes back to the old version** and says why.
- **In a container, an update replaces the container**, so it is a reboot: chats end, the home
  locks, and the chats come back after the unlock. The client says so before the press.

## Backup and restore

- **A backup holds** the list of projects, chat history, asks, settings, the secrets, the device list
  and the home's link key. The last three are in it only sealed.
- **Outside the seal it carries** the seal's key wrapped to each full device and to the recovery
  code, with those devices' public unlocking keys, and the seal's id, generation, format's version,
  signatures and handovers. It has no phone's copy. What opens a backup is a full device or the code,
  and nothing in the file.
- **A restored home starts locked**, and has no link key until it is unlocked. So its first unlock is
  by a full device over SSH, in a restore the person started there, or by the recovery code.
- **The person then confirms the device list.** Until they do, only the device that unlocked it is
  let in, or the shell where the code was typed. Where a home that unlocked itself turns out to be
  older than a full device remembers, the full device on which the person answered is let in, and no
  other. A device removed after the backup was made is in the list again, and this is where it is
  left out. The seal's key changes then, and the phones that stay reach the home without pairing.
- **A removal doesn't reach a backup made before it.** The removed device's copy still opens that
  file. Removing a device says so, and names the backups to delete that the home knows of.
- **A restore replaces the old home.** The person stops the old server first: two running copies
  would be two homes with one key. The restored home runs no action a client had queued for the old
  one (ADR 0135 §4).

## Setup, and from a pool's server

- A small command-line package and a container, both for x86 and ARM.
- **From the window: *Make this server your home***, offered for any server it can sign in to over
  SSH, and on the page of a pool that already runs on one. One guided flow installs the home, pairs
  the window, shows the recovery code, signs in the forge and harness, and clones the projects the
  person picks.
- Each project stays on the laptop as it was. The flow lists what it would copy, and copies
  nothing without a yes.

## The order of the tickets

Each lands green alone. The tickets before
[#10608](https://github.com/purlis/purlis/issues/10608) improve the desktop's home too: with a
window open there is one decider, not two.

| | Ticket | After |
|---|---|---|
| 1 | [Server home: spec and record #10605](https://github.com/purlis/purlis/issues/10605) | |
| 2 | [Server home: what the home does not decide yet #10606](https://github.com/purlis/purlis/issues/10606) (the audit) | |
| 3 | [Server home: the home answers a chat's quick questions itself #10617](https://github.com/purlis/purlis/issues/10617) | 1 |
| 4 | [Server home: permission asks wait in the home and are answered there #10619](https://github.com/purlis/purlis/issues/10619) | 3 |
| 5 | [A chat reattached after a relaunch takes phone messages again without a line typed at its pane #10601](https://github.com/purlis/purlis/issues/10601) | |
| 6 | [Server home: the window closes and the chats keep running #10607](https://github.com/purlis/purlis/issues/10607) | 3, 4, 5 |
| 7 | [Server home: it opens a project, starts chats and brings them back #10618](https://github.com/purlis/purlis/issues/10618) | 3 |
| 8 | [Server home: a chat's state, the list of asks and what was seen are the home's #10620](https://github.com/purlis/purlis/issues/10620) | 4, 7 |
| 9 | [Dispatch decisions and what a program's end moves are made in the session host #2226](https://github.com/purlis/purlis/issues/2226) | |
| 10 | [Server home: dispatch grants and held dispatches live in the home #10621](https://github.com/purlis/purlis/issues/10621) | 4, 7, 9 |
| 11 | [Server home: a task's questions, messages, waits and stops are carried by the home #10622](https://github.com/purlis/purlis/issues/10622) | 5, 10 |
| 12 | [Server home: limits, pauses, silence and hibernation run on the home's clock #10623](https://github.com/purlis/purlis/issues/10623) | 7, 11 |
| 13 | [Server home: a sandbox block is asked and answered in the home #10624](https://github.com/purlis/purlis/issues/10624) | 4, 7 |
| 14 | [Server home: vault reads, Secret asks and logins are decided in the home #10625](https://github.com/purlis/purlis/issues/10625) | 4, 7 |
| 15 | [Server home: the forge route and its sign-in run in the home #10626](https://github.com/purlis/purlis/issues/10626) | 4, 7 |
| 16 | [Server home: merges and other held forge acts wait in the home #10627](https://github.com/purlis/purlis/issues/10627) | 4, 15 |
| 17 | [Server home: a chat's browser is allowed and driven with no window #10628](https://github.com/purlis/purlis/issues/10628) | 4, 14 |
| 18 | [Server home: brokered writes, commits and proposals are taken by the home #10629](https://github.com/purlis/purlis/issues/10629) | 4 |
| 19 | [Server home: the home links its own runners and answers their chats #10630](https://github.com/purlis/purlis/issues/10630) | 10, 13, 14, 16 |
| 20 | [Server home: settings, approvals and the project's policy are changed through the home #10631](https://github.com/purlis/purlis/issues/10631) | 4 |
| 21 | [Server home: Repos, Work, files and diffs are read through the home #10632](https://github.com/purlis/purlis/issues/10632) | 7 |
| 22 | [Server home: chat log, activity, artifacts and memory are read through the home #10633](https://github.com/purlis/purlis/issues/10633) | 7 |
| 23 | [Server home: a phone starts, messages, reads and is notified with no window #10634](https://github.com/purlis/purlis/issues/10634) | 5, 8, 11 |
| 24 | [Server home: a home with no window on Linux #10608](https://github.com/purlis/purlis/issues/10608) | 3, 4, 7 to 23 |
| 25 | [Server home: the Mac window attaches to a server home #10609](https://github.com/purlis/purlis/issues/10609) | 24 |
| 26 | [Server home: locked after a reboot until a paired device unlocks it #10610](https://github.com/purlis/purlis/issues/10610) | 24, 25 |
| 27 | [Server home: updates that keep chats #10611](https://github.com/purlis/purlis/issues/10611) | 24, 26 |
| 28 | [Server home: package, container and guided setup #10612](https://github.com/purlis/purlis/issues/10612) | 24, 25, 26 |
| 29 | [Server home: backup and restore #10613](https://github.com/purlis/purlis/issues/10613) | 24, 26 |
| 30 | [Server home: real-infra test end to end #10614](https://github.com/purlis/purlis/issues/10614) | 24 to 27 |

- **The secret store comes in two steps.** A server with no desktop session has no keyring, so
  #10608 adds a sealed store of the home's own, with its key on the server. #10610 takes that key
  off the server and makes *locked* the default. So #10612, which offers a server home to people,
  waits for #10610.
- **#10609 builds the list of several devices' keys.** A runner's `peers.json` holds one desktop
  today. Phones stay in `phones.json`.
- **No ticket builds the phone presets yet.** Until one does, a phone has the rights ADR 0134 §3
  gives it today, on a server home too, and only a full device or the recovery code unlocks.

## Out of scope

The relay; moving a home, or a project with its chat history; sharing a home between people; one
inbox across homes; streaming a browser to a phone; port forwarding; a server home on macOS or
Windows.

## How it is judged

The milestone is done when the paragraph under _Destination_ is true on a real server with the
laptop off, and #10614 holds it on every pull request that touches the home.
