# Amended 2026-12-25: a wrapped Claude Code renews its own sign-in

**Built by #10438.** It corrects item 3 of
[2026-10-30](2026-10-30-a-claude-code-chat-on-a-runner-runs-in-purlis-s-wrap.md), and is *decided in
implementation, to be confirmed* (D-10438-1 to D-10438-3 and D-10438-5 to D-10438-7).

**Why.** Claude Code's access token lasts about eight hours, and it renews it itself. Before it
sends that request it takes a lock in its config folder, and it writes the renewed sign-in to a new
file there before moving it over the old one. The wrap let it write `.credentials.json` and neither
of those. So no request was ever sent, and every chat on the profile stopped at `/login` as the
token ended: on a runner, and on a desktop profile for sandboxed chats only.

1. **What a renewal makes is written, by its exact names.** `.oauth_refresh.lock` and
   `.storage-write.lock`, which are folders; `.oauth_refresh.lock.owner`;
   `.oauth_refresh.lock.owner.tmp.<8 hex digits>`; `.credentials.json.tmp.<8 hex digits>`; and
   `.oauth_refresh.lock.set-aside-<seconds>-<count>`, the name it moves a lock to that it cannot clear.
   Nothing below a lock, no link of any of those names, and nothing beside the config folder. Claude
   Code also tries an older lock beside that folder, and goes on where it is refused.
2. **Chats share one renewal.** They share the config folder, so they share its lock: with several
   chats at once, one sends the request and the others read what it saved. purlis renews nothing
   itself and holds no token.
3. **The renewed sign-in is kept from the Read and Edit tools under its passing name too**, since a
   chat ended midway leaves that file behind. As before, the commands a wrapped chat runs can read
   what its harness reads.
4. **A lock that no renewal made is taken out before each chat starts, and before a sign-in on the
   runner.** A chat may make the locks, so it could leave a file, a full folder or a time yet to come
   in a lock's place, and keep the whole profile from renewing after it had ended. A chat still
   running can do so again, as it could always spoil the sign-in it can write.
   - purlis moves such a lock in one step to a name no wrapped chat may write, and removes it there,
     whatever modes its folders were given. So the lock's place is free even where something in it
     cannot be removed. A lock a renewal took meanwhile is told by its number and time, and stays.
   - Measured on 2.1.357: a full `.storage-write.lock` lets the request go and keeps its answer from
     being saved, so the refresh token is spent and the sign-in is lost.
5. **A renewed sign-in left in passing goes** (D-10438-6): as a later chat starts, or a sign-in on the
   runner does, once it is ten minutes old, since another chat may be renewing now; and at a sign-out
   on the runner, whatever its age.
6. **The runner contract rises to `runner-3`** (D-10438-7). The sandbox a runner's chats are held to is
   the runner's own purlis's, so a runner that an update kept would go on refusing the renewal, and
   nothing would say so. An update now moves each pool to a runner of the new version.

**Not taken: a long-lived token** (`claude setup-token`, handed over in `CLAUDE_CODE_OAUTH_TOKEN`).
Every command of the chat could read it from its environment, and it stays good for about a year,
where an access token ends within hours. Once the renewal works, it would add nothing.
