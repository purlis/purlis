# Amended 2026-12-16: a declared tool may run plain, and a run may take part of its values

*For #6883 (ruled as Q303 on 2026-11-16; built on `main` by the operator's ruling of 2026-12-16)
and #6963. Amends section 1's persona tools (D-PE-ruling-2) and the amendment of 2026-10-14 on a
tool that receives several values (T-1).*

## A plain tool

A tool may say `plain = true`. A call of it by its own name in a chat then runs the program as
itself, in the chat's sandbox: no vault is read, the keyring is not touched, no value is handed
and the app is not asked. The shim says so in one line on stderr. Only `purlis secret exec`
naming the tool hands it its values, brokered and judged as before, with its `args` and the
built-in refusals. A tool that doesn't say it behaves as before.

It narrows what a chat is handed and widens nothing: the program run by its own name is one the
chat could run by its path already. The line an Allow is bound to names it, so a change either
way asks the person again. `plain` takes a boolean only. A browser login, a secret-fill line and
a forge's tool don't take it, since a forge command line is never run bare (#1349).

## Part of a tool's values

T-1 held a brokered run to the declared set exactly. That stays the default. A value under
`values` may now say `optional = true`, and a run may leave out those and no other: the tool's
vault, every value not marked, each with its declared variable, key and hand-over, each once, at
least one, and nothing else. A call that only reads takes the read token alone.

- A value that says where a credential goes, such as a server's address, stays required unless
  its author marks it, so a run is never handed the token without it.
- The line an Allow is bound to says which values are optional, so marking one asks again.
- Only what a run asks for is read. For a chat on a runner, only that is shown, read on the
  desktop and sent.
- A variable the tool declares is never taken from the chat's own environment, left out or not.
