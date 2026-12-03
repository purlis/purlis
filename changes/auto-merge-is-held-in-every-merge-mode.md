### Security

- **Auto-merge is refused under `guards.merge` = `log` and `off` too, not only under `enforce`.**
  GitHub's `enablePullRequestAutoMerge` and GitLab's merge when the pipeline succeeds
  (`merge_when_pipeline_succeeds` or `auto_merge` on the merge, or an accept that sets a merge
  strategy) are refused with the hold's reason, pinned or not: the forge checks a pin only when
  auto-merge is turned on, so it would merge a head pushed later. Turning auto-merge off is still
  carried. A GraphQL merge or enqueue now counts as pinned only with exactly one `input` argument
  whose top level names `expectedHeadOid` (GitLab: `sha`) once; a repeated `input`, another
  argument beside it, or a pin nested deeper falls back to the hold (#8766).
