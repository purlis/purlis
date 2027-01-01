# Amended for #10756, a runner says how full its disk is, 2026-12-31

Protocol 1.142 lets a window ask a runner's host how full its disk is and what holds it, while there
is still room. **Decided in implementation**, for D-DISK-13 and D-DISK-14 of
[`docs/disk.md`](../../disk.md).

1. **`disk_held` is asked where code may be moved**, and answers `free` and `size` in bytes and
   `holders` as `no_room` names them. Each is left out where it is not known. It answers at once,
   whatever the host is still measuring.
2. **`measure: true` lets the host measure what holds the disk**, in the background and at most once
   in ten minutes, however often it is asked. Without it nothing is measured, and the
   holders are those measured last: what the look for a running task asks, every half minute.
3. **`build_outputs` is a new kind of holder**, said only here. `branch_folders` keeps its meaning of
   1.140, with the build outputs in it, so an older window reads the same number as before. One
   measurement gives both, so the window can take one from the other.

A host before 1.142 does not know the command, so the window says that part was not read. A window
before 1.142 never asks.
