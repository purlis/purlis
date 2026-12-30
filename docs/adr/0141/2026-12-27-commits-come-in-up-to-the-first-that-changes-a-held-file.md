# Incoming commits come in up to the first that changes a held file

**Amends [ADR 0141](../0141-a-save-holds-back-what-looks-like-a-secret-and-saves-the-rest.md),
item 7.** That item says that where an incoming commit changes a held file, "other incoming commits
come in". git takes a branch's history in order, so that is narrower than it reads:

- Every incoming commit before the first one that changes a held file comes in, by a save, by
  `purlis save --pull` and by the regular fetch alike.
- That commit and every commit after it wait, also those that change no held file. purlis does not
  bring them in another way.
- While they wait, saves still commit here, and nothing can be pushed. The project is blocked, shown
  red, and its reason names the held file. Once the file is settled, the next save brings the rest
  in and pushes.
