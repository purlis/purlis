### Fixed

- **A held merge whose request conflicts with its base is put away when you press it.** The
  forge refuses to merge or queue such a request, so instead of offering Merge or Enqueue
  again, purlis says that its branch must take the base first, removes the ask, and tells the
  chat to merge the base in, push, and ask again at the new head. Nothing is merged or queued.
  A merge the forge was left set to make later keeps its warning to cancel that auto-merge,
  and a closed request is never said to conflict.
- **A merge held only because this machine hasn't accepted the project's policy says so** on
  its ask, and points to Settings › Project › Policy, where Accept stops holding them. Once
  you accept it, the ask no longer says so.
