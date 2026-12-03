### Fixed

- **A policy acceptance the keychain did not keep at launch recovers on its own.** When the
  keychain was locked or refused purlis for a moment as it started, the project's acceptance
  could read as broken, so every chat ran in strict mode until you pressed Accept again. Now
  purlis tries again on later reads, waiting longer each time, and the acceptance holds again
  once the keychain answers. Until then the chats stay strict and the policy dialog says the
  keychain did not keep it. The app log now records what the keychain said (never a secret), and
  two reads at launch no longer write the same keychain item at once.
