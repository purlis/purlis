### Changed

- **A chat can retry a GitLab job or pipeline on its own branch, and only there.** A job's retry
  (`glab ci retry`), which was refused, and a pipeline's retry, which was carried on any branch,
  are now carried only when GitLab says the job or pipeline ran on a branch the chat pushed, or
  one you pushed for it from its own branch folder, and at the commit the chat owns there now. The
  default branch, a protected branch, another chat's, an earlier commit of the chat's own branch, a
  tag, a merge request's ref, and a job of another project are refused, and the refusal says
  which. Pipeline triggers and new pipelines are still refused.

### Added

- **A self-managed GitLab's job logs and artifacts can be fetched from its own storage host.** Name
  the instance's one CI storage host in your project's settings,
  `[gitlab_ci_storage]` `"git.example.org" = "objects.example.org"`, and a chat's read of a job log
  or an artifact that GitLab redirects there is followed, as gitlab.com's bucket is. Nothing is
  followed without the setting, a host named for one instance is not used for another, only reads
  are followed, and a newly named host waits for your Accept in the window.
