# Amended 2026-12-19: several named tools may run one program

*For #6966, option (b) of #6658. Amends section 1's persona tools (D-PE-ruling-1 and
D-PE-ruling-2), the amendment of 2026-10-14 on a general-purpose program as a tool (T-4) and
that on a tool refused by the program it runs (T-6). The design is the steward's, under the
operator's ruling that it be decided idiomatically.*

## A tool's key is its name

A persona's tools were keyed by the program's name, so a persona had one `curl`. A read token
and a write token then sat on one tool and one Allow, and every read was handed the write token
too, or had to name it.

A tool may now say `program = "<program>"`. Its key is then its name, and `program` the program
it runs:

```toml
[sandbox.personas.steward]
tools = {
    sentry-read = { program = "curl", vault = "sentry", key = "intake-read-token", as = "SENTRY_TOKEN env" },
    sentry-write = { program = "curl", vault = "sentry", key = "intake-triage-token", as = "SENTRY_TOKEN env" } }
```

Without `program` the name is the program, so every line written before means what it did and
keeps its Allow. A `program` equal to the name is the same line.

## Each name stands alone

- **Its own line in the persona's Allow, and its own standing Allow on a pool.** Its line says
  the program: `sentry-read (runs curl) with intake-read-token from vault sentry as
  SENTRY_TOKEN env`. The persona's Allow is bound to each line whole, so adding, renaming or
  re-pointing a name asks the person again. That Allow still covers the persona's hosts and
  tools together: a person cannot allow one name and leave another waiting on the desktop.
  Settings › Sandbox, the Notice and the Allowed list show the name with `(runs <program>)`.
- **Its own caution** (T-4), judged by the program, and by the name too: a name is no way out
  of the sentence.
- **Its own values.** A chat runs it by its name, through a shim of that name, with that tool's
  vault and values alone (T-1, as amended for #6963). A run of `sentry-read` asking for the
  write token is refused with `sentry-read`'s line.
- **Never another name's credential.** Two names for one program never name the same key of one
  vault: both are left out, each with a sentence naming the other, so neither depends on the
  order they are written in. The program is compared in any case as written, and again as the
  file found as the chat starts, so a link or another spelling of one program is the same
  program. A shim names the program by its absolute path, so a run that names it so is the one
  tool of that program whose values it asks for, and where several would take it, none runs.
- **Never another name's standing Allow on a pool** (#3409). It is keyed by the tool's name and
  bound to the digest of its whole line, which holds the name and the program. A line renamed
  into another's place, or pointed at another program, asks again.

## The program is judged as a name is

The program is the one T-6 judges: a plain name, never a shell, an interpreter or another
program that runs what it is told, found on the app's search path outside every folder a chat
writes and judged as its links resolve. It starts under its own name, never the tool's, so a
program that does what its name says (#1977) does what the program's name says. `gh` and `glab`
are never named by `program`, and never the name of a tool that sets `program`: a forge's tool
keeps the forge's name and program, since its host, token and guard go by it. On a runner, a
named tool whose program is not in the image says the program is wanted, and its shim never
looks for the tool's name on `PATH`. A browser login, a secret-fill line, a `mint` line and a line with `host` run no
program of their own choosing and take none.

## What a program's bare name means

A chat's `purlis secret exec … -- curl` names the program and not a tool. Where no tool is named
`curl` it runs nothing and says which names run it. A Run grant (ADR 0112) is never offered for a
program a named tool runs, and a named tool's `args` hold over any grant for its program, as they
do for a tool named as its program.
