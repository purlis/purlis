### Changed

- **Finishing a step purlis left part-way holds files back as a save does.** A file that holds what
  looks like a secret stays on your disk and out of the commit, and the rest is recovered. If
  finishing the step would write over such a file, purlis names it and moves nothing (#10573).
