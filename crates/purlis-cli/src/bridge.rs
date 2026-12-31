// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `purlis bridge` (ADR 0078 §2): **a pipe, not a host.** What a connector runs on a runner: its
//! standard input and output joined to the runner's host's link socket, as the same OS user.
//! The link's handshake ends in the host, so the bridge holds no key and decides nothing.
//!
//! `purlis bridge --pair` pairs the runner, once (ADR 0078 §3, as ruled 2026-10-17, #2044): it
//! reads the desktop's device id and public link key on its standard input, one line of
//! [`purlis_core::runnerlink::to_line`], keeps them as the runner's one peer, mints the
//! runner's device id and makes its link key, and writes the runner's own device id and public
//! key on its standard output for the desktop to keep. For a Docker pool's runner the
//! connector's own login vouches for this one exchange; after it, the keys decide.
//!
//! A cluster runner's key is made earlier, as its pod starts (#2056): `purlis bridge --make-key
//! <file> --publish <file> --home <dir>`, the pod's first step, makes the runner's home on its
//! pod's volume (#2057), publishes the key a kept home already keeps, or hands the private half
//! of a new one to the pairing and
//! writes the public half where the cluster shows it, and the cluster operator vouches for that
//! key. `purlis bridge --pair --key-made-at-start <file>` then pairs with it, and the desktop
//! accepts the runner only when its answer is the vouched key. Pairing and making the key are
//! the bridge's only acts that are not a pipe.
//!
//! `purlis bridge --pair --or-again` pairs a native SSH host (#10266): a machine the person keeps,
//! so its own desktop may pair it again. `purlis bridge --forge-credential` keeps, says or forgets
//! the forge credential the person gave that machine for a project (#10267).

use std::io::{BufRead, Read, Write};
use std::time::{Duration, Instant};

/// How long the bridge waits for the host's link socket, for a host that is still starting.
const HOST_WITHIN: Duration = Duration::from_secs(60);

/// What the bridge is asked to do.
pub enum Asked {
    /// Be a pipe to the host's link socket.
    Pipe,
    /// Pair the runner, with a new key, or with the key its pod made as it started.
    Pair {
        key_made_at_start: Option<std::path::PathBuf>,
        /// A native SSH host, which its own desktop may pair again.
        or_again: bool,
    },
    /// Make a cluster runner's link key as its pod starts (#2056), with its home on its pod's
    /// volume (#2057).
    MakeKey {
        handoff: std::path::PathBuf,
        published: std::path::PathBuf,
        home: Option<std::path::PathBuf>,
    },
    /// Keep where the operator's mint port is, as the desktop says on standard input (#4207).
    MintPort { again: bool },
    /// Ask the port for a token, say what it covers, and revoke it (#4207). Prints no token.
    MintCheck { app: String },
    /// Try whether this runner's network policies are enforced, at the operator pod's address.
    NetworkTry { address: String },
    /// Put this version's plugin beside it (#10416).
    PlacePlugin,
    /// Remove the drained versions installed beside this one (#6688).
    Prune,
    /// Keep, say or forget this host's own forge credentials, as the desktop asks on standard
    /// input (#10267). Prints no token.
    ForgeCredential,
}

