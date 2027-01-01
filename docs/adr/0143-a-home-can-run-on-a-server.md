# A home can run on a server

**Decided 2026-12-26** by the operator, in the grilling of #10605 (milestone M84). This record is
accepted when the pull request that adds it is merged. It is the record
[ADR 0134](0134-a-project-has-one-home-and-every-client-attaches-to-it.md) left for later work.
The spec is [`docs/server-home.md`](../server-home.md). Nothing here changes code.

Amendments are files of their own, in [`0143/`](0143/).

## Context

ADR 0134 gave each project one home and made it the person's computer. A chat then runs only while
that computer is on. A runner does not help: it runs chats, but the window decides for them.

## The decision

**A home can run on a Linux server, with no window anywhere. The window and the phone are its
clients.**

1. **One daemon, an ordinary user.** A systemd user unit with lingering on. Never root.
2. **The home decides.** Everything a chat waits on is decided or held in the home, by the same code
   on a laptop and on a server.
3. **The server clones its projects from the forge.** Nothing is copied from the laptop without a
   yes. A project homed on the laptop stays there.
4. **SSH is the first transport.** The window reaches the home's local socket over SSH, through
   `purlis bridge` (ADR 0078 §2), and proves its device key inside. Listening on an address is
   opt-in, and a relay comes later.
5. **One window shows several homes** side by side. Homes never talk to each other.
6. **A server home runs its own chats in place** and never links to itself as a runner. A pool by
   itself never becomes a home.
7. **It starts locked after a reboot.** The secret stores and the device list are sealed, no chat
   starts, and it answers only *locked* and an unlock. A full device, a phone whose preset allows
   it, or the printed recovery code unlocks it. The code does nothing else. Unattended restart is
   opt-in and says what it gives up.
8. **Sign-ins are by device code** where the tool has one. Where it has none, as Claude Code today,
   its page is opened and the code it gives is pasted, on whichever device is open, a phone included.
   The token is kept in the home.
9. **Browsers run headless.** What needs a screen waits for a client that has one.

## Decided in writing this

Confirmed by the person on 2026-12-27.

- **D-10605-1. On the server, what a link and an unlock need stays outside the seal**: the home's
  link key, the route's setting, the paired devices' public keys, and the seal's key wrapped to each
  unlocking device and to the recovery code. With all of it sealed, a locked home could not listen,
  or tell who is unlocking it.
- **D-10605-2. The daemon's own restart, crash or update does not lock the home**, wherever its chats
  are kept through it. Otherwise each update would need an unlock while chats run.
- **D-10605-3. A backup of a server home carries its device list and link key, sealed**, though the
  link key is outside the seal on the server. A copied backup then can't pose as the home. It is
  opened by a full device's wrapped copy or the recovery code's, and the person confirms the device
  list before anyone else is let in. ADR 0136 §8 says a restore keeps no phone record. That stays
  true of a desktop. A server is replaced more often, and pairing every device again would come at
  the worst moment.
- **D-10605-4. In a container, an update is a reboot.** No service manager outlives the container to
  hold the chats' terminals.
- **D-10605-5. An account already used as a native SSH pool stops being one before it is a home.**
  ADR 0068 §1 allows one host for each user on a device.
- **D-10605-10. After the first device, a full device's pairing waits for a full device**, over SSH
  too. A phone may also be added by a paired phone, as a root action that waits. With no full device
  left, a shell on the server may pair for 10 minutes after the recovery code unlocked the home. SSH
  vouching each time would let a removed laptop pair itself again. This keeps the pairing honest, and
  is no wall against the server's own account, which is the person.
- **D-10605-11. The recovery code is 128 random bits, typed in a shell on the server.** Its wrapped
  copy can be tried offline, and with every device lost no client is left to type it in.
- **D-10605-12. A locked home sends no notice.** Whom to tell is sealed, and with no relay a notice
  reaches only a phone that could already see *locked*. The relay's record can decide it again.
- **D-10605-13. Where an account has its harness's device code off, the window carries the browser's
  answer**, as it does to a runner today. The page with a pasted code was ruled by the operator on
  2026-12-26, after Q7.
- **D-10605-14. A renewed sign-in must be of the same account.** Else renewing, which Standard may
  do, would bring in a new account, which is a root action.
- **D-10605-15. A container per chat is a Docker pool the home keeps on its own machine.** The ruling
  has container chats in place and no home linked to itself. Each container is a runner of its own,
  so both hold with the code there is.

## Consequences

- What the window decides and reads moves into the home first (#10617 to #10634, and #2226). The
  desktop gains from each: the window can close and the chats go on (#10607).
- A window on another machine needs rights of its own in the protocol, wider than a phone's and
  apart from the local window's (#10631).
- Until the relay, a phone reaches a server home only over a private network, with listening on.
- After a reboot nothing runs until the person unlocks it, and nobody is told. That is the price of a
  server whose disk alone opens no secret.
- Removing a device means removing its SSH key from the server too.
- The home's systemd unit is one across versions, unlike a runner's.
- The lock does not cover clones or chat history. The server's disk encryption does.
- The home needs a sealed store of its own, since a server has no keyring without a desktop
  session.

## Rejected

- **A pool that turns into a home.** A runner's words decide nothing today, and that is what makes
  it safe to run chats on a machine the person trusts less.
- **The home linking to its own machine as a runner.** It would give every local chat a second
  authority and a link to lose, and gain nothing.
- **Copying the laptop's projects to the server.** Unpushed work and secrets would go along unseen.
  The forge already holds what is meant to be shared.
- **Homes that sync, or fail over to each other.** Two authorities to merge (ADR 0134).
- **Listening on a public address by default.** Every server would be an open door from its first
  minute, and SSH already reaches each server a person has.
- **Waiting for the relay.** The window needs none, and the relay is a service purlis must run.
- **Trusting the SSH sign-in alone.** The home could not tell one device from another, so it could
  neither list nor remove one, and a locked home would have no key to open for.
- **Unattended restart as the default.** The key would sit beside what it opens.
- **A recovery code that pairs devices or answers asks.** A paper would then be a full device.
- **Running the daemon as root, or as a system service.** Nothing it does needs it, and each chat's
  sandbox would guard far more.
- **Renewing sign-ins through the window**, as a runner does today. They would end with the laptop
  off.
- **A virtual screen on the server for GUI programs.** A desktop to keep and secure for the few
  chats that need one.

## What it changes in other records

| Record | What |
|---|---|
| ADR 0134 §1 | the home may be a server, not only the person's computer |
| ADR 0068 §2 | a server home never exits for want of a window |
| ADR 0068 §5 | a scope for a full device on another machine |
| ADR 0068 §7 | a home's unit is one across versions, so systemd keeps its terminals through an update |
| ADR 0136 §4, §5, §7 | on a server home, a full device pairs a phone, confirms it and sets the route, where a desktop's own window does. A chat still can't |
| ADR 0136 §6 | a phone that may unlock holds one more key, for that alone |
| ADR 0136 §8 | a server home's backup carries the phone records and the link key, sealed |
