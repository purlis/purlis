# Amended 2026-12-23: machine and isolation are separate choices

**Ruled by the person on 2026-12-23** (ruling 1 on #7180). **Built by #10266.** It replaces §9.

§9 said that where the machine has Docker, Docker on another machine replaces a native SSH runner,
and kept the native one for machines without Docker. The person now chooses how chats run on a
machine: in Docker's containers, or natively with no container. Neither depends on the other being
missing. Both are still reached through this record's SSH route and host-key pin, in one SSH module.
The native kind is described in ADR 0078, as amended 2026-12-23.
