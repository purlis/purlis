# Amended for #8680, a browser left for want of a driver lets go of its link, 2026-12-03

This settles what the amendment for #8630 (2026-12-02) left open in D-8630-1's last sentence: "A
browser left running for want of a driver is not followed by the window, so its link is still held
until the window quits."

1. **A browser the put back left running for want of a driver has its end followed by the routing,
   over the host it holds for that browser's link** (#8680). No window follows it, since nothing
   drives it. Once the put back has said what it kept, the project's put back tells the routing
   which browsers it left so (`SessionHost::follow_the_ends_of`), and the routing asks the host
   held for each one's link to tell it as the program ends (`SessionHost::when_a_program_ends`).
   An end the link heard before the routing asked is kept for it, as for a chat reattached. That
   end is heard as the window's word of an end is (`SessionHost::a_browser_ended`): the link is
   let go of once no browser goes on over it, under D-8533-2's guard. The link's own end, with its
   host, counts as the browser's end, as it does for the window's follower. A browser whose link no
   such host holds is not followed: nothing of the put back's is held for it. A browser the window
   does drive is followed by the window alone, as before, since a link tells one follower of each
   program's end. *D-8680-1, decided in implementation.*

2. **A browser whose engine ended before the window came back is not kept for want of a driver**
   (#8680). Nothing runs over its link, and no end of it is heard again, so the put back lets that
   link go as one whose every browser it ended. *D-8680-2, decided in implementation.*
