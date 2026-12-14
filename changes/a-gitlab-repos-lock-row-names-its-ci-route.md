### Added

- **A GitLab repo's lock row names its CI route.** Settings › Project › Repo locks now reads,
  as your sign-in, whether the project runs pipelines, which of its own CI/CD variables are not
  protected (by key and environment, never a value), and which of its own and its groups'
  runners take jobs from any branch. Each is a gap like any other: a pipeline on a branch a chat
  pushes reaches it, so the repo reads not locked until you protect it or accept it. A runner
  whose details GitLab does not show you reads as unread, never as protected. The row also says
  when a project's protection rules name roles only, as on GitLab Free, where every Maintainer
  gets past them, and that a pipeline's job token acts as you and that group and instance
  variables are not read (#7214).
