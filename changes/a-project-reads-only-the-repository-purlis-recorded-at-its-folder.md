### Security

- **A project's committed policy is read only from the repository purlis recorded at its folder.**
  purlis records the repository at a project's folder, or that there is none, when it first
  opens the project. A repository there that is not the one recorded, such as one made inside a
  project nested in another or in a project that is no repository, no longer decides the
  project's policy: the project runs as strict, with a notice. A chat may have made it, so look
  at the folder first; if you made or removed that repository yourself, for example with git
  init, press Record this repository in the notice. A repository in a folder between a nested
  project and the repository it is in is read the same way.
