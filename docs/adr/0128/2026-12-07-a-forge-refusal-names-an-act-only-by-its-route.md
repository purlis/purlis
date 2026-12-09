# Amendment 2026-12-07: a forge refusal names an act only by its route

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md) and the
amendment of 2026-11-27, "forge operations under policy", §10 (refusal text). Issue #7854.

No decision changes: what is refused, held and carried is what it was. This is what a refusal
says, and how it is counted.

## The unaccepted sentence

§10 quotes "Accept it in purlis's window." The sentence is the one #7803 made shared
(`enforcement::unaccepted_said`):

> "`<action>` on `<host>/<owner>/<repo>` was refused because this project's policy isn't accepted
> on this machine. A person accepts it in purlis's window; a chat cannot."

## What a refusal names

- **A floor act is named only on a floor route.** The deny-by-name lists still refuse a request
  that holds one of their words anywhere in its path. It is called the repo's administration, a
  rule over the repo or an approval only where the word stands where the forge's own route has
  it. Anywhere else (a label named `hooks`) it is a request purlis doesn't carry, and is counted
  as one.
- **A merge, a release or tag, or a fork is named where the held-act reading finds one**, with
  two kinds of route beside it that it does not hold: GitLab's merge-when-pipeline-succeeds and
  its cancel, and a merge route written in another case, which `guards.merge` still opens.
- **A GraphQL release or tag mutation is a release or tag**, not a request purlis doesn't carry.
