# Amended 2026-12-25 (the Linux wrap of 2026-10-16): `openat2` is made by the wrap, and its rules are indexed

*For #10408 and #10414. The author's decision, for the person to rule on in the pull request. No rule
changes: what a chat may read, write and reach is what it was.*

## `openat2` is judged and made like any other open

The wrap answered `openat2` as a kernel without it, since a filter cannot read its flags, which are in
the program's memory. glibc 2.43 has a function for the call, and GNU tar as Ubuntu 26.04 ships it opens
each folder it unpacks into with it and falls back to nothing, so no archive could be unpacked in a
sandboxed chat on the runner image.

- **The supervisor reads the call once, judges it and makes it**, as it does an `openat`. The kernel
  never goes on with it: a chat could change the flags after they were looked at, and its own Landlock
  layer lets it read files.
- **What the call asks of the walk is kept** (`RESOLVE_BENEATH`, `RESOLVE_IN_ROOT`,
  `RESOLVE_NO_SYMLINKS`, `RESOLVE_NO_MAGICLINKS`, `RESOLVE_NO_XDEV`), so a program that unpacks what it
  does not trust is as safe as outside. A walk held below its start goes back up only through the folders
  it came down, 128 at most, so a chat's deep tree never uses up the supervisor's descriptors; past
  that it is answered `ENAMETOOLONG`. *(Fewer where the supervisor has few descriptors, and `/proc` and
  path-only opens answer closer to the kernel: amended 2026-12-25, a Linux chat schedules only what is
  inside its sandbox.)* `RESOLVE_CACHED` is answered `EAGAIN`, which programs take by asking again without it.
- **A path-only open (`O_PATH`) made this way gives a descriptor open for reading**, and is judged as a
  read. The kernel hands no path-only descriptor from one process to another. So one of a folder the
  chat may not read is refused, where a path-only `openat` of it, which the kernel makes, is not.
- **What stays as it was**: a path-only `openat2` of a link itself, a socket, a pipe or a device is
  still answered `ENOSYS`; and io_uring is still refused.

## The rules are indexed

Each write ran every pattern of the profile, about 1,860 with the toolchains preset. The profile is now
laid out as it is read (`purlis_linux_sandbox::profile::index`): by operation; by run of neighbouring
rules that decide the same way, read from the last; and by the text each pattern must begin with. A
pattern is passed over only where the path does not begin with that text, which is read from the regular
expression parser's own form of the pattern, never from its letters. Any form but `^` followed by plain
letters is always tried.

No answer is kept from one call to the next, so there is none to go stale.

The plain reading, each rule in turn, stays in the code for the tests, which hold the two to the same
answers on a share of the paths each harness's profile is about, at both levels, on patterns written to
mislead the index, and on rules in random order. A test run by hand tries every later-code name in every
folder a chat writes.
