# A home can run on a server

**Decided 2026-12-26** by the operator, in the grilling of #10605 (milestone M84). This record is
accepted when the pull request that adds it is merged. It is the record
[ADR 0134](0134-a-project-has-one-home-and-every-client-attaches-to-it.md) left for later work.
The spec is [`docs/server-home.md`](../server-home.md). Nothing here changes code.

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
4. **SSH is the first transport.** The window tunnels to the home's local socket and proves its
   device key inside the tunnel. Listening on an address is opt-in, and a relay comes later.
5. **One window shows several homes** side by side. Homes never talk to each other.
6. **A server home runs its own chats in place** and never links to itself as a runner. A pool by
   itself never becomes a home.
7. **It starts locked after a reboot.** The secret stores and the device list are sealed, no chat
   starts, and it answers only *locked* and an unlock. A full device, a phone whose preset allows
   it, or the printed recovery code unlocks it. The code does nothing else. Unattended restart is
   opt-in and says what it gives up.
8. **Sign-ins are by device code**, shown on any client. The token is kept in the home.
9. **Browsers run headless.** What needs a screen waits for a client that has one.

## Decided in writing this, to be confirmed

- **D-10605-1. The home's link key and each unlocking device's wrapped copy of the seal's key stay
  outside the seal.** With all of it sealed, a locked home could not tell who is unlocking it.
- **D-10605-2. The daemon's own restart, crash or update does not lock the home**, wherever its chats
  are kept through it. Otherwise each update would need an unlock while chats run.
- **D-10605-3. A backup of a server home carries its device list and link key, sealed.** ADR 0136 §8
  says a restore keeps no phone record. That stays true of a desktop. A server is replaced more
  often, and pairing every device again would come at the worst moment.
- **D-10605-4. In a container, an update is a reboot.** No service manager outlives the container to
  hold the chats' terminals.
- **D-10605-5. An account already used as a native SSH pool stops being one before it is a home.**
  ADR 0068 §1 allows one host for each user on a device.

## Consequences

- What the window decides and reads moves into the home first (#10617 to #10634, and #2226). The
  desktop gains from each: the window can close and the chats go on (#10607).
- A window on another machine needs rights of its own in the protocol, wider than a phone's and
  apart from the local window's (#10631).
- Until the relay, a phone reaches a server home only over a private network, with listening on.
- After a reboot nothing runs until the person unlocks it. That is the price of a server whose disk
  alone opens no secret.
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
- **Trusting the SSH sign-in alone.** Anyone with a server account's key would be the person, and a
  removed device could come back.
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
| ADR 0136 §8 | a server home's backup carries the phone records and the link key, sealed |
