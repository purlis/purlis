# Amended 2026-12-26: the per-chat SSH agent is for hosts that are not forges

Amends [ADR 0067](../0067-a-chat-runs-in-a-sandbox-charter-compiles-for-its-harness.md) as
[amended on 2026-11-16](2026-11-16-the-persons-own-credentials-are-a-denial-class.md), whose
point on SSH agents says a per-chat agent is owed to #1350.

**The maintainer keeps #1350, for SSH hosts that are not forges only.** purlis reaches a forge
over HTTPS and holds no SSH key for a chat there
([ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md)). So pushing to a forge
over SSH is no longer something the agent has to serve, and the agent must not become a way around
the forge route.

**What stays as the 2026-11-16 amendment has it:** the agent is not built yet; when it is, it is
allowed by exactly its path and no other socket is; and the person's own agent stays unreachable
unless the person grants it.
