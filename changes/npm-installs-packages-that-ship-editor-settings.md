### Fixed

- **A sandboxed chat on Linux, a runner's included, installs npm packages that ship a `.vscode`
  folder.** The chat's sandbox refused that name in npm's cache and in `node_modules`, so npm warned
  and left those files out of the package. Such names are now written in a `node_modules` folder and
  in the project's own npm cache. They are still refused everywhere else in your project and its
  branch folders, and nothing is moved between the two. The Inbox names a link in your project that
  leads into a `node_modules` (#10344).
