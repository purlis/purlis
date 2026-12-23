# Amended 2026-12-23: the hook binary's variable is purlis before 1.0

**Found in every chat on a busy machine** (#10297): Claude Code's warning about a slow hook quotes
the hook's command, so people read `"${CHARTER_HOOK_BINARY}" hook userpromptsubmit`. D-RN8-1 kept
that name in the bundled plugin until 1.0. It is renamed now:

1. **The bundled `hooks.json`, the opencode shim and the harness environment name
   `PURLIS_HOOK_BINARY`.** The plugin and the binary that sets the variable ship in one bundle, so
   no build reads a name the other does not write.
2. **A chat is still handed `CHARTER_HOOK_BINARY` with the same value**, as every product variable
   is (V93k). A chat that loaded the plugin before an update keeps the hooks it loaded, and they
   read the old name. It ends with the rest of the window's old names.
3. **D-RN7-11 stands.** The hook commands in a project's own settings stay `charter …` until 1.0:
   teammates on older builds share that file.
4. **Codex asks once more to trust purlis's hooks.** The same change gives every hook that is not
   a guard 15 seconds, and Codex's trust covers a hook's timeout. A sandboxed chat trusts them
   automatically; any other Codex chat runs them once the person has answered Codex's review.
5. **The runner contract rises to `runner-2`**, as every change to the plugin raises it (ADR
   0078): a runner an update kept would otherwise go on with the old hooks.