pub fn run(asked: Asked) -> Result<u8, String> {
    if let Asked::PlacePlugin = &asked {
        purlis_core::runnerinstall::plugin::place_here()?;
        return Ok(0);
    }
    if let Asked::NetworkTry { address } = &asked {
        let said = purlis_core::networktry::try_here(address)?;
        let mut out = std::io::stdout().lock();
        writeln!(out, "{said}")
            .and_then(|()| out.flush())
            .map_err(|why| format!("what this runner found could not be written: {why}"))?;
        return Ok(0);
    }
    if let Asked::Prune = &asked {
        let pruned = purlis_core::runnerinstall::prune::prune_here().ok_or(
            "this purlis isn't installed as a version on this runner, so it removes no other",
        )?;
        eprint!("{}", pruned.said());
        let mut out = std::io::stdout().lock();
        write!(out, "{}", pruned.printed())
            .and_then(|()| out.flush())
            .map_err(|why| format!("what was removed could not be written: {why}"))?;
        return Ok(0);
    }
    if let Asked::MakeKey {
        handoff,
        published,
        home,
    } = &asked
    {
        match home {
            // The image's own HOME is this step's: the runner's is set to `home` (#2057).
            Some(home) => purlis_core::runnerlink::make_at_start_in(
                handoff,
                published,
                home,
                std::env::var_os("HOME")
                    .map(std::path::PathBuf::from)
                    .as_deref(),
                &purlis_core::machine::config_root_under(home),
                // The pod's upstream claim, from its own label (the downward API, #2057).
                &std::env::var(purlis_core::runnerlink::CLAIM_VAR).unwrap_or_default(),
            )?,
            None => purlis_core::runnerlink::make_at_start(handoff, published)?,
        }
        return Ok(0);
    }
    let config = purlis_core::machine::config_root()
        .ok_or("there is no home folder, so this runner keeps no link key")?;
    let folder = purlis_core::machine::charterd(&config);
    if let Asked::Pair {
        key_made_at_start,
        or_again,
    } = &asked
    {
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .take(purlis_core::runnerlink::MOST_LINE)
            .read_line(&mut line)
            .map_err(|why| format!("the desktop's device id and key could not be read: {why}"))?;
        let desktop = purlis_core::runnerlink::from_line(&line)?;
        let ours = match key_made_at_start {
            Some(handoff) => {
                purlis_core::runnerlink::pair_with_key_made_at_start(&config, &desktop, handoff)?
            }
            None if *or_again => purlis_core::runnerlink::pair_or_again(&config, &desktop)?,
            None => purlis_core::runnerlink::pair(&config, &desktop)?,
        };
        let mut out = std::io::stdout().lock();
        writeln!(out, "{}", purlis_core::runnerlink::to_line(&ours))
            .and_then(|()| out.flush())
            .map_err(|why| format!("the runner's device id and key could not be written: {why}"))?;
        return Ok(0);
    }
    if let Asked::MintPort { again } = &asked {
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .take(purlis_core::runnerlink::MOST_LINE)
            .read_line(&mut line)
            .map_err(|why| format!("where the mint port is could not be read: {why}"))?;
        let told = serde_json::from_str(line.trim())
            .map_err(|_| "what the desktop said of the mint port is not one purlis reads")?;
        if *again {
            if purlis_core::forge::mintport::tell_again(&config, told)? {
                println!("{}", purlis_core::clusterpool::TOLD_SETTLED);
            }
        } else {
            purlis_core::forge::mintport::tell(&config, told)?;
        }
        return Ok(0);
    }
    if let Asked::ForgeCredential = &asked {
        let said = purlis_core::forge::hostroute::credential::asked_on(
            &config,
            &mut std::io::stdin().lock(),
        )?;
        let mut out = std::io::stdout().lock();
        writeln!(out, "{said}")
            .and_then(|()| out.flush())
            .map_err(|why| format!("what this host holds could not be written: {why}"))?;
        return Ok(0);
    }
    if let Asked::MintCheck { app } = &asked {
        let minted = purlis_core::forge::mintport::mint(&config, app)?
            .ok_or("this runner was told of no mint port")?;
        let revoked = purlis_core::forge::apptoken::revoke_now(&minted.token);
        let said = serde_json::json!({
            "owner": minted.owner,
            "repos": minted.repos,
            "expires_at": minted.expires_at,
            "operator": minted.operator,
            "revoked": revoked.is_ok(),
        });
        let mut out = std::io::stdout().lock();
        writeln!(out, "{said}").map_err(|why| why.to_string())?;
        return Ok(0);
    }
    let link = purlis_host::Place::at(purlis_core::hostsocket::here(), folder).link();
    let stream = connect_within(&link, HOST_WITHIN)?;
    pipe(stream)
}

/// The host's link socket, waited for while a host that is starting makes it.
fn connect_within(
    link: &std::path::Path,
    within: Duration,
) -> Result<std::os::unix::net::UnixStream, String> {
    let deadline = Instant::now() + within;
    loop {
        match std::os::unix::net::UnixStream::connect(link) {
            Ok(stream) => return Ok(stream),
            Err(why) if Instant::now() >= deadline => {
                return Err(format!(
                    "no session host answered at {} within {}s ({why}); start it with \
                     `purlis serve`",
                    link.display(),
                    within.as_secs()
                ));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// Standard input to the socket and the socket to standard output, until either side ends.
fn pipe(stream: std::os::unix::net::UnixStream) -> Result<u8, String> {
    let mut to_host = stream
        .try_clone()
        .map_err(|why| format!("the link socket could not be shared: {why}"))?;
    let mut from_host = stream;
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to_host);
        let _ = to_host.shutdown(std::net::Shutdown::Write);
    });
    let mut out = std::io::stdout().lock();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        match from_host.read(&mut buffer) {
            Ok(0) | Err(_) => return Ok(0),
            Ok(read) => {
                if out
                    .write_all(&buffer[..read])
                    .and_then(|()| out.flush())
                    .is_err()
                {
                    return Ok(0);
                }
            }
        }
    }
}
