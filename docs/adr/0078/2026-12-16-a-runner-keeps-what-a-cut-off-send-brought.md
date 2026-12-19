# Amended 2026-12-16: a runner keeps what a cut-off send brought, and codeSize holds the whole

*Built by E3a (#9353) of the code-to-runners effort (#9337), under its decisions D10 and D14.1.*

1. **The runner keeps a partial.** A send that names its length, its SHA-256 and its id is written
   to `<data>/code-store/partials/<send id>` (the amendment of 2026-12-15, a runner's code store),
   hashed as it arrives. The runner takes it only once it holds that many bytes hashing to that,
   and takes a rest only from exactly where the partial ends (ADR 0068, as amended today).
2. **When a partial goes.** Once its send is taken; at `code_drop`; where no resume would mend the
   send (`no_room`, `too_large`, `missing_base`, bytes that are not the ones named); 24 hours after
   its last byte, swept on a timer on the host's clock; once the runner's last chat ends; and as a
   host starts, so a partial never outlives the host that wrote it. A repository keeps at most two,
   and a third takes the place of the one written longest ago. Neither a new send id nor a send's
   last try removes one. A change to a workspace's `leave_out` is the window's `code_drop`: the
   runner reads no such setting. A send still coming, or being taken, is removed by none of these
   but `code_drop`.
3. **codeSize holds the whole, not the rest.** The amendment of 2026-11-01 (a send of code follows
   its pool's limits), item 1, reads:

   > `codeSize` and `codeSendTime` hold a send to a runner, on both ends

   On a resume, what `codeSize` holds is the bytes already held and the rest together: a send whose
   whole length is past it is `too_large`, and its partial goes. `codeSendTime` holds each try's
   transfer, as before. Room is asked only for the rest.
4. **The folders are the host's own.** It makes `code-store/` and `partials/` itself, clears a link
   or a file found where either goes, and empties `partials/` of what it did not write before it
   keeps a byte there (the requirement of the amendment of 2026-12-15, item 2). A folder swapped
   under a running host is made again before the next partial is opened.

*Residual, stated.* A runner that runs a new version's host beside the old one has both use one
data home: the newer host's start empties `partials/` under the older one. The older one's sends
in flight are refused and sent again, to the newer host.
