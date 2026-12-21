### Fixed

- **A chat hears your answer to its Ask without you typing it in.** When you answered a chat's
  request for a browser (or a site, a login, a host) in Asks or its Notice, a chat that was
  waiting for you never learned of it, so you had to type "allowed" yourself. purlis now starts
  that chat's next turn with your answer, as it does for a task's report, and a chat at work is
  told when its turn ends. Allow tells it to go on. Keep off or Keep blocked tells it not to
  retry, and still refuses it (#10092).
