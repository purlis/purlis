# Amended 2026-12-19: named tools refuse names that are one in case, and say a known name

*For #9986. Hardens the amendment of the same day on several named tools for one program
(#6966). Both cases come from the person's own declarations.*

## Two names that differ only in case are refused

`Curl` and `curl` are two keys in TOML and two tools, but their shims are one file on a volume
that ignores case, the default on macOS. The tool written last would replace the other's shim, so
the line the person allowed would not be the program that ran. Two tool names of one persona that
fold to one name, in ASCII case, are both left out when the line is read, each with a sentence
naming the other, so neither depends on the order they are written in. A name already left out
for a fault of its own writes no shim, so the other is read as usual. So does a secret-fill
line, which is never armed: it folds with no name, and a tool beside it in another case stays. A
browser login does write a shim, which says how to ask for it, so it folds like a program's.
Always on the secret-fill notice never writes a name the persona has in any case: it takes the
next free one, `token-2` beside `Token`.

## A name purlis knows says so beside its Allow

`git = { program = "curl", … }` puts a shim named `git` first on the chat's `PATH`, so every
later `git` in that chat runs curl with the tool's values. Its line already says
`git (runs curl)`, and the person declared it on purpose, so it is not refused. Where a tool sets
`program` to another program and its name is one purlis itself knows by that exact name (one on
the general-purpose list of T-4, one no Run grant is offered for, such as git, npm, npx and cargo,
or a forge's), one more sentence is said beside its line, after any T-4 sentence: that name, in
the persona's chats, runs its program instead. Like T-4's, the sentence is not part of the line
or its digest, so an Allow made before it stands. It goes by the exact name only, never a form of
it, so `logs-make` is not `make`. A name purlis does not know gets no sentence, and its line
still says what it runs.

Both sentences are said wherever the line is shown for an Allow: on the desktop's Notice and
Granted rows, and also on a pool tool's Ask (after what Allow does, and in its Always allow's
confirmation) and on its standing Allow's Granted row. There they go by the tool's names alone,
since the program it finds is the runner's, not this machine's.
