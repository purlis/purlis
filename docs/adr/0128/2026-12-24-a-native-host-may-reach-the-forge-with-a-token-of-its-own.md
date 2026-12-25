# Amendment 2026-12-24: a native host may reach the forge with a token of its own

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D3, D8 and D9, for
#10267. Items 1 to 4 were ruled by the person on 2026-12-24. Items 5 to 12 are *decided in
implementation, to be confirmed*.

**Why.** A chat on a native SSH host ([ADR 0078 as amended
2026-12-23](../0078/2026-12-23-a-native-ssh-host-runs-chats-without-a-container.md)) reached the
forge only through its person's desktop, over the link. With the desktop off, it could not push.

## Ruled

1. **No session protocol change** (D-10267-1). What a host needs, it is asked over the pinned SSH
   that already installs and pairs it.
2. **The credential is a scoped token the person pastes in the window** (D-10267-2): a GitHub
   fine-grained token or a GitLab project access token. A classic token, a person's or a group's
   GitLab token and an OAuth sign-in are refused. The host keeps it in one `0600` file that no
   sandboxed chat can read, and serves it for the project's confirmed repos alone, each by the
   forge's id. Without one, the chat's route is the desktop's, over the link, as before.
3. **Claude and Codex sign-ins and vault values reach a native host too** (D-10267-3), under exactly
   the conditions of a person's own Docker pool: paired, its host key pinned, and no chat run there
   without the sandbox.
4. **What only the person lets by is asked on their desktop, over the link** (D-10267-4): a merge, a
   push of CI files, a push to a branch that is not the chat's. While the link is down the chat is
   told to try again once it is back. Nothing is sent and nobody is asked meanwhile.

## Decided in implementation

5. **The push gate and the secret scan run on the host** (D-10267-5), before any of a push leaves
   it: the push is read in a quarantine no chat writes, against the forge as it is now, and scanned
   there under the project's policy whatever the chat did with its hooks. The forge must still have
   the confirmed repo at that path, by its id. A push that cannot be
   read or scanned is refused. A push that will be asked about is scanned first. The git the
   gate runs is answered the host's token by the `purlis` binary, from that file alone and
   never in a chat's process tree. That binary still serves none of the person's own accounts.
   Until the host has read a repo from the forge once, it refuses every push there and says so. It
   starts that read when a chat opens, as the desktop does.
6. **The host's proxy is the desktop's** (D-10267-6): the same rules for every request, with the
   credential read from its file at each one. A revoked token stops the next request, a push
   included, with no restart.
7. **A route with a token serves what the token covers** (D-10267-7). A confirmed repo the token
   does not reach is not reached from that host while it holds one, and the window names it.
8. **Merges are never the host's** (D-10267-8), whatever the project's merge policy: the host has no
   record it could trust of what the person accepted.
9. **A workflow dispatch and a self-hosted GitLab's CI storage are refused on such a route**
   (D-10267-9). Each needs the policy the person accepted, which only the desktop knows.
10. **The token is checked on the desktop, then sent once** (D-10267-10) over the pinned SSH, on
    standard input and never as an argument. The desktop keeps no copy. No log, answer or error
    holds it.
11. **A host forgets its tokens before it starts a chat that could read them** (D-10267-11): one
    without the sandbox, or one held by its egress proxy alone, since it runs as the user the file
    is readable to. For a chat the host composes, that is
    judged by the sandbox the host put it in; for one started by the window's own command line, by
    that line.
    A git of the host's that reads from the forge with a token is ended, with all it started, once
    that token is revoked, replaced or forgotten. Such a chat starts only when none is left: the
    chat could look into it.
    The host refuses the start where it cannot forget them. It records that such a chat ran and
    takes no token from any desktop after, until the person deletes that record on the machine. A
    machine paired with a desktop also refuses the start where it cannot write that record, such as
    with its disk full, since it could be given a token while the chat runs. The
    desktop marks the host too, for its sign-ins and vault values, and keeps the mark when the pool
    is removed and added again. The person's own shell there is not counted, as on their desktop.
12. **Removing the pool revokes them first** (D-10267-12). Where the machine does not answer, the
    window says a token may be left there and where to delete it on the forge.

## What a person should know

- **Revoking makes the host forget the token. It stays valid on the forge** until it is deleted
  there, and purlis cannot delete it.
- GitHub does not say whether a fine-grained token may write. One that may only read is taken, and
  its pushes are refused by GitHub.
- A GitLab project token serves one repo, and a host holds one token per project and forge host. So
  a project with several GitLab repos has one of them served from the host.
- After the desktop makes a push the host asked for, the host does not know that branch's new tip.
  A later push of it from the host is asked about on the desktop.
- The desktop does not know which branches the host pushed for a chat. A push of CI files to one is
  asked about twice there: first whether the chat may push the branch, then the CI files.
- A fine-grained token made for all repositories is taken too: GitHub does not say which ones it
  covers. purlis serves only the confirmed ones, but a leaked token reaches them all.
- Only a push is checked against the repo's id again. A read, or a pull request or comment made from
  the host, goes to whatever repo the forge has at the confirmed path.
- A chat without the sandbox runs as the person, so it can delete the host's record that it ran. The
  desktop that started it still marks the host; one paired later does not know. A chat that an older
  purlis starts leaves no record, and the tokens stay. Nor does one leave a record that started
  while the machine was not paired, before a first pairing or after one was removed, where the
  record could not be written. What a sandboxed chat's request or push has under way as such a chat
  starts is not ended, and could be looked into while it lasts.
