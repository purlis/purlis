### Fixed

- **A sandboxed chat on Linux, a runner's included, installs npm packages that ship a `.vscode`
  folder.** The chat's sandbox refused that name in npm's cache and in `node_modules`, so npm warned
  and left those files out of the package. Such names are now written in a `node_modules` folder and
  in the project's own npm cache. They are still refused everywhere else in your project and its
  branch folders, and nothing is moved between the two. The Inbox names a link in your project that
  leads into a `node_modules` (#10344).

### Security

- **A tool run that holds a secret no longer trusts a git hook that links to a script a chat may
  write**, such as `.git/hooks/pre-commit` linked to `scripts/pre-commit`. The chat could have changed
  what runs beside the secret. The same goes for a hooks folder or a git config that is such a link.
  The refusal names the hook and what it links to: put a copy of the script in place of the link, or
  run the tool in your own terminal (#10344).
