### Fixed

- A long command whose `env -S` string comes before many more words is checked quickly. Before,
  it could take seconds (#9258).
