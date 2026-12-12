### Fixed

- **A GitLab save that merges its own request no longer waits for a pipeline that cannot run.**
  purlis waited when the project showed a pipeline on another branch, even where neither the
  request's branch nor its target holds the project's pipeline file, so GitLab would never run
  one. It now skips the wait only when GitLab says Auto DevOps is off and that the file is
  absent from both. It still waits whenever GitLab's answers cannot show that: the file is
  kept elsewhere, the project doesn't say, a read fails, or a policy ran the other pipeline.
