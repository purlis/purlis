# Amended 2026-12-14 for #9627: a stream's window grows to its link

Amends FD-4's amendment of 2026-10-01, which held *"each link to `MOST_STREAMS` (256) streams and a
64 MiB receive window across them"*. That limit was 256 streams of Yamux's 256 KiB each, so Yamux
had no room to grow a window, and every stream was held to 256 KiB a round trip. A code send to a
pool's runner ran at about 4.5 MiB/s over `docker exec` and at 2.2 MiB/s over SSH (#9627).

1. **A link's receive windows together are held to 72 MiB**: the 64 MiB as before, plus
   `link::ROOM_FOR_WINDOWS_TO_GROW` (8 MiB) that Yamux may use to grow a busy stream's window towards its
   link's bandwidth-delay product. One stream reaches at most 8.25 MiB. A view rarely grows,
   because its watermark keeps its bytes in flight to a quarter of 256 KiB; one that does holds
   its share of the room until it closes. What a peer can make this end buffer stays bounded,
   now at 72 MiB, and raising the room raises that bound.
2. **Nothing on the wire changes.** A window is granted only by the end that receives, in Yamux's
   own window updates. A peer of any version sends into what it is granted, so an older peer
   gets the faster send as soon as the end receiving from it is upgraded.
3. **The control lane can wait longer behind what the transport holds.** A larger window lets more
   of a stream's frames queue in `priority`, and the control lane's frames still go ahead of
   them there. But the transport's own buffers are no longer filled from 256 KiB of a stream at
   most: a grown stream can put up to 8.25 MiB in them ahead of a control frame, which is seconds
   on a 1 MiB/s link whose buffers are that deep. On a link with shallow buffers, a pipe or a
   socket, the wait is what those buffers hold, as before.
4. **A send's stall floor rises once its window has grown** (ADR 0078, amended 2026-12-01).
   Yamux never shrinks a window, and it grants more only once half of the window is read. So a
   send whose window has grown and that moves slower than about 140 KiB/s for 30 seconds is cut
   as stalled. A window can grow on a slow, deeply buffered link too: Yamux times the round trip
   by one ping every 10 s, and that ping waits behind the bytes ahead of it, so the round trip
   reads long. Only a stream whose window stays at 256 KiB keeps the floor of about 4 KiB/s.
   Scaling the stall bound with the window is #9640.

**Measured** (`a_code_send_through_a_relay_to_a_runner_a_round_trip_away_runs_at_fifty_mib_a_second`,
debug build, in process, real time): 256 MiB from the window, through its host's relay, to a
runner whose link has a 50 ms round trip, ran at 4.7 MiB/s before this change. After it, the same
send ran at about 120 MiB/s, against the test's bar of 50 MiB/s. The test's carrier is an
in-process pipe with a fixed 25 ms delay each way. It is not `docker exec`, so a real pool's rate
is still measured on a pool.
