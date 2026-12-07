### Security

- On GitHub, a merge of the default branch into an integration branch is pushed without asking you
  only when the rulesets protecting that branch name it exactly. A ruleset that reaches it through
  a wider pattern, such as `release/*` or all branches, no longer counts, and the push is held for
  you (#8735).
