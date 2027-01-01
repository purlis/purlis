// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The phones paired with this machine, as Settings shows and changes them** (#9759, #9760;
//! ADR 0136), and what this binary tells the session host of its machine for their route.
//!
//! The phones, the route and the pairing are the session host's. The window asks its own host and
//! holds nothing of them. Every command here is the window's alone: the host takes none of them
//! from any other link, and a link's window is served none.

use purlis_session_protocol::phones as said;
use serde::Serialize;
#[cfg(unix)]
use std::sync::Arc;

/// **The phones, their route and the pairing, as Settings draws them.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PhonesShown {
    pub phones: Vec<PhoneShown>,
    /// None where the session host keeps no route.
    pub route: Option<PhoneRouteShown>,
    /// The pairing, or how the last one ended; none where no code was made since the host began.
    pub pairing: Option<PhonePairingShown>,
}

/// One paired phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PhoneShown {
    pub device: String,
    /// The phone's own words, on one line with nothing hidden in them.
    pub name: String,
    /// In seconds since 1970.
    pub paired_at: u32,
    /// In seconds since 1970, where it ever was linked.
    pub last_seen: Option<u32>,
    pub linked: bool,
    /// What it approves with; none where the host does not say.
    pub approves: Option<PhoneApprovesShown>,
    /// The new key it made and that waits for the person's press here.
    pub waiting_key: Option<PhoneWaitingKeyShown>,
}

/// What a phone approves with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PhoneApprovesShown {
    pub with: PhoneApprovesWith,
    /// The last day of the key it was paired with before, in seconds since 1970.
    pub until: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PhoneApprovesWith {
    FaceId,
    TouchId,
    /// The key it was paired with before there were approval keys.
    OldKey,
    /// It is reading only.
    Nothing,
}

/// A phone's new key that waits for the person's press.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PhoneWaitingKeyShown {
    /// The key's hash, which the press names.
    pub key: String,
    pub with: PhoneApprovesWith,
    /// When the phone gave it, in seconds since 1970.
    pub given_at: u32,
}

/// The route phones come in on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PhoneRouteShown {
    pub on: bool,
    pub port: u16,
    /// The network chosen, whether or not this machine is on it now.
    pub network: Option<PhoneNetworkShown>,
    /// The networks this machine is on now.
    pub networks: Vec<PhoneNetworkShown>,
    /// The addresses it listens on now.
    pub listening: Vec<String>,
    /// Why it is on and listens on nothing.
    pub trouble: Option<PhoneRouteTrouble>,
}

/// One network the route may be chosen for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PhoneNetworkShown {
    pub id: String,
    pub kind: PhoneNetworkKind,
    /// What this machine calls it.
    pub name: String,
    /// Its addresses.
    pub range: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PhoneNetworkKind {
    /// One with a router: a home's, an office's.
    Local,
    /// One with none, such as a VPN.
    Private,
}

/// Why the route is on and listens on nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PhoneRouteTrouble {
    AnotherNetwork,
    PortTaken,
    PortAChatMayReach,
    CannotListen,
    NoKey,
    /// One a newer host gives, which this window does not know.
    Other,
}

/// The pairing, never its code nor its number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PhonePairingShown {
    /// How long the code lives on, or the phone waits.
    pub seconds_left: Option<u32>,
    /// Whether a phone used the code.
    pub used: bool,
    /// The name of the phone that waits for its number to be typed.
    pub waiting: Option<String>,
    /// Whether that phone can't approve, so it would be paired as reading only.
    pub reads_only: bool,
    /// How many connections failed while this code was live.
    pub tried: u32,
    pub ended: Option<PhonePairingEnded>,
}

/// How a pairing ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PhonePairingEnded {
    Paired,
    CodeExpired,
    NotConfirmed,
    WrongNumber,
    Cancelled,
    PhoneLeft,
    Refused,
    /// One a newer host gives, which this window does not know.
    Other,
}

/// `at` as JavaScript holds it exactly.
fn seconds(at: u64) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

fn network(one: said::NetworkShown) -> PhoneNetworkShown {
    PhoneNetworkShown {
        id: one.id,
        kind: match one.kind {
            said::NetworkKind::Local => PhoneNetworkKind::Local,
            said::NetworkKind::Private => PhoneNetworkKind::Private,
        },
        name: one.interface,
        range: one.range,
    }
}

