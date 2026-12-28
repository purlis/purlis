# Amended 2026-12-27: an older runner is removed by hand from its pool's page

*Asked for in #10184. The details below were decided in implementation, to be confirmed.* It adds to
the amendments of 2026-11-02 and
[2026-11-07](2026-11-07-a-draining-runner-that-cannot-be-asked-is-kept-unchecked.md): a person can
remove any draining runner, not only one held or kept.

1. **Any state, one press.** Settings › Pools lists each draining runner with how it stands, and
   Remove… is offered on every one but one Docker does not say runs or not: a chat may run there,
   so it stays until Docker says. It removes the container and the home volume, through the same
   drain a look runs, so sign-ins are carried first as
   [ADR 0095](../0095/2026-12-25-a-change-of-image-drains-an-idle-runner-at-once.md) has it.
2. **It stays while anything on it was not named.** A chat that runs there, a sign-in under way on
   the pool, work still owed a fetch, or work no fetch brings that the ask did not list, each refuse
   it and say so. One that runs and does not answer is refused too: stopped in Docker, it can be
   removed as unchecked.
3. **One that does not run is not woken.** The ask says it goes unchecked. One that stopped after
   the list was read is refused, and asked again with those words.
4. **Conversations are asked of twice**, as ruled 2026-11-02. The home is read first. One that holds
   a conversation holds the runner, and nothing is removed until the person answers a second ask.
   One that can't be read is asked of again too, saying why, since it may hold some. A runner that
   also holds work no fetch brings is not held: Bring back removes a held runner and names no such
   work, so with the second ask put away the runner stays as it was, its work still listed.
5. **Only from the window.** No chat, CLI or phone can call it, as for a held runner's removal.
