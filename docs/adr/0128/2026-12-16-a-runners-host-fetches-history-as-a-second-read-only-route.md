# Amended 2026-12-16: a runner's host fetches history, as a second, read-only route

*Built by G3b (#9364) of the code-to-runners effort (#9337), under its decisions D4 to D6 and
D14.*

D3g says of the forge route:

> so the only route to a forge is the one this section describes

It is the only route **of a chat**, as it stood. A runner's **host** has a second one: the fetch
of a clone's history into its quarantine (ADR 0078 as amended today).

1. **Read only.** It fetches commits by their exact ids over `https`, and pushes nothing. It
   follows no redirect.
2. **No chat's.** The host runs it for the desktop's window. No chat asks for it, reaches the
   quarantine, or is given anything it used.
3. **The address is the confirmed repository's** (this record's D4), and is
   selected, never read, from a clone's remote URL. A host the project pins is not fetched
   from.
4. **No credential.** A repository is fetched from only where it is known to be public.

D3i is unchanged: it says what a chat's requests get, and this fetch is not a chat's request.