fn route(one: said::RouteNow) -> PhoneRouteShown {
    PhoneRouteShown {
        on: one.on,
        port: one.port,
        network: one.network.map(network),
        networks: one.networks.into_iter().map(network).collect(),
        listening: one.listening,
        trouble: one.trouble.map(|why| match why {
            said::RouteTrouble::AnotherNetwork => PhoneRouteTrouble::AnotherNetwork,
            said::RouteTrouble::PortTaken => PhoneRouteTrouble::PortTaken,
            said::RouteTrouble::PortAChatMayReach => PhoneRouteTrouble::PortAChatMayReach,
            said::RouteTrouble::CannotListen => PhoneRouteTrouble::CannotListen,
            said::RouteTrouble::NoKey => PhoneRouteTrouble::NoKey,
            said::RouteTrouble::Other => PhoneRouteTrouble::Other,
        }),
    }
}

fn pairing(one: said::PairingNow) -> PhonePairingShown {
    PhonePairingShown {
        seconds_left: one.seconds_left.map(seconds),
        used: one.used,
        waiting: one.waiting,
        reads_only: one.reads_only,
        tried: one.tried,
        ended: one.ended.map(|how| match how {
            said::PairingEnded::Paired { .. } => PhonePairingEnded::Paired,
            said::PairingEnded::CodeExpired => PhonePairingEnded::CodeExpired,
            said::PairingEnded::NotConfirmed => PhonePairingEnded::NotConfirmed,
            said::PairingEnded::WrongNumber => PhonePairingEnded::WrongNumber,
            said::PairingEnded::Cancelled => PhonePairingEnded::Cancelled,
            said::PairingEnded::PhoneLeft => PhonePairingEnded::PhoneLeft,
            said::PairingEnded::Refused => PhonePairingEnded::Refused,
            said::PairingEnded::Other => PhonePairingEnded::Other,
        }),
    }
}

fn unlocks_with(unlock: said::PhoneUnlock) -> PhoneApprovesWith {
    match unlock {
        said::PhoneUnlock::Face => PhoneApprovesWith::FaceId,
        said::PhoneUnlock::Touch => PhoneApprovesWith::TouchId,
    }
}

fn approves(one: said::PhoneApproves) -> PhoneApprovesShown {
    let (with, until) = match one {
        said::PhoneApproves::ApprovalKey { unlock } => (unlocks_with(unlock), None),
        said::PhoneApproves::OldKey { until } => (PhoneApprovesWith::OldKey, Some(seconds(until))),
        said::PhoneApproves::Nothing => (PhoneApprovesWith::Nothing, None),
    };
    PhoneApprovesShown { with, until }
}

/// What the host said of its phones, as Settings draws it.
pub(crate) fn shown(now: said::PhonesNow) -> PhonesShown {
    PhonesShown {
        phones: now
            .phones
            .into_iter()
            .map(|one| PhoneShown {
                device: one.device,
                name: one.name,
                paired_at: seconds(one.paired_at),
                last_seen: one.last_seen.map(seconds),
                linked: one.linked,
                approves: one.approves.map(approves),
                waiting_key: one.waiting_key.map(|new| PhoneWaitingKeyShown {
                    key: new.key,
                    with: unlocks_with(new.unlock),
                    given_at: seconds(new.given_at),
                }),
            })
            .collect(),
        route: now.route.map(route),
        pairing: now.pairing.map(pairing),
    }
}

/// What every command here says where no session host runs: Windows has none yet.
#[cfg(not(unix))]
const NO_HOST: &str = "phones are not supported on this computer yet";

/// The event every window hears once something of the paired phones changed.
pub const PHONES_CHANGED: &str = "phones-changed";

/// Tells every window, once the app has one.
static TELLS: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

/// Calls `tells` each time the host says that something of the paired phones changed.
pub(crate) fn telling_of_changes(tells: Box<dyn Fn() + Send + Sync>) {
    let _ = TELLS.set(tells);
}

/// The host said that something of the paired phones changed.
#[cfg(unix)]
pub(crate) fn changed() {
    if let Some(tells) = TELLS.get() {
        tells();
    }
}

/// The link to the window's own host, which keeps the phones.
#[cfg(unix)]
fn host(app: &tauri::AppHandle) -> Result<Arc<crate::hostedsessions::Connection>, String> {
    use tauri::Manager as _;
    app.try_state::<crate::sessionhost::SessionHost>()
        .map(|host| host.connection())
        .ok_or_else(|| "the session host is not running".to_owned())
}

