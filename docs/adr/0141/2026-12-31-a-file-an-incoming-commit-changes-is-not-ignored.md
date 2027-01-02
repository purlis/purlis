# A file an incoming commit changes is not ignored, 2026-12-31

Amends [ADR 0141](../0141-a-save-holds-back-what-looks-like-a-secret-and-saves-the-rest.md), for #10580. Ignore lets a person
leave a new large file out of every save. git brings no commit in over a file it ignores, so
ignoring one that an incoming commit changes too left that commit and every push waiting, with
nothing held back to settle and no red.

- **Ignore is refused while a commit already fetched, and not brought in, changes the file.** It is
  asked of what is fetched, never of the network, and before anything is written. The person moves
  or renames the file, and the commit comes in.
- **Held files are named as what commits wait for only where a commit changes them, or changes a
  file that waits with them**: a memory's index, or the old name of a file that was moved. Before
  this, a change to one index named every held file.
- **Update is not offered while every push waits on a held file**, in any mode: it could only refuse.
