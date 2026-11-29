# ADR 0086, amended: L17 is taken over the bench's phases, and the bench never quits the app (2026-11-29)

**Decided in FS-G3's review** (#8069, #7896), for the person to accept by merging. L17's row,
its target and its kind do not change, and nothing else in this record moves.

**Why.** The amendment of 2026-11-27 (window and core answers are counted in CI) said FS-G3
reads the core's summary "after it quits the app", since the core writes its last summary row as
the app quits. A bench spec cannot do that. Its WebDriver driver lives in the app
(`driverProvider: "embedded"`), so it dies with the quit, and wdio's end of the session then
fails the worker: every run would end as `felt.bench.ts failed`, a broken run and not a miss. And
a summary written at the quit counts from the app's launch, the bench's setup with it, where the
row says *over `felt.bench.ts`'s phases*.

**The decision.** The `e2e` build alone has one more command, `answer_summary_take`: the core's
summary now (FS-M1a's histogram), its count started again from now. `felt.bench.ts` takes it once
at its start and throws it away, so the bench's setup is left out, and once more before it closes
its chats; an hour's summary row the core wrote to `slow.jsonl` in between counts from that start
too, and is read beside it. The app stays up for the session's end. A take that fails or never
answers is reported as L17 not measured, with the reason, and never fails the spec. The report
line says the window each summary counted over.
