### Fixed

- **An ended task chat's claim no longer keeps its branch folder.** A chat the window started
  in the session host was known to the host by no id, so purlis took any claim of a chat no
  longer open to be maybe that chat's, and prune, a task's tidy and the Repos view's sweep kept
  every such folder. The window now tells the host which chat each one is. A folder is kept
  where a chat the window holds claims it or stands in it: one running, one hibernated, one
  ended with its runner and one still coming back alike. A program purlis cannot name still
  keeps it, as does any claim while the window has not yet put its chats back (#8926).
