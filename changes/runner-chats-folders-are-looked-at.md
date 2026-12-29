### Security

- **The check for files that can run later now covers chats on runners and SSH hosts.** When a
  sandboxed chat's turn ends, purlis looks for files and links in its folders that a tool or an
  editor may run later. The machine that runs the chat now takes that look, and the Inbox names what
  appeared and on which pool, as it does for a chat on your desktop. What is found while the link is
  down is told once your project's chats are linked there again, and a check that could not be
  completed says so. A runner or SSH host needs this version of purlis for it (#10542).
