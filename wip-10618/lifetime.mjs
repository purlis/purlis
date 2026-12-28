import fs from "node:fs";
fs.copyFileSync(process.env.TMPDIR + "/at_home.rs", "crates/host/src/hosting/at_home.rs");
const f = "crates/host/src/hosting.rs";
let s = fs.readFileSync(f, "utf8");
const once = (a, b) => {
  const n = s.split(a).length - 1;
  if (n !== 1) throw new Error(`${n} times: ${a.slice(0, 90)}`);
  s = s.replace(a, () => b);
};
once(`/// The places a link holds \`project\` at: not one kept only for the programs in it the window
/// has not closed (#2194).
fn held_by_a_link<'a>(`, `/// The places \`project\` is held at, by a link or by this host as its home (#10618): not one kept
/// only for the programs in it the window has not closed (#2194).
fn held_places<'a>(`);
s = s.replaceAll("held_by_a_link(state, project)", "held_places(state, project)");
once(`at.project == project && !held.links.is_empty())
        .map(|(at, _)| at)`, `at.project == project && held.is_held())
        .map(|(at, _)| at)`);
once(`/// that holds it nowhere, the one place a link holds it at. A project held at two places,
/// neither the link's, is not guessed at; nothing starts, is dealt or is confined in a place no
/// link holds.`, `/// that holds it nowhere, the one place it is held at, by a link or by this host as its home. A
/// project held at two places, neither the link's, is not guessed at; nothing starts, is dealt or
/// is confined in a place nothing holds.`);
// A let go.
once(`        let goes_on = (!holds_it_still && !held.links.is_empty())
            .then(|| held.channel.clone())
            .flatten();
        let gone = held.links.is_empty().then(|| state.projects.remove(&at));`,
`        let goes_on = (!holds_it_still && held.is_held())
            .then(|| held.channel.clone())
            .flatten();
        let no_window = held.links.is_empty();
        let gone = (!held.is_held()).then(|| state.projects.remove(&at));`);
once(`        if let Some(channel) = goes_on {
            channel.link_let_go(link);
        }`, `        if let Some(channel) = goes_on {
            channel.link_let_go(link);
            // Its home holds it still, and answers its chats with no window there.
            if no_window {
                channel.no_window();
            }
        }`);
once(`        // Another link holds it still: its channel goes on, and is told this one does not.`,
  `        // Another link or its home holds it still: its channel goes on, and is told this one
        // does not.`);
// A link's end.
once(`.partition(|(at, held)| !held.links.is_empty() || unclosed.contains(at));`,
  `.partition(|(at, held)| held.is_held() || unclosed.contains(at));`);
once(`            for (at, held) in &kept {
                if held.links.is_empty() {`, `            for (at, held) in &kept {
                if !held.is_held() {`);
// Standing down.
once(`|| state.projects.values().any(|held| !held.links.is_empty());`,
  `|| state.projects.values().any(Held::is_held);`);
// The grace period.
once(`&& state.projects.values().all(|held| held.links.is_empty())`,
  `&& !state.projects.values().any(Held::is_held)`);
once(`    /// was, and either nothing is left a window could come back for, or the grace period has
    /// passed since the last one went.`, `    /// was, and either nothing is left a window could come back for, or the grace period has
    /// passed since the last one went. The home of a project it holds goes on (#10618).`);
once(`        state.windows.is_empty() && state.had_a_window && (nothing_kept || waited_out)`,
  `        !at_home::is_a_home(&state)
            && state.windows.is_empty()
            && state.had_a_window
            && (nothing_kept || waited_out)`);
once(`            .chain(state.windowless_since)`,
  `            // A home does not end for want of a window, so it waits for no such moment.
            .chain(
                state
                    .windowless_since
                    .filter(|_| !at_home::is_a_home(&state)),
            )`);
once(`                            .is_none_or(|held| held.links.is_empty())`,
  `                            .is_none_or(|held| !held.is_held())`);
fs.writeFileSync(f, s);
