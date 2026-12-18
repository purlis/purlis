# Amendment: no vault value is read out of a browser session

Date: 2026-12-16. Amends [ADR 0067](../0067-a-chat-runs-in-a-sandbox-charter-compiles-for-its-harness.md).

## Decision

A `browser://` vault reference is refused when it is written, not only when it is read (#996).
The reference provider reads `op://` and `vault://`.

## Why

Secret fill and browser logins move a value one way: into a page purlis drives. Resolving
`browser://` would add a lane the other way, out of a session, which none of the fill rules
cover. Storing a reference that can never be read only moves the refusal to a later run.

## What follows

A `browser://` entry already in a file, from an earlier version or written by hand, is neither
removed nor rewritten. Reading it says why it is refused, and the vault's health counts it as an
unsupported reference.
