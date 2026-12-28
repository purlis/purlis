### Changed

- **A chat keeps its project's policy while purlis's window is closed.** A chat that ran on with no
  window had every rule enforced, was taken for unattended, and could not see the other chats. The
  session host now answers these itself, from the policy you accepted and what it knows of its
  chats. A chat reported as unattended while the window was closed stays so when it opens again.
  Where the policy cannot be checked, every rule is still enforced, and the refusal says that is
  why (#10617).
