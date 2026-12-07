### Fixed

- **`gh issue list --milestone` works for a milestone whose title has a `·` or a dash, or is in
  a script other than Latin.** The forge route read only plain ASCII in an issue search, so the
  search `gh` sends was refused as another repo's (#8084). A quoted value may now hold a letter
  or digit of any script and a title's dot and dashes. A space, a quote or an invisible character
  beyond ASCII is still refused.
