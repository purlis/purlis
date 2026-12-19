# Amended 2026-12-16: a persona's tool may keep a standing Allow on a pool

**Built by #3409**, on the person's ruling of 2026-12-16: a persona's declared tool may get a
standing Allow on the person's own pool, one opt-in for each pool and tool, bound like a pool
login and revocable in Settings. It replaces one sentence of the amendment of 2026-10-26 on a
runner chat's tool (item 3): a run of a tool on a runner no longer always asks. Every other part
of that amendment stands.

1. **The Ask offers three answers.** **Allow this run** acts on one press, as before. **Always
   allow <tool> on pool <pool> for <persona>** is under **Other scopes…**, and asks once more,
   showing the tool's declared line whole and saying who it covers, what makes purlis ask again and where to remove it. **Keep off** refuses
   the run. A run that waited while the person was away is asked about even under a standing
   Allow.
2. **What it is for.** One persona's one tool on one pool, in this project on this machine, and it
   outlasts a restart. It is bound to what a pool login's opt-in is bound to (the pool's
   definition and image, the runner and its link key, the engine, the *This is my own* mark) and
   to the tool's declaration and vault. When any of them changes the next run asks again, and the
   Ask says what changed. It is given per runner as bound: another runner of the pool asks once.
3. **A standing Allow takes away the Ask and nothing else.** At every run the runner must still be
   shown to be the person's own, the chat must run in its sandbox as the persona, the tool must be
   declared and allowed, and the persona must be able to use the vault. The pool is read again
   before a value goes.
4. **Where it is kept.** With the pool logins' opt-ins, in one sealed set,
   `sandbox-grants/pool-allows.json` in purlis's folder of this machine's config folder
   (`docs/plane-format.md`), which a sandboxed chat is denied reading and writing.
   The app alone seals an entry, and anchors the live list in the keyring: an entry whose seal
   does not hold, one edited, or one put back from a copy counts as none, and the person is asked.
   A chat cannot give, widen or read one. What the seal holds against on each system is what the
   format document says of the other sealed sets.
5. **The logins' opt-ins moved into the same set.** The unsealed `pool-login-optins.json` and its
   list of removals are deleted unread, so each login asks once more.
6. **Seen and taken back.** A run sent under a standing Allow is recorded in `secret.forwarded`
   with `standing_allow` before its values go, and sent nothing where that record cannot be
   written. It is listed on the chat's Network tab while the app runs. Settings ›
   Project › Sandbox › Network › **Allowed** lists each Allow and says where one no longer holds.
   **Remove** is audited; a run already under way finishes and the next one asks. **Keep off** on
   an Ask raised because something changed removes the Allow too. A login's row
   there says where it no longer holds, too.
7. **The amendment of 2026-11-19 to ADR 0068** (item 3) keeps a pool login's opt-in in
   `pool-login-optins.json`: that file is now the sealed set of item 4.
8. **Fixed labels.** This is not the "Always allow for this persona" that ADR 0124 §13 declined:
   it names one tool and one pool.