/// **The phones paired with this machine, the route they come in on, and the pairing** (#9759).
#[tauri::command]
#[specta::specta]
pub async fn phones_shown(app: tauri::AppHandle) -> Result<PhonesShown, String> {
    #[cfg(unix)]
    {
        let host = host(&app)?;
        crate::answer("phones_shown", "the paired phones", move || {
            host.phones().map(shown)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = app;
        Err(NO_HOST.into())
    }
}

/// **Takes the phone `device` out of those paired**: its record, then its connection.
#[tauri::command]
#[specta::specta]
pub async fn remove_phone(app: tauri::AppHandle, device: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        let host = host(&app)?;
        crate::answer("remove_phone", "removing the phone", move || {
            host.remove_phone(device)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, device);
        Err(NO_HOST.into())
    }
}

/// **The person's press on the new key `key` the phone `device` made** (ADR 0136 as amended
/// 2026-12-26, §4): `use_it` puts it in the old one's place, and otherwise it is dropped. Refused
/// where that phone's waiting key is another by now.
#[tauri::command]
#[specta::specta]
pub async fn settle_phone_key(
    app: tauri::AppHandle,
    device: String,
    key: String,
    use_it: bool,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        let host = host(&app)?;
        crate::answer("settle_phone_key", "the phone's new key", move || {
            host.settle_phone_key(device, key, use_it)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, device, key, use_it);
        Err(NO_HOST.into())
    }
}

/// **Turns the phones' route on or off**, on the network `network` and the port `port` where they
/// are given, and on those it has where they are not.
#[tauri::command]
#[specta::specta]
pub async fn set_phone_route(
    app: tauri::AppHandle,
    on: bool,
    network: Option<String>,
    port: Option<u16>,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        let host = host(&app)?;
        crate::answer("set_phone_route", "the phones' route", move || {
            host.set_phone_route(on, network, port)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, on, network, port);
        Err(NO_HOST.into())
    }
}

/// **Makes a pairing code** (#9760), which works once and for two minutes, and answers the text of
/// its QR code. It ends the code before it.
#[tauri::command]
#[specta::specta]
pub async fn pair_phone(app: tauri::AppHandle) -> Result<String, String> {
    #[cfg(unix)]
    {
        let host = host(&app)?;
        crate::answer("pair_phone", "a pairing code", move || host.pair_phone()).await
    }
    #[cfg(not(unix))]
    {
        let _ = app;
        Err(NO_HOST.into())
    }
}

/// **Pairs the phone that waits, where it shows `number`.** Any other number ends the pairing.
#[tauri::command]
#[specta::specta]
pub async fn confirm_phone(app: tauri::AppHandle, number: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        let host = host(&app)?;
        crate::answer("confirm_phone", "pairing the phone", move || {
            use tauri::Manager as _;
            host.confirm_phone(number)?;
            // The host has written the phone's record by now, for Usage data (#10710).
            if let Some(planes) = app.try_state::<crate::planes::Planes>() {
                planes.tell_usage_data(purlis_core::usagedata::Milestone::PhonePaired);
            }
            Ok(())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, number);
        Err(NO_HOST.into())
    }
}

/// **Ends the live code, or the pairing that waits.**
#[tauri::command]
#[specta::specta]
pub async fn cancel_phone_pairing(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(unix)]
    {
        let host = host(&app)?;
        crate::answer("cancel_phone_pairing", "ending the pairing", move || {
            host.cancel_phone_pairing()
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = app;
        Err(NO_HOST.into())
    }
}

/// **What the host asks of this machine for the phones' route** (ADR 0136 §5 and §7).
#[cfg(unix)]
pub(crate) struct Here {
    pub(crate) config: std::path::PathBuf,
}

#[cfg(unix)]
impl purlis_host::phones::route::OnThisMachine for Here {
    /// The key this desktop links to its runners with, made here where it has none yet.
    fn identity(&self) -> Result<purlis_session_protocol::hostlink::Identity, String> {
        let keyring = purlis_core::linkkey::this_builds_keyring(&self.config);
        purlis_core::linkkey::desktop(&self.config, &*keyring)
            .map(purlis_core::linkkey::Desktop::into_identity)
    }

    fn takes(&self, port: u16) -> bool {
        purlis_core::sandbox::localport::hold_elsewhere(&[port])
    }

    fn lets_go(&self, port: u16) {
        purlis_core::sandbox::localport::release(port);
    }

    /// Whether a runner this machine keeps pins `key`. Where the runners cannot be read, it is
    /// taken as one of theirs.
    fn is_a_runners(&self, key: &purlis_session_protocol::hostlink::PublicKey) -> bool {
        use purlis_core::runners;
        let (Ok(kept), Ok(clusters), Ok(fresh)) = (
            runners::read(&self.config),
            runners::cluster_runners(&self.config),
            runners::fresh_runners(&self.config),
        ) else {
            return true;
        };
        kept.iter()
            .map(|one| &one.pinned)
            .chain(clusters.iter().chain(&fresh).map(|one| &one.pinned))
            .any(|pinned| pinned.key == *key)
    }

    fn unhidden(&self, line: &str) -> String {
        unhidden(line)
    }

    /// The name the person gave this computer in its own settings (#10098): macOS's computer
    /// name, or a Linux machine's pretty host name and else its static host name.
    fn computer_name(&self) -> Option<String> {
        computer_name()
    }
}

/// This computer's name, as its Sharing settings show it.
#[cfg(target_os = "macos")]
fn computer_name() -> Option<String> {
    let mut scutil = std::process::Command::new("/usr/sbin/scutil");
    scutil.args(["--get", "ComputerName"]);
    let out = purlis_core::forklock::output(&mut scutil).ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !name.is_empty()).then_some(name)
}

/// This computer's pretty host name (`/etc/machine-info`, as `hostnamectl` sets it), and else
/// its static host name (`/etc/hostname`).
#[cfg(all(unix, not(target_os = "macos")))]
fn computer_name() -> Option<String> {
    let pretty = std::fs::read_to_string("/etc/machine-info")
        .ok()
        .and_then(|info| pretty_host_name(&info));
    pretty.or_else(|| {
        let name = std::fs::read_to_string("/etc/hostname").ok()?;
        let name = name.trim();
        (!name.is_empty()).then(|| name.to_owned())
    })
}

/// `PRETTY_HOSTNAME` of a `machine-info` file, its quotes taken off.
#[cfg(all(unix, not(target_os = "macos")))]
fn pretty_host_name(info: &str) -> Option<String> {
    let value = info
        .lines()
        .find_map(|line| line.trim().strip_prefix("PRETTY_HOSTNAME="))?;
    let name = value.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// A phone's own name without what a reader would not see in it.
#[cfg(unix)]
fn unhidden(line: &str) -> String {
    purlis_unicode::unhidden(line, purlis_unicode::Breaks::Marked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_name_with_control_or_direction_characters_is_shown_without_them() {
        assert_eq!(
            unhidden("Sam\u{202E}'s\u{200B} iPhone\u{7}"),
            "Sam's iPhone"
        );
        assert_eq!(unhidden("电话"), "电话");
    }

    #[test]
    fn settings_is_shown_the_phones_their_route_and_how_the_last_pairing_ended() {
        let now = said::PhonesNow {
            phones: vec![said::PairedPhone {
                device: "01JB2Z3V5K7M9P1R3T5W7Y9A2A".into(),
                name: "Sam's iPhone".into(),
                paired_at: 1_797_000_000,
                last_seen: None,
                linked: true,
                approves: Some(said::PhoneApproves::OldKey {
                    until: 1_799_592_000,
                }),
                waiting_key: Some(said::WaitingKey {
                    key: "c0ffee".into(),
                    unlock: said::PhoneUnlock::Touch,
                    given_at: 1_797_000_100,
                }),
            }],
            route: Some(said::RouteNow {
                on: true,
                port: 47_810,
                network: None,
                networks: Vec::new(),
                listening: Vec::new(),
                trouble: Some(said::RouteTrouble::PortTaken),
            }),
            pairing: Some(said::PairingNow {
                seconds_left: None,
                used: false,
                waiting: None,
                reads_only: false,
                tried: 3,
                ended: Some(said::PairingEnded::Paired {
                    device: "01JB2Z3V5K7M9P1R3T5W7Y9A2A".into(),
                }),
            }),
        };

        let shown = serde_json::to_value(shown(now)).unwrap();

        assert_eq!(shown["phones"][0]["name"], "Sam's iPhone");
        assert_eq!(
            shown["phones"][0]["approves"],
            serde_json::json!({ "with": "old_key", "until": 1_799_592_000 })
        );
        assert_eq!(
            shown["phones"][0]["waiting_key"],
            serde_json::json!({ "key": "c0ffee", "with": "touch_id", "given_at": 1_797_000_100 })
        );
        assert_eq!(shown["route"]["trouble"], "port_taken");
        assert_eq!(shown["pairing"]["ended"], "paired");
        assert_eq!(shown["pairing"]["tried"], 3);
    }
}
