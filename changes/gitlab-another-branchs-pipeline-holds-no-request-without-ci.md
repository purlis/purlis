### Fixed

- **A GitLab save that merges its own request no longer waits for a pipeline that cannot run.**
  purlis waited when the project showed a pipeline on another branch, even where neither the
  request's branch nor its target holds the project's pipeline file, so GitLab would never run
  one. It now waits only when one of them holds the file, the file is kept elsewhere, or Auto
  DevOps is on.
