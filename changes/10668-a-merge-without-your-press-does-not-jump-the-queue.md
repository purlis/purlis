### Changed

- **A merge that goes without your press can't jump the merge queue, or delete another chat's
  branch.** Where `guards.merge` lets merges through, an enqueue that sets `jump`, or a GitLab
  merge that sets `skip_merge_train`, is refused, on the chat's own request too. So is a merge of a
  task's request that asks GitLab to delete the source branch; a chat may still ask that for a
  branch it pushed itself. Nobody is asked, and the chat is told to send the merge again without it.
  This applies to every project as you upgrade (#10668).
