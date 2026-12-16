### Added

- **A dispatch to a pool is answered in its ask, and the answer can be kept** (#9677). A chat's
  task that asks to run on a pool shows its task, persona, pool and where it works in the ask
  itself, with Approve, Approve and let this chat use that pool, Approve and let its persona in
  that workspace use that pool, and Refuse. A kept answer covers later dispatches to that pool
  without asking; any other pool still asks. The persona's grant is listed in Settings with the
  dispatch grants and Revoke takes it away. A locked policy, the grant to the persona a task is
  for, and chats nobody watches are decided as before.

### Fixed

- The ask for a local chat's dispatch to a pool no longer says it comes from a pool's runner
  (#9604).
