### Fixed

- **A wrapper with many options no longer stalls the guards.** A command whose wrapper carries
  many options, with or without a substitution in each, could take the guards minutes to read,
  because each option re-read everything around it. Now they read it in time proportional to its
  length. Every verdict is unchanged (#9240).
