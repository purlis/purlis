### Fixed

- **A chat with many repos starts in about the time of one forge read.** Starting a chat's forge
  route read every confirmed repo one after another, about 4.5 seconds each on a far GitLab host,
  so a project with 20 repos took about 90 seconds to start. It now reads up to eight at once,
  reads each account's token once, and reads the project's protected branches once. Each repo is
  still read fresh at every start (#8407).
