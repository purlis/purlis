### Changed

- **A chat's merge of a task's request waits for your press on a GitLab project with a merge
  train.** Where `guards.merge` lets merges through, such a merge is held when the project runs merge
  trains, and when GitLab doesn't say whether it does; the ask and the chat both name which. A
  GitLab Community Edition instance has no merge trains, so nothing changes there. A chat's merge of
  a request it pushed itself isn't held for this. This applies to every project as you upgrade
  (#10669).
