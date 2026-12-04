### Fixed

- **An ended task chat's claim no longer keeps its branch folder.** A chat the window started
  in the session host was known to the host by no id, so purlis took any claim of a chat no
  longer open to be maybe that chat's, and prune, a task's tidy and the Repos view's sweep kept
  every such folder. The window now tells the host which chat each one is, so only a folder an
  open chat claims or stands in is kept, and a program purlis cannot name still keeps it (#8926).
