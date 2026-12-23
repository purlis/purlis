# Amended 2026-12-23: a native SSH host runs chats without a container

**Ruled by the person on 2026-12-23** (rulings 1, 2, 7 and 8 on #7180). **Built by #10266.** It adds
a third machine driver (`OnSshHost`) to the contract of #10264. Items 3 to 11 are *decided in
implementation, to be confirmed* (D-10266-1 to D-10266-9).

**Why.** A person with a Linux machine and an SSH sign-in to it should be able to run chats there
without Docker. Everything it needs was built one piece at a time: the install (§5, RR-14), the
host kept by systemd (RR-15), the pairing and the bridge (§2, §3). Nothing put them together.

1. **Machine and isolation are separate choices.** A machine reached over SSH can run chats
   natively whether or not it has Docker. This replaces ADR 0123 §9.
2. **Each chat runs in a transient systemd user unit of its own**, not as a child of the host's
   service.
3. **The unit is a scope, made with `systemd-run --user --scope`.** systemd-run registers itself as
   the scope and becomes the chat's program, so its terminal, process group, exit and environment
   are what they are without one. A transient *service* would be started by systemd, which would
   have to be handed the terminal. Only a host that a systemd user manager keeps does this. Where
   its `systemd-run` does not answer, or its systemd can't be reached, the chat is refused and
   never started inside the service. A scope's name carries its host's version, so removing a host
   stops what is left of its own chats, and of no other version's.
   *Decided in implementation, to be confirmed* (D-10266-1).
4. **The scopes are ordered before the host's unit** (`Before=`), so a machine that shuts down stops
   the host first and chats end as a quit (#6700). A chat outliving a host's restart is #10269's.
   *Decided in implementation, to be confirmed* (D-10266-2).
5. **The desktop sends the verified release and the machine downloads nothing.** The desktop has to
   hold the bytes to verify them. Sending them needs no curl and no way out to the internet there.
   *Decided in implementation, to be confirmed* (D-10266-3).
6. **One host serves every chat of the pool**, so a chat that ends leaves it, and the pool keeps one
   runner, called by the pool's name. *Decided in implementation, to be confirmed* (D-10266-4).
7. **An add that fails takes back only what it placed.** The host's service is removed only where
   this add placed it. One refused earlier, because the machine is another desktop's say, touches no
   service. Where the machine kept a service of that version before this add, that one may be
   serving chats: it is left, and the refusal says so and what removes it. The pairing stays in
   each case, and the same desktop can add the machine again.
   *Decided in implementation, to be confirmed* (D-10266-5).
8. **Linux only so far.** A Mac is refused as it is added: it has neither systemd nor the Linux
   sandbox. *Decided in implementation, to be confirmed* (D-10266-6).
9. **An account that can't linger is refused.** Without linger systemd ends the host and every chat
   when the last sign-in goes, and here the link is a sign-in. The add says what an administrator
   runs. *Decided in implementation, to be confirmed* (D-10266-7).
10. **A kernel without the sandbox's Landlock is refused as it is added**, read there by the purlis
    just installed, instead of each chat being refused later. *Decided in implementation, to be
    confirmed* (D-10266-8).
11. **A native host may be paired again, as itself.** A runner is paired once and then thrown away
    (amended 2026-10-17). This home is the person's account on a machine they keep, and a failed
    add or a removed pool leaves its device id and link key there. So `purlis bridge --pair
    --or-again` keeps both: it answers the desktop the machine is paired with, takes a new one only
    where it has no peer, and refuses while another desktop is its peer. Who may ask is whoever can
    sign in to that account, who could delete those files anyway. Docker and cluster runners are
    still paired once. *Decided in implementation, to be confirmed* (D-10266-9).

**Not in this slice:** network rules and credentials on the host (#10267), the sandbox's policy and
its notices there (#10268), updates and re-attaching (#10269), and a container per chat (#10271).
