### Security

- **A GitLab branch vouches for the pipeline file only where its groups' rules keep it too.**
  The pipeline-file hold now reads the protected branch rules of the project's group and of
  each group above it, beside the project's own. A branch whose group rule lets a named user, a
  group or a deploy key push or merge no longer vouches. Where purlis cannot read a group's
  rules, no branch of the project vouches (#10188). So on GitLab Free or Community Edition, which
  shows no group rules, a group project's branches no longer vouch for pipeline files at all, and
  neither do a subgroup project's while its group's list is unread (#10209).
- **A chat's push to a GitLab group project also asks GitLab about the branch itself.** Before
  purlis lets a chat push to a branch that no rule it can read covers, it asks GitLab about that
  branch, and an existing branch that GitLab says is protected is refused. GitLab keeps
  group-level protected branches on top-level groups only, and reading them needs a high role in
  the group. So in most subgroup projects, and with a sign-in below that role, a chat still
  can't make a new branch: purlis refuses the name rather than let it through (#10188).
