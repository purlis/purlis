### Changed

- **A chat on a GitLab project can write a comment or a description with a few quick actions.**
  The forge route used to refuse any text with a line GitLab reads as a quick action. It now
  carries those that only change the item they are written on: `/label` and `/unlabel` with labels
  by name (`~bug`, `~"needs review"`), `/assign_reviewer` (or `/reviewer`) with `@username`s, and
  `/estimate` with a duration (`1d 4h`). Every other quick action still refuses the whole text,
  `/milestone` included, because the text cannot say whether a milestone's name is the project's
  or a group's. A label by id or of another project, and a label a bot merges on, are refused. A
  line inside a closed ```` ``` ```` block is not read as a quick action, as GitLab does not read
  it as one.
