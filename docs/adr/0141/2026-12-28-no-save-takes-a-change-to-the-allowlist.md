# No save takes a change to the allowlist, 2026-12-28

Amends
[ADR 0141](../0141-a-save-holds-back-what-looks-like-a-secret-and-saves-the-rest.md)
point 4, by the operator's ruling of 2026-12-28. Point 4 let a save take a change to the allowlist
from the person's own press, and the window's Save is one. A chat can edit the file, and a person
who presses Save has not said yes to that edit.

## Decided

1. **Every save, of the project and of a repo, holds back any change to the allowlist, the window's
   Save included**: an edit, a new file, a removal or a move, under the file's old name or its new
   one. It is named as held, the rest is saved, and the save counts as one that held a file back,
   not as a blocked one.
2. **From the window, only *Not a secret* and *Remove the entry* change it.** Each builds its change
   from the file as `HEAD` has it. Another edit of the file that is not committed is neither
   committed with it nor lost: it stays on disk, still held and named.
3. **A person who edits the file by hand commits it from their own terminal**, as point 4 says
   already. The held file's message says so.
4. **A change that arrives in the remote's commits is not affected.** Someone committed it there.
5. **`purlis doctor --fix rename-plane` is not a save, and still commits the file's move to its new
   name**, with nothing in it changed. It refuses while any tracked file has a change, so it takes no
   edit with it.
