### Fixed

- Chats that start together on a runner without the project no longer each send all of its code,
  splitting the link until every one of them runs out of time. One chat sends it, the others say
  they are waiting for it and how far it has got, and then each sends only its difference. The
  pool's Longest code send holds for the send itself, not for the wait. If the shared send runs
  out of that time, the next chat goes on from where it stopped. Where it cannot, as with the send
  of a branch, the chats waiting for it stop too, and offer the same raise (#10411).
- A chat on another branch than the one a runner was first sent no longer sends every file again:
  it sends only the files that differ (#10411).
