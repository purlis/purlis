# Amended 2026-12-26: no desktop build for Intel Macs or arm64 Linux

Amends [ADR 0042](../0042-charter-updates-itself-and-nothing-it-cannot-verify-reaches-it.md)'s
*What is published, and for whom*, which called the two missing builds a gap. Ruled by the
maintainer when closing #1367.

**purlis publishes no desktop build for Intel Macs or for arm64 Linux, for now, and that is a
decision.** [The supported platforms](../../platforms.md) are Apple silicon and x86_64 Linux, and
nothing waits on a release runner for either of the other two.

**What does not change.** The manifest keeps its two keys, `darwin-aarch64` and
`linux-x86_64-appimage`. The runner's binary and image are still published for arm64 Linux
([ADR 0078](../0078-a-runner-is-charterd-behind-a-connector-and-charters-own-keys-say-who-is-on-the-link.md)):
this is about the desktop app only.

**What would reopen it:** a request the maintainer accepts, in an issue of its own.
