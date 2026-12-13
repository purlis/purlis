# Amended 2026-12-10: a pool's code settings are the person's alone

*Built by C1 (#9342) of the code-to-runners effort (#9337), under its decision D3 and design §5
(P1).* Section 5's third class reads:

> 3. **Human powers are unreachable from a chat.** The credentials behind the terminal,
>    fleet-MCP and approval client scopes are unreadable inside the sandbox.

and the class has held, beside them, what the person keeps about the runners this machine uses:
`runners.json` ("The runners this desktop pinned (ADR 0078 §8, #2525): denied to chats") and,
since #7866, `pools-not-warmed.json` ("Which of those pools warm as a project opens (#7866):
denied as they are"). This amendment adds one more file to the paths that class always denies:

- **`<config>/pool-code.json`, each pool's code settings**, how its code goes to its runners,
  is denied to every chat, reading and writing, under every spelling of the config home, as
  `pools-not-warmed.json` is (`sandbox.rs`, beside `NOT_WARMED_FILE`). The config home's folder
  is denied writing already, so no chat replaces the file by a rename either. The file is
  written `0600` and read only as this user's alone.

*Why:* a pool's code settings decide what leaves this machine for a runner, and from where.
Only the person sets them, from the window or `purlis pool code` (D3); a chat that could write
them could widen what is sent, and one that could read them would learn which forge tokens a
pool may use, once that key ships. There is no chat proposal of a code setting, so the
2026-11-01 amendment ("A chat proposes a limit this one way", PC-1, the person's ruling) is
unchanged: it covers a pool's limits, and a code setting is not one.

*As built (C1):* the denial is `purlis_core::sandbox`'s, `Class::HumanPowers`,
`Access::ReadWrite`, on `crate::poolcode::FILE` in each folder `machine::dirs_spelled` names;
`sandbox::tests::a_chat_can_neither_read_write_nor_replace_the_pool_code_file` holds it. The file
shipped with no key, and each key arrives with its behaviour: the first, `codeTries`, with #9346.
Its row in `docs/plane-format.md` gives its tier: Machine, device-bound.
