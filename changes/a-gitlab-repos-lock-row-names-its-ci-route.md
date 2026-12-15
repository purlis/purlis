### Added

- **A GitLab repo's lock row names its CI route.** Settings › Project › Repo locks now reads,
  as your sign-in, whether the project runs pipelines, which of its own CI/CD variables are not
  protected (by key and environment, never a value), and which of its own and its groups'
  runners take jobs from any branch. Each is a gap like any other: a pipeline on a branch a chat
  pushes reaches it, so the repo reads not locked until you protect it or accept it. So are a
  job token that may push to the repo, a group whose variables purlis does not read, and a
  protected branch rule that a branch a chat makes can match, since such a branch gets the
  protected variables and runners. A runner whose details GitLab does not show you reads as
  unread, never as protected. The row also says when a project's protection rules name roles
  only, as on GitLab Free, where every Maintainer gets past them, that a pipeline's job token
  acts as you, and that the instance's variables and runners are not read. A GitHub repo's row
  says that its CI route is not read (#7214).
