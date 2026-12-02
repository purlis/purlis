### Fixed

- **A persona's tool that is not armed says which condition is missing.** Before, `secret exec`
  listed all three conditions (the persona's Allow, policy, and where the program is found), so
  you could not tell which one was missing. Now it names only the failing condition and how to
  fix it. If the persona's hosts and tools were never allowed, it says that this Allow is a
  separate press from a vault's Allow and names the row in Asks. If the program is missing, it
  lists the folders purlis searched. If the program is in a folder a chat may write, it gives the
  path. If every condition now holds, it says the chat started too early and needs a restart.
- **Allowing a vault no longer says its tools run when they don't.** Allowing a vault does not
  arm the persona's tools that use it. Before, the chat was told those tools now run. Now, when
  a tool is still waiting, the Notice and the chat both name it, and say it needs the persona's
  hosts-and-tools Allow in Asks and then a restart of the chat.
