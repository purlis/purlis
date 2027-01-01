// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

pub(crate) const DIGEST: &str =
    "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn image() -> Image {
    Image::pinned(&format!("ghcr.io/purlis/purlis-runner@{DIGEST}")).unwrap()
}

fn runner() -> Runner {
    Runner::new(
        "first",
        image(),
        User::new(10001, 10001).unwrap(),
        "/home/purlis",
    )
    .unwrap()
}

fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
    args.windows(2).any(|w| w[0] == flag && w[1] == value)
}

#[test]
fn a_runner_container_starts_with_every_capability_dropped_and_no_new_privileges() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    assert_eq!(args[0], "run");
    assert!(has_pair(&args, "--cap-drop", "ALL"), "{args:?}");
    assert!(
        has_pair(&args, "--security-opt", "no-new-privileges"),
        "{args:?}"
    );
    assert!(has_pair(&args, "--user", "10001:10001"), "{args:?}");
    assert!(has_pair(&args, "--network", "bridge"), "{args:?}");
    assert!(has_pair(&args, "--ipc", "private"), "{args:?}");
    assert!(has_pair(&args, "--cgroupns", "private"), "{args:?}");
}

/// The runner's seccomp profile as `docker inspect` writes it back (#3410).
fn runners_seccomp() -> String {
    let profile: serde_json::Value = serde_json::from_str(SECCOMP_PROFILE).expect("JSON");
    format!("seccomp={profile}")
}

/// Where a test names the runner's seccomp profile as kept for a run of `docker`.
const SECCOMP_AT: &str = "/data/docker-settings/run-x/runner-seccomp.json";

#[test]
fn a_runner_container_has_the_runners_seccomp_profile_and_is_never_privileged() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    assert!(!args.iter().any(|a| a.contains("privileged")), "{args:?}");
    let seccomp: Vec<&String> = args.iter().filter(|a| a.contains("seccomp")).collect();
    assert_eq!(seccomp, [&format!("seccomp={SECCOMP_AT}")], "{args:?}");
    assert!(!args.iter().any(|a| a.contains("apparmor")), "{args:?}");
    assert!(!args.iter().any(|a| a == "--cap-add"), "{args:?}");
}

/// #3410: the runner's profile is Docker's default with `pidfd_getfd` allowed besides (and the
/// browser engine's sandbox's calls, #3298): every rule of Docker's own is there as it was.
#[test]
fn the_runners_seccomp_profile_is_dockers_default_and_one_call() {
    let profile: serde_json::Value = serde_json::from_str(SECCOMP_PROFILE).expect("JSON");
    assert_eq!(profile["defaultAction"], "SCMP_ACT_ERRNO");
    let rules = profile["syscalls"].as_array().expect("its rules");
    let added: Vec<&serde_json::Value> = rules
        .iter()
        .filter(|rule| rule["names"] == serde_json::json!(["pidfd_getfd"]))
        .collect();
    assert_eq!(
        added,
        [&serde_json::json!({"names": ["pidfd_getfd"], "action": "SCMP_ACT_ALLOW"})]
    );
    // Docker's own rule for it stays as Docker wrote it, behind the capability no runner has.
    assert!(rules.iter().any(|rule| {
        rule["names"]
            .as_array()
            .is_some_and(|names| names.contains(&"pidfd_getfd".into()))
            && rule["includes"]["caps"] == serde_json::json!(["CAP_SYS_PTRACE"])
    }));
    assert_eq!(rules.len(), 41);
}

#[test]
fn a_runner_container_runs_the_pinned_image_by_digest_as_its_session_host() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    let at = args
        .iter()
        .position(|a| a == &format!("ghcr.io/purlis/purlis-runner@{DIGEST}"))
        .expect("the image is named by its digest");
    assert_eq!(&args[at + 1..], ["serve", "--suspends-unlinked"]);
}

#[test]
fn a_runner_of_a_pool_with_its_own_time_suspends_after_it() {
    let at_the_end = |runner: Runner| {
        let args = runner.create_args(std::path::Path::new(SECCOMP_AT));
        args[args.len() - 2..].to_vec()
    };
    assert_eq!(
        at_the_end(runner().suspending_after(std::time::Duration::from_secs(90 * 60))),
        ["serve", "--suspends-unlinked=90m"]
    );
    assert_eq!(
        at_the_end(runner().suspending_after(std::time::Duration::from_secs(48 * 60 * 60))),
        ["serve", "--suspends-unlinked=48h"]
    );
    // The default is said as it was before a pool could set its own.
    assert_eq!(
        at_the_end(runner().suspending_after(std::time::Duration::from_secs(24 * 60 * 60))),
        ["serve", "--suspends-unlinked"]
    );
}

/// How a runner's container was made to suspend itself is read back from its command (#3717):
/// one made before purlis suspended runners was made with `serve` alone and never suspends.
#[test]
fn how_a_runner_was_made_to_suspend_is_read_from_its_containers_command() {
    let made_with = |runner: Runner| {
        let args = runner.create_args(std::path::Path::new(SECCOMP_AT));
        let mut inspected = inspected();
        inspected[0]["Config"]["Cmd"] = serde_json::json!(args[args.len() - 2..]);
        made_suspending(&inspected)
    };
    let secs = std::time::Duration::from_secs;
    assert_eq!(
        made_with(runner()),
        Some(MadeSuspending::After(SUSPEND_AFTER))
    );
    assert_eq!(
        made_with(runner().suspending_after(secs(90 * 60))),
        Some(MadeSuspending::After(secs(90 * 60)))
    );
    let with_cmd = |cmd: serde_json::Value| {
        let mut inspected = inspected();
        inspected[0]["Config"]["Cmd"] = cmd;
        made_suspending(&inspected)
    };
    assert_eq!(
        with_cmd(serde_json::json!(["serve"])),
        Some(MadeSuspending::Never)
    );
    // What purlis cannot read as a runner's command says nothing.
    assert_eq!(with_cmd(serde_json::Value::Null), None);
    assert_eq!(with_cmd(serde_json::json!(["sh"])), None);
    assert_eq!(
        with_cmd(serde_json::json!(["serve", "--suspends-unlinked=soon"])),
        None
    );
    // A time `purlis serve` refuses, outside a pool's bounds, is not a time it suspends after.
    for refused in ["30s", "721h"] {
        assert_eq!(
            with_cmd(serde_json::json!([
                "serve",
                format!("--suspends-unlinked={refused}")
            ])),
            None,
            "{refused}"
        );
    }
    assert_eq!(
        with_cmd(serde_json::json!(["serve", "--suspends-unlinked=720h"])),
        Some(MadeSuspending::After(MOST_SUSPEND_AFTER))
    );
}

#[test]
fn a_pools_time_before_its_runner_suspends_is_a_minute_to_30_days() {
    let secs = std::time::Duration::from_secs;
    assert!(suspend_after(secs(59)).is_err());
    assert!(suspend_after(secs(60)).is_ok());
    assert!(suspend_after(secs(30 * 24 * 60 * 60)).is_ok());
    assert!(suspend_after(secs(30 * 24 * 60 * 60 + 1)).is_err());
}

// The host is linked on macOS and Linux alone.
#[cfg(unix)]
#[test]
fn a_pools_runner_suspends_after_the_hosts_own_day_by_default() {
    assert_eq!(SUSPEND_AFTER, purlis_host::UNLINKED_FOR);
}

#[test]
fn a_runner_container_holds_its_home_on_a_volume_of_its_own_and_no_folder_of_this_machine() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    let mounts: Vec<&String> = args
        .windows(2)
        .filter(|w| w[0] == "--mount")
        .map(|w| &w[1])
        .collect();
    assert_eq!(
        mounts,
        ["type=volume,source=purlis-runner-first-home,target=/home/purlis"]
    );
    assert!(!args.iter().any(|a| a == "-v" || a == "--volume"));
}

/// The `purlis` whose holding of namespaces the check asks is the one that serves, whatever the
/// image's entrypoint, under the runtime's init (#3702).
#[test]
fn a_runner_container_serves_the_purlis_the_check_asks_under_the_runtimes_init() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    assert!(has_pair(&args, "--entrypoint", PURLIS), "{args:?}");
    assert!(args.iter().any(|a| a == "--init"), "{args:?}");
    let at = args
        .iter()
        .position(|a| a == image().as_str())
        .expect("the image");
    assert!(
        args.iter().position(|a| a == "--entrypoint").unwrap() < at,
        "a flag of the run, not the program's"
    );
    assert_eq!(args[at + 1], "serve");
}

#[test]
fn a_runner_container_has_a_read_only_root_and_a_tmp_that_runs_no_program() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    assert!(args.iter().any(|a| a == "--read-only"), "{args:?}");
    assert!(
        has_pair(&args, "--tmpfs", "/tmp:rw,nosuid,nodev,noexec,size=1024m"),
        "{args:?}"
    );
}

#[test]
fn a_runner_container_is_held_to_its_pools_limits_or_the_defaults() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    for (flag, value) in [
        ("--cpus", "2"),
        ("--memory", "4096m"),
        ("--memory-swap", "4096m"),
        ("--pids-limit", "1024"),
        // A quarter of its memory, for the browser engine's shared memory (#3298).
        ("--shm-size", "1024m"),
    ] {
        assert!(has_pair(&args, flag, value), "{flag} {value}: {args:?}");
    }
    let limits = Limits::new(1500, 8192, 256, 512).unwrap();
    let limited = runner().limited(limits);
    let args = limited.create_args(std::path::Path::new(SECCOMP_AT));
    for (flag, value) in [
        ("--cpus", "1.500"),
        ("--memory", "8192m"),
        ("--memory-swap", "8192m"),
        ("--pids-limit", "256"),
        ("--tmpfs", "/tmp:rw,nosuid,nodev,noexec,size=512m"),
        ("--shm-size", "2048m"),
    ] {
        assert!(has_pair(&args, flag, value), "{flag} {value}: {args:?}");
    }
    // The check holds the container to the limits it was made with.
    let made = Made {
        container: ContainerId::new(ID).unwrap(),
        runner: limited,
    };
    assert!(check(&inspected(), &made).is_err());
    let held = with(|c| {
        c["HostConfig"]["NanoCpus"] = 1_500_000_000u64.into();
        c["HostConfig"]["Memory"] = 8_589_934_592u64.into();
        c["HostConfig"]["MemorySwap"] = 8_589_934_592u64.into();
        c["HostConfig"]["PidsLimit"] = 256.into();
        c["HostConfig"]["Tmpfs"] =
            serde_json::json!({ "/tmp": "rw,nosuid,nodev,noexec,size=512m" });
    });
    assert_eq!(check(&held, &made), Ok(()));
}

#[test]
fn a_pools_limits_leave_a_runner_room_to_start_a_chat() {
    assert!(Limits::new(2000, 4096, 1024, 1024).is_ok());
    assert!(Limits::new(10, 512, 64, 512).is_ok(), "the least of each");
    for (cpus, memory, pids, tmp) in [
        (0, 4096, 1024, 1024),
        (9, 4096, 1024, 1024),
        (2000, 256, 1024, 128),
        (2000, 4096, 8, 1024),
        (2000, 4096, 1024, 0),
        (2000, 4096, 1024, 8192),
    ] {
        assert!(
            Limits::new(cpus, memory, pids, tmp).is_err(),
            "{cpus} {memory} {pids} {tmp} was taken"
        );
    }
}

#[test]
fn a_runner_container_is_named_and_labelled_as_the_pools() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    assert!(has_pair(&args, "--name", "purlis-runner-first"), "{args:?}");
    assert!(
        has_pair(&args, "--label", "purlis.runner=first"),
        "{args:?}"
    );
    assert!(args.iter().any(|a| a == "--detach"));
}

#[test]
fn an_image_named_by_a_tag_is_refused() {
    for refused in [
        "ghcr.io/purlis/purlis-runner:main",
        "ghcr.io/purlis/purlis-runner",
        "ghcr.io/purlis/purlis-runner@sha256:abc",
        "ghcr.io/purlis/purlis-runner:main@sha256:ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789",
        "-v/:/host@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "",
    ] {
        assert!(Image::pinned(refused).is_err(), "{refused} was taken");
    }
}

#[test]
fn an_image_with_a_tag_beside_its_digest_is_taken_by_the_digest() {
    let image = Image::pinned(&format!("localhost:5000/team/runner:v1@{DIGEST}")).unwrap();
    assert_eq!(
        image.as_str(),
        format!("localhost:5000/team/runner:v1@{DIGEST}")
    );
}

#[test]
fn root_is_refused_as_a_runners_user() {
    assert!(User::new(0, 10001).is_err());
    assert!(User::new(10001, 0).is_err());
}

#[test]
fn a_runner_name_that_is_not_lower_case_letters_digits_and_dashes_is_refused() {
    for refused in [
        "",
        "-x",
        "x-",
        "First",
        "a b",
        "a/b",
        "a.b",
        &"x".repeat(50),
    ] {
        assert!(
            Runner::new(
                refused,
                image(),
                User::new(10001, 10001).unwrap(),
                "/home/purlis"
            )
            .is_err(),
            "{refused:?} was taken"
        );
    }
}

#[test]
fn a_home_that_is_not_an_absolute_plain_path_is_refused() {
    for refused in ["", "home", "/home/../etc", "/home/a,b", "/home/a=b", "/"] {
        assert!(
            Runner::new("first", image(), User::new(10001, 10001).unwrap(), refused).is_err(),
            "{refused:?} was taken"
        );
    }
}

pub(crate) const ID: &str = "bedaed78395a1217511b3b656d2e4d5d3b9f279c0c7270290596f86688c01fe4";

pub(crate) fn made() -> Made {
    Made {
        container: ContainerId::new(ID).unwrap(),
        runner: runner(),
    }
}

/// What `docker inspect` printed for a container made by [`Runner::create_args`] (Docker
/// 29.8, 2026-10-17; the limits, read-only root and `/tmp` measured 2026-10-18), cut to the
/// fields the check reads and a few beside them.
pub(crate) fn inspected() -> serde_json::Value {
    serde_json::json!([{
        "Id": ID,
        "State": { "Running": true },
        "Image": DIGEST,
        "AppArmorProfile": "",
        "ProcessLabel": "",
        "MountLabel": "",
        "HostConfig": {
            "Privileged": false,
            "SecurityOpt": ["no-new-privileges", runners_seccomp()],
            "CapAdd": null,
            "CapDrop": ["ALL"],
            "NetworkMode": "bridge",
            "PidMode": "",
            "IpcMode": "private",
            "UTSMode": "",
            "UsernsMode": "",
            "CgroupnsMode": "private",
            "Devices": [],
            "DeviceRequests": null,
            "Binds": null,
            "VolumesFrom": null,
            "ReadonlyRootfs": true,
            "Tmpfs": { "/tmp": "rw,nosuid,nodev,noexec,size=1024m" },
            "NanoCpus": 2_000_000_000u64,
            "Memory": 4_294_967_296u64,
            "MemorySwap": 4_294_967_296u64,
            "PidsLimit": 1024,
            "OomKillDisable": null,
            "Runtime": "runc",
            "PortBindings": {},
            "PublishAllPorts": false
        },
        "NetworkSettings": { "Networks": { "bridge": {} } },
        "Mounts": [{
            "Type": "volume",
            "Name": "purlis-runner-first-home",
            "Destination": "/home/purlis",
            "Driver": "local",
            "RW": true
        }],
        "Config": {
            "User": "10001:10001",
            "Image": format!("ghcr.io/purlis/purlis-runner@{DIGEST}"),
            "Labels": { "purlis.runner": "first" }
        }
    }])
}

fn with(change: impl FnOnce(&mut serde_json::Value)) -> serde_json::Value {
    let mut inspected = inspected();
    change(&mut inspected[0]);
    inspected
}

#[test]
fn a_container_confined_as_it_was_made_passes_the_check() {
    assert_eq!(check(&inspected(), &made()), Ok(()));
}

/// One way a container differs from how it was made.
type Change = Box<dyn Fn(&mut serde_json::Value)>;

#[test]
fn a_container_that_is_not_confined_as_it_was_made_is_refused() {
    let cases: Vec<(&str, Change)> = vec![
        (
            "privileged",
            Box::new(|c| c["HostConfig"]["Privileged"] = true.into()),
        ),
        (
            "seccomp off",
            Box::new(|c| {
                c["HostConfig"]["SecurityOpt"] =
                    serde_json::json!(["no-new-privileges", "seccomp=unconfined"])
            }),
        ),
        (
            "a seccomp profile of its own",
            Box::new(|c| {
                c["HostConfig"]["SecurityOpt"] = serde_json::json!([
                    "no-new-privileges",
                    "seccomp={\"defaultAction\":\"SCMP_ACT_ALLOW\"}"
                ])
            }),
        ),
        (
            "apparmor off",
            Box::new(|c| {
                c["HostConfig"]["SecurityOpt"] = serde_json::json!([
                    "no-new-privileges",
                    "apparmor=unconfined",
                    runners_seccomp()
                ])
            }),
        ),
        (
            "apparmor off, read from the profile",
            Box::new(|c| c["AppArmorProfile"] = "unconfined".into()),
        ),
        (
            "labels off",
            Box::new(|c| {
                c["HostConfig"]["SecurityOpt"] =
                    serde_json::json!(["no-new-privileges", "label=disable", runners_seccomp()])
            }),
        ),
        (
            "new privileges",
            Box::new(|c| c["HostConfig"]["SecurityOpt"] = serde_json::json!([])),
        ),
        (
            "a capability added",
            Box::new(|c| c["HostConfig"]["CapAdd"] = serde_json::json!(["SYS_ADMIN"])),
        ),
        (
            "capabilities kept",
            Box::new(|c| c["HostConfig"]["CapDrop"] = serde_json::json!(["NET_RAW"])),
        ),
        (
            "the machine's network",
            Box::new(|c| c["HostConfig"]["NetworkMode"] = "host".into()),
        ),
        (
            "another container's network",
            Box::new(|c| c["HostConfig"]["NetworkMode"] = "container:abc".into()),
        ),
        (
            "the machine's processes",
            Box::new(|c| c["HostConfig"]["PidMode"] = "host".into()),
        ),
        (
            "another container's processes",
            Box::new(|c| c["HostConfig"]["PidMode"] = "container:abc".into()),
        ),
        (
            "the machine's shared memory",
            Box::new(|c| c["HostConfig"]["IpcMode"] = "host".into()),
        ),
        (
            "the machine's host name",
            Box::new(|c| c["HostConfig"]["UTSMode"] = "host".into()),
        ),
        (
            "the machine's users",
            Box::new(|c| c["HostConfig"]["UsernsMode"] = "host".into()),
        ),
        (
            "the machine's cgroups",
            Box::new(|c| c["HostConfig"]["CgroupnsMode"] = "host".into()),
        ),
        (
            "a device",
            Box::new(|c| {
                c["HostConfig"]["Devices"] = serde_json::json!([{"PathOnHost": "/dev/kvm"}])
            }),
        ),
        (
            "a GPU",
            Box::new(|c| {
                c["HostConfig"]["DeviceRequests"] = serde_json::json!([{"Driver": "nvidia"}])
            }),
        ),
        (
            "another container's volumes",
            Box::new(|c| c["HostConfig"]["VolumesFrom"] = serde_json::json!(["abc"])),
        ),
        (
            "another runtime",
            Box::new(|c| c["HostConfig"]["Runtime"] = "sysbox-runc".into()),
        ),
        (
            "a folder of this machine",
            Box::new(
                |c| c["Mounts"] = serde_json::json!([{"Type": "bind", "Source": "/var/run/docker.sock", "Destination": "/var/run/docker.sock", "RW": true}]),
            ),
        ),
        (
            "a second volume",
            Box::new(|c| {
                c["Mounts"].as_array_mut().unwrap().push(serde_json::json!({"Type": "volume", "Name": "other", "Destination": "/data", "RW": true}))
            }),
        ),
        (
            "another volume as its home",
            Box::new(|c| c["Mounts"][0]["Name"] = "purlis-runner-second-home".into()),
        ),
        ("root", Box::new(|c| c["Config"]["User"] = "0:0".into())),
        (
            "root by name",
            Box::new(|c| c["Config"]["User"] = "root".into()),
        ),
        (
            "the image's own user",
            Box::new(|c| c["Config"]["User"] = "".into()),
        ),
        (
            "another user",
            Box::new(|c| c["Config"]["User"] = "10002:10002".into()),
        ),
        (
            "another image",
            Box::new(|c| c["Config"]["Image"] = "ghcr.io/purlis/purlis-runner:main".into()),
        ),
        (
            "another runner's label",
            Box::new(|c| c["Config"]["Labels"]["purlis.runner"] = "second".into()),
        ),
        (
            "no label",
            Box::new(|c| c["Config"]["Labels"] = serde_json::json!({})),
        ),
        (
            "another container",
            Box::new(|c| c["Id"] = "0".repeat(64).into()),
        ),
        (
            "stopped",
            Box::new(|c| c["State"]["Running"] = false.into()),
        ),
        (
            "a field missing",
            Box::new(|c| {
                c["HostConfig"]
                    .as_object_mut()
                    .unwrap()
                    .remove("Privileged");
            }),
        ),
        (
            "a field of another shape",
            Box::new(|c| c["HostConfig"]["SecurityOpt"] = "no-new-privileges".into()),
        ),
        (
            "a port of this machine",
            Box::new(|c| {
                c["HostConfig"]["PortBindings"] =
                    serde_json::json!({ "22/tcp": [{ "HostIp": "", "HostPort": "2222" }] })
            }),
        ),
        (
            "every port published",
            Box::new(|c| c["HostConfig"]["PublishAllPorts"] = true.into()),
        ),
        (
            "a second network",
            Box::new(|c| {
                c["NetworkSettings"]["Networks"] = serde_json::json!({ "bridge": {}, "team": {} })
            }),
        ),
        (
            "another network",
            Box::new(|c| c["NetworkSettings"]["Networks"] = serde_json::json!({ "team": {} })),
        ),
        (
            "a memory-backed folder",
            Box::new(|c| c["HostConfig"]["Tmpfs"] = serde_json::json!({ "/run": "" })),
        ),
        (
            "a memory-backed folder beside its /tmp",
            Box::new(|c| {
                c["HostConfig"]["Tmpfs"] =
                    serde_json::json!({ "/tmp": "rw,nosuid,nodev,noexec,size=1024m", "/run": "" })
            }),
        ),
        (
            "a /tmp that may run programs",
            Box::new(|c| c["HostConfig"]["Tmpfs"] = serde_json::json!({ "/tmp": "rw,size=1024m" })),
        ),
        (
            "no /tmp of its own",
            Box::new(|c| c["HostConfig"]["Tmpfs"] = serde_json::Value::Null),
        ),
        (
            "a writable root",
            Box::new(|c| c["HostConfig"]["ReadonlyRootfs"] = false.into()),
        ),
        (
            "no CPU limit",
            Box::new(|c| c["HostConfig"]["NanoCpus"] = 0.into()),
        ),
        (
            "no memory limit",
            Box::new(|c| c["HostConfig"]["Memory"] = 0.into()),
        ),
        (
            "swap without end",
            Box::new(|c| c["HostConfig"]["MemorySwap"] = (-1).into()),
        ),
        (
            "no process limit",
            Box::new(|c| c["HostConfig"]["PidsLimit"] = serde_json::Value::Null),
        ),
        (
            "a process limit of none",
            Box::new(|c| c["HostConfig"]["PidsLimit"] = 0.into()),
        ),
        (
            "the out-of-memory killer turned off",
            Box::new(|c| c["HostConfig"]["OomKillDisable"] = true.into()),
        ),
        (
            "no word of the out-of-memory killer",
            Box::new(|c| {
                c["HostConfig"]
                    .as_object_mut()
                    .unwrap()
                    .remove("OomKillDisable");
            }),
        ),
        (
            "a kernel setting",
            Box::new(|c| {
                c["HostConfig"]["Sysctls"] = serde_json::json!({ "net.ipv4.ip_forward": "1" })
            }),
        ),
        (
            "a home on another driver",
            Box::new(|c| c["Mounts"][0]["Driver"] = "nfs".into()),
        ),
        (
            "shareable memory",
            Box::new(|c| c["HostConfig"]["IpcMode"] = "shareable".into()),
        ),
        (
            "a group added",
            Box::new(|c| c["HostConfig"]["GroupAdd"] = serde_json::json!(["docker"])),
        ),
        (
            "a device cgroup rule",
            Box::new(|c| c["HostConfig"]["DeviceCgroupRules"] = serde_json::json!(["c 1:3 mr"])),
        ),
        (
            "kept from the out-of-memory killer",
            Box::new(|c| c["HostConfig"]["OomScoreAdj"] = (-1000).into()),
        ),
        (
            "a cgroup parent of its own",
            Box::new(|c| c["HostConfig"]["CgroupParent"] = "/".into()),
        ),
        (
            "a larger /dev/shm",
            Box::new(|c| c["HostConfig"]["ShmSize"] = (8_u64 << 30).into()),
        ),
        (
            "an unmasked /proc",
            Box::new(|c| c["HostConfig"]["MaskedPaths"] = serde_json::json!([])),
        ),
        (
            "writable kernel paths",
            Box::new(|c| c["HostConfig"]["ReadonlyPaths"] = serde_json::json!([])),
        ),
        (
            "a field the check does not know",
            Box::new(|c| c["HostConfig"]["Frobnicate"] = true.into()),
        ),
    ];
    for (case, change) in cases {
        assert!(
            check(&with(|c| change(c)), &made()).is_err(),
            "{case} passed the check"
        );
    }
}

/// What Docker writes for the fields the check holds to their defaults, as a full `docker
/// inspect` prints them beside the fields the recorded hosts were cut to.
fn written_in_full(one: &mut serde_json::Value, made: &Made) {
    let shm = made.runner.limits.shm_mib() * 1024 * 1024;
    let host = &mut one["HostConfig"];
    host["GroupAdd"] = serde_json::Value::Null;
    host["DeviceCgroupRules"] = serde_json::Value::Null;
    host["OomScoreAdj"] = 0.into();
    host["CgroupParent"] = "".into();
    host["ShmSize"] = shm.into();
    host["Init"] = true.into();
    host["Ulimits"] = serde_json::json!([]);
    host["MaskedPaths"] = serde_json::json!(["/proc/kcore", "/proc/keys"]);
    host["ReadonlyPaths"] = serde_json::json!(["/proc/bus", "/proc/sys"]);
    host["LogConfig"] = serde_json::json!({"Type": "json-file", "Config": {}});
    host["RestartPolicy"] = serde_json::json!({"Name": "no", "MaximumRetryCount": 0});
}

#[test]
fn a_container_with_every_field_as_docker_writes_it_passes_the_check() {
    assert_eq!(
        check(&with(|one| written_in_full(one, &made())), &made()),
        Ok(())
    );
}

#[test]
fn a_podman_container_with_every_field_as_podman_writes_it_passes_the_check() {
    for host in ["podman-rootful", "podman-rootless"] {
        let mut full = recorded(host, "made");
        let made = made_as_recorded(&full);
        written_in_full(&mut full[0], &made);
        let config = &mut full[0]["HostConfig"];
        config["Cgroups"] = "default".into();
        config["CgroupManager"] = "systemd".into();
        config["CgroupParent"] = "machine.slice".into();
        config["CgroupConf"] = serde_json::Value::Null;
        config["Ulimits"] = serde_json::json!([
            {"Name": "RLIMIT_NOFILE", "Soft": 1_048_576, "Hard": 1_048_576},
            {"Name": "RLIMIT_NPROC", "Soft": 4_194_304, "Hard": 4_194_304}
        ]);
        let passed = checked_on_its_engine(host, &full);
        assert!(passed.is_ok(), "{host}: {passed:?}");
        for (what, field, value) in [
            ("no cgroup", "Cgroups", serde_json::json!("disabled")),
            (
                "a cgroup setting of its own",
                "CgroupConf",
                serde_json::json!({"memory.max": "max"}),
            ),
            (
                "a cgroup parent of its own",
                "CgroupParent",
                serde_json::json!("/"),
            ),
            (
                "kept from the out-of-memory killer",
                "OomScoreAdj",
                serde_json::json!(-1000),
            ),
        ] {
            let mut loosened = full.clone();
            loosened[0]["HostConfig"][field] = value;
            assert!(
                checked_on_its_engine(host, &loosened).is_err(),
                "{host}: {what} passed"
            );
        }
    }
}

#[test]
fn what_is_not_one_container_is_refused() {
    assert!(check(&serde_json::json!([]), &made()).is_err());
    assert!(check(&serde_json::json!({}), &made()).is_err());
    let mut two = inspected();
    two.as_array_mut().unwrap().push(inspected()[0].clone());
    assert!(check(&two, &made()).is_err());
}

#[test]
fn a_container_id_is_sixty_four_lower_case_hex() {
    assert!(ContainerId::new(ID).is_ok());
    for refused in [
        "",
        "bedaed78395a",
        "purlis-runner-first",
        &ID.to_uppercase(),
        &format!("-{}", &ID[1..]),
    ] {
        assert!(ContainerId::new(refused).is_err(), "{refused:?} was taken");
    }
}

#[test]
fn the_connector_runs_the_bridge_as_the_runners_user_and_group_in_the_container_it_pinned() {
    assert_eq!(
        made().connect_args(),
        ["exec", "-i", "--user", "10001:10001", ID, PURLIS, "bridge"]
    );
}

#[test]
fn pairing_runs_the_bridge_to_pair_as_the_runners_user_and_group_in_the_container_it_pinned() {
    assert_eq!(
        made().pair_args(),
        [
            "exec",
            "-i",
            "--user",
            "10001:10001",
            ID,
            PURLIS,
            "bridge",
            "--pair"
        ]
    );
}

/// A profile is signed in on the runner by the runner's own `purlis profile sign-in`, with a
/// terminal, as the runner's user and group in the container it pinned (#2049).
#[test]
fn a_profile_is_signed_in_on_the_runner_by_its_own_sign_in_in_the_container_it_pinned() {
    assert_eq!(
        made().sign_in_args("work", None),
        [
            "exec",
            "-it",
            "--user",
            "10001:10001",
            ID,
            PURLIS,
            "profile",
            "sign-in",
            "work"
        ]
    );
    assert_eq!(
        made().sign_in_args("chatgpt", Some("openai"))[7..],
        ["sign-in", "chatgpt", "--provider", "openai"]
    );
}

/// **A runner's sign-in check is read by the words `--check` writes** (#4046): signed in, not, or
/// that its harness cannot tell; anything else is the runner's own words.
#[test]
fn a_runners_sign_in_check_is_read_by_its_own_words() {
    use crate::profilestore::sign_in::Standing;
    for (printed, standing) in [
        ("'work' is signed in on runner-1\n", Standing::SignedIn),
        (
            "fetching claude 2.1.314\n'work' is signed in by Claude Code's own sign-in on r\n",
            Standing::SignedIn,
        ),
        (
            "'work' is not signed in on r: purlis profile sign-in work signs it in\n",
            Standing::SignedOut,
        ),
        (
            "its harness cannot tell whether 'work' is signed in on r; a chat on it starts\n",
            Standing::CannotTell,
        ),
    ] {
        assert_eq!(standing_said("work", printed), Ok(standing), "{printed}");
    }
    let why = standing_said(
        "work",
        "purlis: this machine has no profile named 'work'.\n",
    );
    assert_eq!(
        why,
        Err("the runner says: purlis: this machine has no profile named 'work'.".to_owned())
    );
    // Another profile's words are not this one's.
    assert!(standing_said("work", "'workshop' is signed in on r\n").is_err());
}

/// **A runner's check is read by how it exited, whatever its words say** (#4113).
#[test]
fn a_runners_sign_in_check_is_read_by_its_status_not_its_words() {
    use crate::profilestore::sign_in::{Standing, check_exit};
    let reworded = "reworded in some later purlis\n";
    for (status, standing) in [
        (check_exit::SIGNED_OUT, Some(Standing::SignedOut)),
        (check_exit::CANNOT_TELL, Some(Standing::CannotTell)),
        (check_exit::FETCHING, Some(Standing::Fetching)),
        (check_exit::NOT_KEPT, None),
    ] {
        assert_eq!(
            standing_answered("work", Some(i32::from(status)), reworded),
            Ok(standing),
            "{status}"
        );
    }
    assert_eq!(
        standing_answered("work", Some(0), reworded),
        Ok(Some(Standing::SignedIn))
    );
    // A status that is no answer, and nothing said, stay refusals.
    assert!(standing_answered("work", Some(1), reworded).is_err());
    assert!(standing_answered("work", Some(125), reworded).is_err());
    assert!(standing_answered("work", None, reworded).is_err());
    assert!(standing_answered("work", Some(0), " \n").is_err());
}

/// **A purlis before those statuses is still read by its words** (#4113): it exits 0 for an
/// answer that is not signed in, and 1 for signed out and for a refusal alike.
#[test]
fn a_runner_too_old_for_the_statuses_is_read_by_its_words() {
    use crate::profilestore::sign_in::Standing;
    for (status, printed, standing) in [
        (0, "'work' is signed in on r\n", Standing::SignedIn),
        (
            0,
            "its harness cannot tell whether 'work' is signed in on r; a chat on it starts\n",
            Standing::CannotTell,
        ),
        (
            0,
            "its harness is still being fetched on r, so it cannot yet say whether 'work' is \
             signed in; purlis profile sign-in work signs it in\n",
            Standing::Fetching,
        ),
        (
            1,
            "'work' is not signed in on r: purlis profile sign-in work signs it in\n",
            Standing::SignedOut,
        ),
    ] {
        assert_eq!(
            standing_answered("work", Some(status), printed),
            Ok(Some(standing)),
            "{printed}"
        );
    }
    assert!(standing_answered("work", Some(1), "purlis: no profile named 'work'.\n").is_err());
}

/// **A plan's driven sign-in names its browser flow**, which has no list to answer, and the
/// fallback where the browser's answer cannot reach the runner names its device-code flow in a
/// terminal the person drives, as does the terminal a login restarts in (#4044).
#[test]
fn a_sign_in_on_a_runner_names_the_flow_it_runs() {
    let driven = made().sign_in_args_by(Typed::Driven, "chatgpt", Some("openai"));
    assert_eq!(driven[1], "-i");
    assert!(driven.windows(2).any(|words| words == ["--way", "browser"]));

    let device = made().sign_in_args_by(Typed::DeviceInATerminal, "fast", None);
    assert_eq!(device[1], "-it");
    assert!(device.windows(2).any(|words| words == ["--way", "device"]));

    // The terminal a login restarts in when purlis cannot follow it, by its device-code flow.
    let size = crate::engine::Size {
        columns: 100,
        rows: 30,
    };
    let restarted = made().sign_in_args_by(Typed::DeviceInOwnTerminal(size), "fast", None);
    assert_eq!(restarted[1], "-i");
    assert!(
        restarted
            .windows(2)
            .any(|words| words == ["--way", "device"])
    );
    assert_eq!(
        restarted[restarted.len() - 2..],
        ["--in-own-terminal", "100x30"]
    );

    assert!(
        !made()
            .sign_in_args_by(Typed::Driven, "work", None)
            .contains(&"--way".to_owned())
    );
    // Copilot's login shows its device code by default, so a runner before #4044, which knows no
    // `--way`, still signs it in.
    assert!(
        !made()
            .sign_in_args_by(Typed::Driven, "open", Some("github-copilot"))
            .contains(&"--way".to_owned())
    );
}

/// **A sign-in purlis drives runs with pipes, never a terminal** (#4042): the same runner's own
/// `purlis profile sign-in`, as the same user in the same container, with `-i` alone.
#[test]
fn a_driven_sign_in_runs_the_same_sign_in_with_pipes() {
    let driven = made().sign_in_args_by(Typed::Driven, "work", None);

    assert_eq!(driven[1], "-i");
    let (ends, same) = driven.split_last().expect("words");
    assert_eq!(ends, "--until-input-ends");
    assert_eq!(same[2..], made().sign_in_args("work", None)[2..]);
}

/// **A login the person drives in the window's terminal crosses pipes too** (#4043), so it ends
/// with its input as a driven one does; a terminal `docker exec` makes would not end.
#[test]
fn a_terminal_in_the_window_is_the_runners_own_carried_over_pipes() {
    let size = crate::engine::Size {
        columns: 100,
        rows: 30,
    };
    let terminal = made().sign_in_args_by(Typed::InOwnTerminal(size), "work", None);

    assert_eq!(terminal[1], "-i");
    assert_eq!(
        terminal[terminal.len() - 2..],
        ["--in-own-terminal", "100x30"]
    );
}

/// **Open in terminal stays the harness's own login in a terminal the person drives** (#4043):
/// nothing stands between, and no input closing ends it.
#[test]
fn a_sign_in_typed_into_a_shell_is_left_to_the_person() {
    let typed = made().sign_in_args("work", None);

    assert_eq!(typed[1], "-it");
    assert!(!typed.iter().any(|word| word == "--until-input-ends"));
}

/// **Sign out is the runner's own**, as the same user in the same container.
#[test]
fn signing_out_runs_the_runners_own_sign_out() {
    let args = made().sign_out_args("work");

    assert_eq!(args[args.len() - 3..], ["profile", "sign-out", "work"]);
    assert_eq!(args[1..4], made().version_args()[1..4]);
}

/// **The line a sign-in on a pool's runner types reads none of the person's Docker settings**
/// (#2049): it runs `docker` by its path through `/usr/bin/env`, with Docker's settings a folder
/// of purlis's own (`--config` and `DOCKER_CONFIG`), plugin hooks off, no context, the engine
/// on the line, and the container by its id.
#[test]
fn a_sign_in_on_a_runner_runs_docker_with_settings_of_purliss_own_and_no_hooks() {
    let line = Docker::at("/usr/local/bin/docker")
        .sign_in_login(
            &made(),
            std::path::Path::new("/var/run/docker.sock"),
            std::path::Path::new("/data/purlis/docker-settings/sign-in"),
            "work",
            None,
        )
        .unwrap()
        .line()
        .unwrap();

    assert_eq!(
        line,
        format!(
            "/usr/bin/env -u DOCKER_CONTEXT -u CONTAINER_CONNECTION \
             DOCKER_CONFIG=/data/purlis/docker-settings/sign-in \
             DOCKER_CLI_HOOKS=false /usr/local/bin/docker --config \
             /data/purlis/docker-settings/sign-in --host unix:///var/run/docker.sock exec -it \
             --user 10001:10001 {ID} {PURLIS} profile sign-in work\n"
        )
    );
}

/// The settings that line names hold nothing of the person's: a `config.json` of `{}`, in a
/// folder of this user's alone, which a sweep of the runs' copies leaves.
#[test]
fn the_settings_a_sign_in_names_are_an_empty_config_of_purliss_own() {
    let dir = tempfile::tempdir().unwrap();
    let settings_in = dir.path().join(settings::DIR);

    let folder = settings::for_a_sign_in(&settings_in).unwrap();

    assert_eq!(folder, settings_in.join(settings::SIGN_IN));
    assert_eq!(
        std::fs::read_to_string(folder.join("config.json")).unwrap(),
        "{}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(365 * 24 * 3600);
    assert_eq!(settings::sweep(&settings_in, later), 0);
    assert!(folder.join("config.json").exists());
}

/// A stand-in for `docker`: a script that logs each call's words and answers from the files
/// of its folder: `run` with `id`, `container inspect` with `inspect`, `volume inspect` with
/// `volume`, `volume ls` with `volumes`, `info` with `info`, `image inspect` with `image`, and
/// `exec` with `paired`, after keeping its standard input, `container logs` with `logs` on its
/// standard output and `logs-said` on its standard error, and `container ls` with
/// `containers`; `run --rm … --version` with `version`; `run --rm --entrypoint df …` with
/// `free` on its standard output, `free-said` on its standard error and the code `free-exit`
/// holds; `run` fails where `run-fails` is there. `container rm` and `volume rm` exit
/// with what `rm-fails-container` or `rm-fails-volume` holds, else what `rm-fails` holds, 0
/// when there is none. `inspect-once`, where it is there, answers one `container inspect` first.
pub(crate) struct FakeDocker {
    dir: tempfile::TempDir,
}

impl FakeDocker {
    pub(crate) fn new(inspect: &serde_json::Value) -> FakeDocker {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).display().to_string();
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> '{log}'\ncase \"$*\" in *_no-namespaces*) \
             prev=; for a in \"$@\"; do [ \"$prev\" = --cidfile ] && echo {probe} > \"$a\"; \
             prev=$a; done; \
             exit \"$(cat '{holds}' 2>/dev/null || echo 0)\" ;; esac\ncase \"$*\" in *'--entrypoint df '*) cat '{free}' 2>/dev/null; cat '{free}-said' >&2 2>/dev/null; \
             exit \"$(cat '{free}-exit' 2>/dev/null || echo 0)\" ;; esac\n\
             case \"$1 $2\" in\n  \
             'run --rm') case \"$*\" in *' --version') cat '{version}' 2>/dev/null; exit 0 ;; esac; \
             [ -f '{copy_fails}' ] && \
             {{ echo 'cp: cannot open' >&2; exit 1; }}; [ -f '{during_run}' ] && sh '{during_run}'; \
             cat '{conversations}' 2>/dev/null; true ;;\n  \
             'run '*) [ -f '{run_fails}' ] && \
             {{ echo 'the runtime refused it' >&2; exit 125; }}; cat '{id}' ;;\n  \
             'pause '*) [ -f '{pause_fails}' ] && {{ echo 'cannot pause' >&2; exit 1; }}; true ;;\n  \
             'container inspect') if [ -f '{inspect}-once' ]; then cat '{inspect}-once'; rm '{inspect}-once'; \
             else cat '{inspect}'; fi ;;\n  \
             'container logs') cat '{logs}' 2>/dev/null; cat '{logs}-said' >&2 2>/dev/null; true ;;\n  \
             'volume inspect') cat '{volume}' ;;\n  \
             'volume ls') cat '{volumes}' 2>/dev/null || true ;;\n  \
             'info '*) case \"$*\" in *.ID*) cat '{engine}' 2>/dev/null || true ;; \
             *) cat '{info}' ;; esac ;;\n  \
             'system df') cat '{df}' ;;\n  \
             'image inspect') cat '{image}' ;;\n  \
             'exec '*) cat > '{input}'; cat '{paired}' ;;\n  \
             'container ls') case \"$*\" in *volume=*) cat '{containers}-mounting' 2>/dev/null || true ;; *--no-trunc*.ID*) cat '{containers}-full' 2>/dev/null || true ;; \
             *.ID*) cut -c1-12,65- '{containers}-full' 2>/dev/null || true ;; \
             *) cat '{containers}' 2>/dev/null || true ;; esac ;;\n  \
             *' rm') code=$(cat '{rm_fails}'-\"$1\" 2>/dev/null || cat '{rm_fails}' 2>/dev/null || echo 0); \
             [ \"$code\" = 0 ] && rm -f \"$(dirname '{log}')/$1s\" \"$(dirname '{log}')/$1s-full\"; exit $code ;;\nesac\n",
            log = at("log"),
            id = at("id"),
            inspect = at("inspect"),
            volume = at("volume"),
            logs = at("logs"),
            volumes = at("volumes"),
            info = at("info"),
            engine = at("engine"),
            df = at("df"),
            image = at("image"),
            input = at("input"),
            paired = at("paired"),
            rm_fails = at("rm-fails"),
            run_fails = at("run-fails"),
            pause_fails = at("pause-fails"),
            copy_fails = at("copy-fails"),
            containers = at("containers"),
            holds = at("holds"),
            conversations = at("conversations"),
            during_run = at("during-run"),
            version = at("version"),
            free = at("free"),
            probe = PROBE_ID,
        );
        stand_in::program(dir.path(), "docker", &script);
        let fake = FakeDocker { dir };
        fake.set("id", &format!("{ID}\n"));
        fake.set("inspect", &inspect.to_string());
        fake.set(
            "volume",
            r#"[{"Name":"purlis-runner-first-home","Driver":"local","Options":null,"Labels":null}]"#,
        );
        fake.set(
            "info",
            r#"["name=seccomp,profile=builtin","name=cgroupns"]"#,
        );
        fake.set("version", "purlis 0.5.1 (release profile)\n");
        fake
    }

    pub(crate) fn docker(&self) -> Docker {
        Docker::at(self.dir.path().join("docker"))
            .with_settings_in(self.dir.path().join("settings"))
    }

    pub(crate) fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    pub(crate) fn file_path(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(name)
    }

    pub(crate) fn set(&self, name: &str, text: &str) {
        std::fs::write(self.dir.path().join(name), text).unwrap();
    }

    /// Each read or copy of conversations runs [`CONVERSATIONS`] itself from now on, over the
    /// folders `homes` names for the volumes it mounts, and prints what that says.
    #[cfg(unix)]
    pub(crate) fn has_homes(&self, homes: &[(&str, &std::path::Path)]) {
        self.set("script", CONVERSATIONS);
        self.set("script-files", CONVERSATION_FILES);
        let at = |name: &str| self.file_path(name).display().to_string();
        let mounted = |target: &str| {
            homes
                .iter()
                .map(|(volume, home)| {
                    let home = home.canonicalize().unwrap();
                    format!(
                        "case \"$ran\" in *'source={volume},target={target}'*) echo '{}' ;; esac\n",
                        home.display()
                    )
                })
                .collect::<String>()
        };
        let places = CONVERSATIONS_IN_A_RUNNER_HOME
            .map(|place| format!("'{place}'"))
            .join(" ");
        let run = format!(
            "ran=$(grep '^run --rm ' '{log}' | tail -n 1)\n\
             from=$(\n{from})\n\
             to=$(\n{to})\n\
             mode=bring\n\
             [ -n \"$to\" ] || {{ mode=seen; to=-; }}\n\
             /bin/sh -c \"$(cat '{script}')\" sh \"$(cat '{script}-files')\" \
             \"$mode\" \"$from\" \"$to\" {places} > '{said}'\n",
            log = at("log"),
            from = mounted("/from"),
            to = mounted("/to"),
            script = at("script"),
            said = at("conversations"),
        );
        self.set("during-run", &run);
    }
}

/// **A Podman on another machine reads the runner's profile there** (#6269): Podman's client
/// sends the profile's path, not its contents, and the engine reads it on its own machine. So the
/// profile is kept there first, over the pinned SSH, in a folder of its own beside the engine's
/// socket, the run names that path, and the folder is removed once the run has read it.
#[test]
fn a_podman_on_another_machine_is_given_the_runners_profile_there() {
    let fake = FakeDocker::new(&inspected());
    let there = "/run/user/1000/podman/purlis-kept.Ab12Cd34";
    let ssh_dir = tempfile::tempdir().unwrap();
    let at = |name: &str| ssh_dir.path().join(name).display().to_string();
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{log}'\ncase \"$*\" in *mktemp*) cat > '{given}'; \
         echo '{answers}{there}/{SECCOMP_FILE}' ;; esac\n",
        answers = crate::sshroute::ANSWERS,
        log = at("log"),
        given = at("given"),
    );
    stand_in::program(ssh_dir.path(), "ssh", &script);
    let reach = crate::sshroute::Reach {
        ssh: ssh_dir.path().join("ssh"),
        route: crate::sshroute::Route::parse("ssh://me@build-box/run/user/1000/podman/podman.sock")
            .unwrap(),
        pool: "far".to_owned(),
        key: crate::sshroute::HostKey::parse(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
        )
        .unwrap(),
        settings_in: fake.file_path("settings"),
    };
    let _ = fake.docker().reaching(reach).make(&runner());
    let log = fake.file("log");
    let run = log
        .lines()
        .find(|line| line.starts_with("run --detach"))
        .unwrap_or_else(|| panic!("a run: {log}"));
    assert!(
        run.contains(&format!("seccomp={there}/{SECCOMP_FILE} ")),
        "the run names the profile kept there: {run}"
    );
    assert_eq!(
        std::fs::read_to_string(at("given")).unwrap_or_default(),
        SECCOMP_PROFILE,
        "the profile is given there as it is"
    );
    let ssh_log = std::fs::read_to_string(at("log")).unwrap_or_default();
    assert!(
        ssh_log.contains("mktemp -d -p /run/user/1000/podman purlis-kept.XXXXXXXX"),
        "kept beside the engine's socket: {ssh_log}"
    );
    assert!(
        ssh_log.contains(&format!("rm -rf -- {there}")),
        "the folder there is removed once the run has read it: {ssh_log}"
    );
}

#[test]
fn a_runner_is_not_made_on_a_home_volume_that_is_already_there() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "volumes",
        "purlis-runner-first-home-old\npurlis-runner-first-home\n",
    );
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("already there"), "{refused}");
    assert!(!fake.file("log").contains("run "), "{}", fake.file("log"));
}

#[test]
fn a_volume_whose_name_only_begins_like_the_homes_is_not_the_home() {
    let fake = FakeDocker::new(&inspected());
    fake.set("volumes", "purlis-runner-first-home-old\n");
    assert!(fake.docker().make(&runner()).is_ok());
}

#[test]
fn a_daemon_without_its_built_in_seccomp_profile_makes_no_runner() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "info",
        r#"["name=seccomp,profile=unconfined","name=cgroupns"]"#,
    );
    assert!(fake.docker().make(&runner()).is_err());
    assert!(!fake.file("log").contains("run "), "{}", fake.file("log"));
}

#[test]
fn the_daemons_seccomp_profile_must_be_its_built_in_one() {
    for passes in [
        serde_json::json!(["name=seccomp,profile=builtin", "name=cgroupns"]),
        serde_json::json!(["name=apparmor", "name=seccomp,profile=default"]),
    ] {
        assert_eq!(check_daemon(&passes), Ok(()), "{passes}");
    }
    for refused in [
        serde_json::json!(["name=seccomp,profile=unconfined"]),
        serde_json::json!(["name=seccomp,profile=/etc/docker/seccomp.json"]),
        serde_json::json!(["name=cgroupns"]),
        serde_json::json!([]),
        serde_json::json!([
            "name=seccomp,profile=builtin",
            "name=seccomp,profile=unconfined"
        ]),
        serde_json::json!(null),
        serde_json::json!("name=seccomp,profile=builtin"),
    ] {
        assert!(check_daemon(&refused).is_err(), "{refused} passed");
    }
}

#[test]
fn a_home_volume_must_be_dockers_own_with_no_options() {
    let volume = |driver: &str, options: serde_json::Value| serde_json::json!([{ "Name": "purlis-runner-first-home", "Driver": driver, "Options": options }]);
    assert_eq!(
        check_volume(&volume("local", serde_json::Value::Null), &made()),
        Ok(())
    );
    assert_eq!(
        check_volume(&volume("local", serde_json::json!({})), &made()),
        Ok(())
    );
    for refused in [
        volume(
            "local",
            serde_json::json!({ "type": "none", "o": "bind", "device": "/Users" }),
        ),
        volume("nfs", serde_json::Value::Null),
        serde_json::json!([{ "Name": "other", "Driver": "local", "Options": null }]),
        serde_json::json!([]),
    ] {
        assert!(check_volume(&refused, &made()).is_err(), "{refused} passed");
    }
}

#[test]
fn a_runner_whose_home_volume_was_made_with_options_is_removed() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "volume",
        r#"[{"Name":"purlis-runner-first-home","Driver":"local","Options":{"o":"bind","device":"/Users","type":"none"}}]"#,
    );
    assert!(fake.docker().make(&runner()).is_err());
    assert!(
        fake.file("log")
            .contains(&format!("container rm --force --volumes {ID}"))
    );
}

#[test]
fn a_container_whose_id_cannot_be_read_is_removed_by_its_name() {
    let fake = FakeDocker::new(&inspected());
    fake.set("id", "WARNING: something\n");
    assert!(fake.docker().make(&runner()).is_err());
    let log = fake.file("log");
    assert!(
        log.contains("container rm --force --volumes purlis-runner-first\n"),
        "{log}"
    );
    assert!(
        log.contains("volume rm --force purlis-runner-first-home"),
        "{log}"
    );
}

#[test]
fn a_removal_that_fails_is_said_with_the_refusal() {
    let fake = FakeDocker::new(&with(|c| c["HostConfig"]["Privileged"] = true.into()));
    fake.set("rm-fails", "1");
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("privileged"), "{refused}");
    assert!(refused.0.contains("could not all be removed"), "{refused}");
}

#[test]
fn a_pairing_that_prints_more_than_one_line_of_its_length_is_refused() {
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    let fake = FakeDocker::new(&inspected());
    fake.set("paired", &"x".repeat(5000));
    let desktop = Pinned {
        device: "01JA0DESKT0P00000000000000".into(),
        key: LinkKey::generate().unwrap().public(),
    };
    let refused = fake.docker().pair(&made(), &desktop).unwrap_err();
    assert!(refused.0.contains("printed more"), "{refused}");
    // #4281: fixed, why, and what to do instead.
    let fixed = purlis_session_protocol::fixedlimits::RUNNER_OUTPUT;
    assert!(refused.0.contains(&fixed.said()), "{refused}");
}

#[test]
fn a_runner_made_and_confined_as_it_should_be_is_handed_back_by_its_container_id() {
    let fake = FakeDocker::new(&inspected());
    let made = fake.docker().make(&runner()).unwrap();
    assert_eq!(made, self::made());
    let log = fake.file("log");
    assert!(
        log.contains("\nrun --detach --name purlis-runner-first"),
        "{log}"
    );
    assert!(log.contains(&format!("container inspect {ID}")), "{log}");
    assert!(!log.contains(" rm "), "{log}");
}

/// The runtime's own default profile is taken only for a runner made before #3410: one made
/// now that came up without the runner's profile is refused and removed with its volume.
#[test]
fn a_runner_made_now_on_the_runtimes_default_profile_is_refused_and_removed() {
    let fake = FakeDocker::new(&on_the_runtimes_default(inspected()));
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("seccomp"), "{refused}");
    let log = fake.file("log");
    assert!(
        log.contains(&format!("container rm --force --volumes {ID}")),
        "{log}"
    );
    // The same container, made before, is still linked.
    assert_eq!(fake.docker().check(&made()), Ok(()));
}

/// A container that stopped as it started: what Docker says of its end, and what its
/// `purlis serve` said, are read before it is removed, and the add says them (#6181).
fn stopped(exit_code: i64, oom_killed: bool, error: &str) -> serde_json::Value {
    with(|c| {
        c["State"] = serde_json::json!({
            "Running": false,
            "ExitCode": exit_code,
            "OOMKilled": oom_killed,
            "Error": error,
        })
    })
}

#[test]
fn a_runner_that_stops_as_it_starts_says_why_before_it_is_removed() {
    let fake = FakeDocker::new(&stopped(1, false, ""));
    fake.set("logs", "");
    fake.set(
        "logs-said",
        "purlis serve: starting\npurlis: the session host could not make its socket folder\n",
    );
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(
        refused.0.contains("stopped as soon as it started"),
        "{refused}"
    );
    assert!(refused.0.contains("exit code 1"), "{refused}");
    assert!(
        refused
            .0
            .contains("the session host could not make its socket folder"),
        "{refused}"
    );
    // The add took back what it made: nothing is left for the person to remove.
    assert!(!refused.0.contains("remove the runner"), "{refused}");
    let log = fake.file("log");
    let read = log.find("container logs --tail").expect(&log);
    let removed = log
        .find(&format!("container rm --force --volumes {ID}"))
        .expect(&log);
    assert!(read < removed, "{log}");
}

#[test]
fn a_runner_its_memory_limit_stopped_says_to_give_it_more() {
    let fake = FakeDocker::new(&stopped(137, true, ""));
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("ran out of memory"), "{refused}");
    assert!(refused.0.contains("more memory"), "{refused}");
}

#[test]
fn a_runner_docker_could_not_start_says_what_docker_said() {
    let fake = FakeDocker::new(&stopped(127, false, "exec format error"));
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("exec format error"), "{refused}");
}

#[test]
fn a_runner_refused_as_it_is_added_does_not_ask_to_be_removed() {
    let fake = FakeDocker::new(&with(|c| c["HostConfig"]["Privileged"] = true.into()));
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("privileged"), "{refused}");
    assert!(!refused.0.contains("remove the runner"), "{refused}");
    assert!(refused.0.contains("removed what it made"), "{refused}");
}

/// What `df -Pk /` prints in the runner image of a Docker with `available` kibibytes free.
fn free(available: u64) -> String {
    format!(
        "Filesystem     1024-blocks     Used Available Capacity Mounted on\n\
         overlay           61255652 61000000 {available}     100% /\n"
    )
}

/// What a person who is not a Docker expert is told of a full Docker disk (#6205): what it is,
/// and the steps that make room.
fn says_dockers_disk_is_full(said: &str) {
    assert!(said.contains("Docker's disk is full"), "{said}");
    assert!(said.contains("docker system df"), "{said}");
    assert!(said.contains("docker system prune"), "{said}");
    assert!(said.contains("Docker Desktop"), "{said}");
}

/// Whether the runner's own container was made: a `run` that is not a probe's `--rm`.
fn made_a_runner(log: &str) -> bool {
    log.lines()
        .any(|line| line.starts_with("run ") && !line.starts_with("run --rm"))
}

#[test]
fn an_add_on_a_docker_with_too_little_free_disk_is_refused_before_its_runner_is_made() {
    let fake = FakeDocker::new(&inspected());
    // 200 MiB free.
    fake.set("free", &free(204_800));
    let refused = fake.docker().make(&runner()).unwrap_err();
    says_dockers_disk_is_full(&refused.0);
    assert!(refused.0.contains("209 MB free"), "{refused}");
    let log = fake.file("log");
    assert!(!made_a_runner(&log), "{log}");
    assert!(!log.contains("_no-namespaces"), "{log}");
}

#[test]
fn an_add_on_a_docker_with_room_makes_its_runner() {
    let fake = FakeDocker::new(&inspected());
    // 20 GiB free.
    fake.set("free", &free(20 * 1024 * 1024));
    assert_eq!(
        fake.docker().make(&runner()).map(|made| made.container),
        Ok(made().container)
    );
    assert!(made_a_runner(&fake.file("log")));
}

#[test]
fn an_add_on_a_docker_that_cannot_say_its_free_disk_is_not_held_up() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "free-said",
        "exec: \"df\": executable file not found in $PATH\n",
    );
    fake.set("free-exit", "127");
    assert!(fake.docker().make(&runner()).is_ok());
    assert!(made_a_runner(&fake.file("log")));
}

#[test]
fn an_add_whose_image_cannot_be_written_for_a_full_disk_says_dockers_disk_is_full() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "free-said",
        "docker: failed to register layer: write /usr/lib/x86_64-linux-gnu/libLLVM.so.19: no \
         space left on device\n",
    );
    fake.set("free-exit", "125");
    let refused = fake.docker().make(&runner()).unwrap_err();
    says_dockers_disk_is_full(&refused.0);
    assert!(!made_a_runner(&fake.file("log")));
}

#[test]
fn a_runner_that_stops_as_it_starts_on_a_full_disk_says_dockers_disk_is_full() {
    let fake = FakeDocker::new(&stopped(1, false, ""));
    fake.set(
        "logs-said",
        "purlisd: the session host could not mint its credentials at \
         /home/purlis/.config/charter/charterd: No space left on device (os error 28)\n",
    );
    let refused = fake.docker().make(&runner()).unwrap_err();
    says_dockers_disk_is_full(&refused.0);
    // The runner's own words are still said, for whoever reads further.
    assert!(refused.0.contains("os error 28"), "{refused}");
}

#[test]
fn a_runner_that_stopped_later_on_a_full_disk_says_dockers_disk_is_full() {
    let fake = FakeDocker::new(&stopped(1, false, ""));
    fake.set(
        "logs-said",
        "purlis: no git hooks at /home/purlis/.local/share/dev.purlis.app/git-hooks (No space \
         left on device (os error 28))\n",
    );
    let said = fake.docker().stopped_on_a_full_disk(&made()).expect("said");
    says_dockers_disk_is_full(&said);
    assert!(said.contains("runner first"), "{said}");
}

#[test]
fn a_runner_that_stopped_for_another_reason_is_not_said_to_be_on_a_full_disk() {
    let fake = FakeDocker::new(&stopped(1, false, ""));
    fake.set("logs-said", "purlis serve: the port was taken\n");
    assert_eq!(fake.docker().stopped_on_a_full_disk(&made()), None);
}

#[test]
fn a_runner_that_suspended_itself_is_not_said_to_be_on_a_full_disk() {
    // A runner suspends itself by ending cleanly; what it wrote long before is not why.
    let fake = FakeDocker::new(&stopped(0, false, ""));
    fake.set("logs-said", "No space left on device (os error 28)\n");
    assert_eq!(fake.docker().stopped_on_a_full_disk(&made()), None);
}

#[test]
fn a_running_runner_is_not_said_to_be_on_a_full_disk() {
    let fake = FakeDocker::new(&inspected());
    fake.set("logs-said", "No space left on device (os error 28)\n");
    assert_eq!(fake.docker().stopped_on_a_full_disk(&made()), None);
}

#[test]
fn a_runner_whose_container_fails_the_check_is_removed_with_its_volume() {
    let fake = FakeDocker::new(&with(|c| c["HostConfig"]["Privileged"] = true.into()));
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("privileged"), "{refused}");
    let log = fake.file("log");
    assert!(
        log.contains(&format!("container rm --force --volumes {ID}")),
        "{log}"
    );
    assert!(
        log.contains("volume rm --force purlis-runner-first-home"),
        "{log}"
    );
}

#[test]
fn pairing_hands_the_desktops_key_to_the_runner_and_answers_the_runners() {
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    let fake = FakeDocker::new(&inspected());
    let desktop = Pinned {
        device: "01JA0DESKT0P00000000000000".into(),
        key: LinkKey::generate().unwrap().public(),
    };
    let runner_pin = Pinned {
        device: "01JB0RUNNER0000000000000000".into(),
        key: LinkKey::generate().unwrap().public(),
    };
    fake.set(
        "paired",
        &format!("{}\n", crate::runnerlink::to_line(&runner_pin)),
    );
    assert_eq!(fake.docker().pair(&made(), &desktop).unwrap(), runner_pin);
    assert_eq!(
        fake.file("input"),
        format!("{}\n", crate::runnerlink::to_line(&desktop))
    );
    assert!(fake.file("log").contains(&format!(
        "exec -i --user 10001:10001 {ID} {PURLIS} bridge --pair"
    )),);
}

#[test]
fn a_runner_whose_container_fails_the_check_is_not_paired() {
    use purlis_session_protocol::hostlink::{LinkKey, Pinned};
    let fake = FakeDocker::new(&with(|c| {
        c["HostConfig"]["CapAdd"] = serde_json::json!(["ALL"])
    }));
    let desktop = Pinned {
        device: "01JA0DESKT0P00000000000000".into(),
        key: LinkKey::generate().unwrap().public(),
    };
    assert!(fake.docker().pair(&made(), &desktop).is_err());
    assert!(!fake.file("log").contains("exec"));
}

#[test]
fn the_user_and_home_a_runner_is_made_with_are_the_images_own() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "image",
        r#"[{"Config":{"User":"10001:10001","Env":["PATH=/usr/bin","HOME=/home/purlis"]}}]"#,
    );
    assert_eq!(
        fake.docker().declared(&image()).unwrap(),
        (User::new(10001, 10001).unwrap(), "/home/purlis".to_owned())
    );
    for (user, env) in [
        ("", r#"["HOME=/home/purlis"]"#),
        ("purlis", r#"["HOME=/home/purlis"]"#),
        ("10001", r#"["HOME=/home/purlis"]"#),
        ("0:0", r#"["HOME=/root"]"#),
        ("10001:10001", r#"["PATH=/usr/bin"]"#),
    ] {
        fake.set(
            "image",
            &format!(r#"[{{"Config":{{"User":"{user}","Env":{env}}}}}]"#),
        );
        assert!(
            fake.docker().declared(&image()).is_err(),
            "{user} {env} was taken"
        );
    }
}

#[test]
fn removing_a_runner_removes_its_container_and_then_its_home_volume() {
    let fake = FakeDocker::new(&inspected());
    let (container, volume) = fake.docker().remove_each(&made());
    assert_eq!((container, volume), (Ok(()), Ok(())));
    let log = fake.file("log");
    let container_at = log.find(&format!("container rm --force --volumes {ID}"));
    let volume_at = log.find("volume rm --force purlis-runner-first-home");
    assert!(container_at.is_some() && container_at < volume_at, "{log}");
}

#[test]
fn a_container_or_volume_already_gone_is_removed() {
    let fake = FakeDocker::new(&inspected());
    fake.set("rm-fails", "1");
    // Neither is listed any more: whatever state it was in, it is gone.
    assert_eq!(fake.docker().remove_each(&made()), (Ok(()), Ok(())));
}

#[test]
fn a_part_that_could_not_be_removed_is_said_with_the_command_that_removes_it() {
    let fake = FakeDocker::new(&inspected());
    fake.set("rm-fails-volume", "1");
    fake.set("volumes", "purlis-runner-first-home\n");
    let (container, volume) = fake.docker().remove_each(&made());
    assert_eq!(container, Ok(()));
    let left = volume.unwrap_err().0;
    assert!(
        left.contains("home volume purlis-runner-first-home"),
        "{left}"
    );
    assert!(
        left.contains("`docker volume rm --force purlis-runner-first-home`"),
        "{left}"
    );

    let fake = FakeDocker::new(&inspected());
    fake.set("rm-fails-container", "1");
    fake.set("containers", &format!("{ID}\n"));
    let (container, volume) = fake.docker().remove_each(&made());
    let left = container.unwrap_err().0;
    assert!(
        left.contains(&format!("`docker container rm --force {ID}`")),
        "{left}"
    );
    assert_eq!(
        volume,
        Ok(()),
        "the volume is tried whatever the container did"
    );
}

#[test]
fn a_run_that_fails_after_docker_made_the_container_removes_it_and_its_volume() {
    let fake = FakeDocker::new(&inspected());
    fake.set("run-fails", "");
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("the runtime refused it"), "{refused}");
    let log = fake.file("log");
    assert!(
        log.contains("container rm --force --volumes purlis-runner-first"),
        "{log}"
    );
    assert!(
        log.contains("volume rm --force purlis-runner-first-home"),
        "{log}"
    );
}

#[test]
fn a_runner_is_not_made_where_a_container_of_its_name_is_already_there() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "containers",
        "purlis-runner-first-old\npurlis-runner-first\n",
    );
    let refused = fake.docker().make(&runner()).unwrap_err();
    assert!(refused.0.contains("already there"), "{refused}");
    let log = fake.file("log");
    assert!(!log.contains("run "), "{log}");
    assert!(!log.contains(" rm "), "{log}");
}

#[test]
fn docker_is_found_where_its_installers_put_it_before_the_path() {
    let (on_path, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let path = format!("relative:{}", on_path.path().display());
    let installed = DOCKER_INSTALLED
        .iter()
        .map(std::path::PathBuf::from)
        .find(|at| at.is_file());
    // None at home and none on the path: the error says how to get one, unless this machine has
    // Docker where an installer puts it, which a test cannot take away.
    match Docker::on_this_machine(Some(&path), Some(home.path())) {
        Err(refused) => assert!(refused.0.contains("install Docker"), "{refused}"),
        Ok(found) => assert_eq!(Some(found.program().to_path_buf()), installed),
    }
    stand_in::program(on_path.path(), "docker", "#!/bin/sh\n");
    std::fs::create_dir_all(home.path().join(".orbstack/bin")).unwrap();
    stand_in::program(&home.path().join(".orbstack/bin"), "docker", "#!/bin/sh\n");
    // The path comes last: an installer's place is taken before it.
    let found = Docker::on_this_machine(Some(&path), Some(home.path())).unwrap();
    assert_ne!(found.program(), on_path.path().join("docker"));
    assert_eq!(
        found.program(),
        installed.unwrap_or_else(|| home.path().join(".orbstack/bin/docker"))
    );
}

// ---------------------------------------------------------------------------------------------
// The check, held to what each host it was measured on wrote (#2680): `hosts/`, recorded by
// `.github/workflows/docker-pool-hosts.yml` from a container made the pool's way, and one
// loosened each way, on Docker on an AppArmor host, rootful Podman and rootless Podman.
// ---------------------------------------------------------------------------------------------

/// What rootless Podman wrote for `case`, its runtime's seccomp profile what it compiles from
/// the runner's profile now: the recording was measured on 2026-10-27, with the runner's
/// earlier profile (#3298).
fn rootless_now(case: &str) -> serde_json::Value {
    let mut oci = recorded("podman-rootless", case);
    let native = oci["linux"]["seccomp"]["architectures"][0]
        .as_str()
        .expect("its architecture")
        .to_owned();
    oci["linux"]["seccomp"] = compiled_for(SECCOMP_PROFILE, &native).expect("compiled");
    oci
}

/// What `host` wrote for `case`, as it was recorded.
fn recorded(host: &str, case: &str) -> serde_json::Value {
    let text = match format!("{host}-{case}").as_str() {
        "docker-apparmor-made" => include_str!("hosts/docker-apparmor-made.json"),
        "docker-apparmor-privileged" => include_str!("hosts/docker-apparmor-privileged.json"),
        "docker-apparmor-capability" => include_str!("hosts/docker-apparmor-capability.json"),
        "docker-apparmor-unconfined" => include_str!("hosts/docker-apparmor-unconfined.json"),
        "docker-apparmor-host-pid" => include_str!("hosts/docker-apparmor-host-pid.json"),
        "docker-apparmor-info-security" => include_str!("hosts/docker-apparmor-info-security.json"),
        "podman-rootful-made" => include_str!("hosts/podman-rootful-made.json"),
        "podman-rootful-privileged" => include_str!("hosts/podman-rootful-privileged.json"),
        "podman-rootful-capability" => include_str!("hosts/podman-rootful-capability.json"),
        "podman-rootful-unconfined" => include_str!("hosts/podman-rootful-unconfined.json"),
        "podman-rootful-host-pid" => include_str!("hosts/podman-rootful-host-pid.json"),
        "podman-rootful-info-security" => include_str!("hosts/podman-rootful-info-security.json"),
        "podman-rootless-made" => include_str!("hosts/podman-rootless-made.json"),
        "podman-rootless-privileged" => include_str!("hosts/podman-rootless-privileged.json"),
        "podman-rootless-capability" => include_str!("hosts/podman-rootless-capability.json"),
        "podman-rootless-unconfined" => include_str!("hosts/podman-rootless-unconfined.json"),
        "podman-rootless-host-pid" => include_str!("hosts/podman-rootless-host-pid.json"),
        "podman-rootless-info-security" => include_str!("hosts/podman-rootless-info-security.json"),
        "docker-apparmor-seccomp-unconfined" => {
            include_str!("hosts/docker-apparmor-seccomp-unconfined.json")
        }
        "docker-apparmor-host-users" => include_str!("hosts/docker-apparmor-host-users.json"),
        "docker-apparmor-host-network" => include_str!("hosts/docker-apparmor-host-network.json"),
        "podman-rootful-seccomp-unconfined" => {
            include_str!("hosts/podman-rootful-seccomp-unconfined.json")
        }
        "podman-rootful-host-users" => include_str!("hosts/podman-rootful-host-users.json"),
        "podman-rootful-host-network" => include_str!("hosts/podman-rootful-host-network.json"),
        "podman-rootless-seccomp-unconfined" => {
            include_str!("hosts/podman-rootless-seccomp-unconfined.json")
        }
        "podman-rootless-host-users" => include_str!("hosts/podman-rootless-host-users.json"),
        "podman-rootless-host-network" => include_str!("hosts/podman-rootless-host-network.json"),
        "podman-rootless-made-oci" => include_str!("hosts/podman-rootless-made-oci.json"),
        "podman-rootless-device-oci" => include_str!("hosts/podman-rootless-device-oci.json"),
        "podman-rootless-host-folder-oci" => {
            include_str!("hosts/podman-rootless-host-folder-oci.json")
        }
        "docker-apparmor-host-ipc" => include_str!("hosts/docker-apparmor-host-ipc.json"),
        "docker-apparmor-host-uts" => include_str!("hosts/docker-apparmor-host-uts.json"),
        "docker-apparmor-host-cgroups" => include_str!("hosts/docker-apparmor-host-cgroups.json"),
        "docker-apparmor-host-folder" => include_str!("hosts/docker-apparmor-host-folder.json"),
        "docker-apparmor-device" => include_str!("hosts/docker-apparmor-device.json"),
        "podman-rootful-host-ipc" => include_str!("hosts/podman-rootful-host-ipc.json"),
        "podman-rootful-host-uts" => include_str!("hosts/podman-rootful-host-uts.json"),
        "podman-rootful-host-cgroups" => include_str!("hosts/podman-rootful-host-cgroups.json"),
        "podman-rootful-host-folder" => include_str!("hosts/podman-rootful-host-folder.json"),
        "podman-rootful-device" => include_str!("hosts/podman-rootful-device.json"),
        "podman-rootless-host-ipc" => include_str!("hosts/podman-rootless-host-ipc.json"),
        "podman-rootless-host-uts" => include_str!("hosts/podman-rootless-host-uts.json"),
        "podman-rootless-host-cgroups" => include_str!("hosts/podman-rootless-host-cgroups.json"),
        "podman-rootless-host-folder" => include_str!("hosts/podman-rootless-host-folder.json"),
        "podman-rootless-device" => include_str!("hosts/podman-rootless-device.json"),
        "podman-rootless-store" => include_str!("hosts/podman-rootless-store.json"),
        "docker-apparmor-made-full" => include_str!("hosts/docker-apparmor-made-full.json"),
        "podman-rootful-made-full" => include_str!("hosts/podman-rootful-made-full.json"),
        "podman-rootless-made-full" => include_str!("hosts/podman-rootless-made-full.json"),
        other => panic!("nothing is recorded as {other}"),
    };
    serde_json::from_str(text).unwrap()
}

/// The container `inspected` says it is, as the pool made it: its id, its runner's name, its
/// image, and the pool's user, home and default limits.
fn made_as_recorded(inspected: &serde_json::Value) -> Made {
    let text = |pointer: &str| {
        inspected
            .pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .unwrap()
    };
    Made {
        container: ContainerId::new(text("/0/Id")).unwrap(),
        runner: Runner::new(
            text("/0/Config/Labels/purlis.runner"),
            Image::pinned(text("/0/Config/Image")).unwrap(),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    }
}

fn checked(inspected: &serde_json::Value) -> Result<(), Refused> {
    check(inspected, &made_as_recorded(inspected))
}

/// The engine each host was measured on, as its daemon's check says.
fn engine_of(host: &str) -> Engine {
    Engine {
        rootless: host == "podman-rootless",
    }
}

/// What `host` wrote, held to the check on the engine it was measured on.
fn checked_on_its_engine(host: &str, inspected: &serde_json::Value) -> Result<Seccomp, Refused> {
    check_on(inspected, &made_as_recorded(inspected), engine_of(host))
}

#[test]
fn a_container_made_the_pools_way_passes_on_docker_with_apparmor_and_on_podman() {
    // Measured on 2026-10-27, with the runner's earlier profile: Docker keeps the profile it was
    // given, and Podman the path of its file, each of its own name, so each is known as that one
    // (#3298).
    for host in ["docker-apparmor", "podman-rootful", "podman-rootless"] {
        assert_eq!(
            checked_on_its_engine(host, &recorded(host, "made")),
            Ok(Seccomp::RunnersEarlier),
            "{host}"
        );
    }
    let mut now = recorded("docker-apparmor", "made");
    now[0]["HostConfig"]["SecurityOpt"] =
        serde_json::json!(["no-new-privileges", runners_seccomp()]);
    assert_eq!(
        checked_on_its_engine("docker-apparmor", &now),
        Ok(Seccomp::Runners)
    );
    let mut now = recorded("podman-rootful", "made");
    now[0]["HostConfig"]["SecurityOpt"] = serde_json::json!([
        "no-new-privileges",
        format!("seccomp=/home/runner/work/_temp/measured/{SECCOMP_FILE}")
    ]);
    assert_eq!(
        checked_on_its_engine("podman-rootful", &now),
        Ok(Seccomp::Runners)
    );
}

/// A Podman container with no AppArmor profile is taken only on rootless Podman, which loads
/// none, and Podman's own profile is taken only by the name Podman gives it.
#[test]
fn no_apparmor_profile_is_taken_only_on_rootless_podman() {
    let rootless = recorded("podman-rootless", "made");
    assert!(checked(&rootless).is_err(), "taken on a rootful engine");
    let mut rootful = recorded("podman-rootful", "made");
    rootful[0]["AppArmorProfile"] = "".into();
    assert!(checked(&rootful).is_err());
    for (profile, taken) in [
        ("containers-default-0.57.4-apparmor1", true),
        ("containers-default-0.57.4", true),
        ("containers-default-1", true),
        ("containers-default-", false),
        ("containers-default-mine", false),
        ("containers-default-0.57.4-apparmor", false),
        ("containers-default-0.57.4-apparmor1-x", false),
        ("containers-default-0.57.4-unconfined", false),
    ] {
        let mut one = recorded("podman-rootful", "made");
        one[0]["AppArmorProfile"] = profile.into();
        assert_eq!(checked(&one).is_ok(), taken, "{profile}");
    }
}

#[test]
fn a_loosened_container_is_refused_on_every_host_it_was_measured_on() {
    for host in ["docker-apparmor", "podman-rootful", "podman-rootless"] {
        for case in [
            "privileged",
            "capability",
            "unconfined",
            "host-pid",
            "seccomp-unconfined",
            "host-users",
            "host-network",
            "host-ipc",
            "host-uts",
            "host-cgroups",
            "host-folder",
            "device",
        ] {
            // Rootless Podman writes a device only in its runtime's config, which
            // `rootless_podmans_runtime_config_is_held_to_the_pools_own` holds (#2895).
            if case == "device" && host == "podman-rootless" {
                continue;
            }
            // Podman's own user namespace is the machine's: `--userns host` is the pool's own
            // container, word for word (measured 2026-10-20).
            if case == "host-users" && host.starts_with("podman") {
                // Measured with the earlier profile's file (#3298).
                assert_eq!(
                    checked_on_its_engine(host, &recorded(host, case)),
                    Ok(Seccomp::RunnersEarlier),
                    "{host}"
                );
                continue;
            }
            assert!(
                checked_on_its_engine(host, &recorded(host, case)).is_err(),
                "{host}: a {case} container passed"
            );
        }
    }
}

#[test]
fn a_podman_container_is_held_to_what_podman_writes_and_nothing_looser() {
    let made = recorded("podman-rootful", "made");
    for (what, pointer, value) in [
        (
            "an AppArmor profile of its own",
            "/0/AppArmorProfile",
            serde_json::json!("unconfined"),
        ),
        (
            "Docker's AppArmor profile",
            "/0/AppArmorProfile",
            serde_json::json!("docker-default"),
        ),
        (
            "a capability it keeps",
            "/0/EffectiveCaps",
            serde_json::json!(["CAP_SYS_ADMIN"]),
        ),
        (
            "a capability it may gain",
            "/0/BoundingCaps",
            serde_json::json!(["CAP_SYS_ADMIN"]),
        ),
        (
            "the machine's processes",
            "/0/HostConfig/PidMode",
            serde_json::json!("host"),
        ),
        (
            "the machine's cgroups",
            "/0/HostConfig/CgroupMode",
            serde_json::json!("host"),
        ),
        (
            "a folder of this machine",
            "/0/HostConfig/Binds",
            serde_json::json!([
                "purlis-runner-measured-8198-home:/home/purlis:rw,rprivate,nosuid,nodev,rbind",
                "/:/host:rw"
            ]),
        ),
        (
            "a home that may hold a device",
            "/0/HostConfig/Binds",
            serde_json::json!(["purlis-runner-measured-8198-home:/home/purlis:rw,rprivate,rbind"]),
        ),
        (
            "the machine's network",
            "/0/NetworkSettings/Networks",
            serde_json::json!({"host": {}}),
        ),
        (
            "a /tmp that runs programs",
            "/0/HostConfig/Tmpfs",
            serde_json::json!({
                "/tmp": "rw,nosuid,nodev,size=1024m,rprivate,tmpcopyup"
            }),
        ),
        (
            "another runtime",
            "/0/OCIRuntime",
            serde_json::json!("kata"),
        ),
    ] {
        let mut loosened = made.clone();
        *loosened.pointer_mut(pointer).unwrap() = value;
        assert!(
            checked(&loosened).is_err(),
            "a Podman container with {what} passed"
        );
    }
    // Docker's own shape is held to Docker's words: a Docker container written as Podman
    // writes a home is refused.
    let mut docker = recorded("docker-apparmor", "made");
    *docker.pointer_mut("/0/HostConfig/Binds").unwrap() = serde_json::json!([
        "purlis-runner-measured-8419-home:/home/purlis:rw,rprivate,nosuid,nodev,rbind"
    ]);
    assert!(checked(&docker).is_err());
}

#[test]
fn podman_with_its_default_seccomp_profile_makes_runners_rootful_or_rootless() {
    assert_eq!(
        check_daemon(&recorded("docker-apparmor", "info-security")),
        Ok(())
    );
    for host in ["podman-rootful", "podman-rootless"] {
        let security = recorded(host, "info-security");
        assert_eq!(check_podman(&security), Ok(engine_of(host)), "{host}");
        let mut no_seccomp = security.clone();
        no_seccomp["seccompEnabled"] = serde_json::json!(false);
        assert!(check_podman(&no_seccomp).is_err(), "{host}");
        let mut its_own = security.clone();
        its_own["seccompProfilePath"] = serde_json::json!("/etc/mine.json");
        assert!(check_podman(&its_own).is_err(), "{host}");
        let mut unread = security;
        unread.as_object_mut().unwrap().remove("rootless");
        assert!(check_podman(&unread).is_err(), "{host}");
    }
}

/// An SELinux host labels each container (`ProcessLabel`, `MountLabel`), and no SELinux host
/// has been measured (#2680): a container that carries a label is refused until one is, and so
/// is one whose labels cannot be read.
#[test]
fn a_container_with_an_selinux_label_is_refused_until_such_a_host_is_measured() {
    for field in ["ProcessLabel", "MountLabel"] {
        let labelled = with(|one| one[field] = "system_u:system_r:container_t:s0:c1,c2".into());
        let refused = check(&labelled, &made()).unwrap_err();
        assert!(refused.0.contains("SELinux"), "{refused}");
        let unread = with(|one| {
            one.as_object_mut().unwrap().remove(field);
        });
        assert!(check(&unread, &made()).is_err(), "{field}");
    }
    for host in ["docker-apparmor", "podman-rootful", "podman-rootless"] {
        let mut labelled = recorded(host, "made");
        labelled[0]["ProcessLabel"] = "system_u:system_r:container_t:s0:c1,c2".into();
        assert!(checked_on_its_engine(host, &labelled).is_err(), "{host}");
    }
}

/// Docker runs a registry's credential helper (`docker-credential-desktop`, `-osxkeychain`) by
/// its name on its own `PATH`, and a window opened from the Finder has a `PATH` that names none
/// of the folders Docker's installers put one in (#2752). So `docker` is run with the helpers
/// looked for where `docker` itself is: the folder it was found in and the one its link leads
/// to, then each place Docker's installers put it, then the window's `PATH`, of its absolute
/// folders alone.
#[test]
fn docker_looks_for_a_credential_helper_where_docker_itself_is_found() {
    let (found, linked, home) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    stand_in::program(linked.path(), "docker", "#!/bin/sh\n");
    std::os::unix::fs::symlink(linked.path().join("docker"), found.path().join("docker")).unwrap();
    // Each installer's folder is there as itself: its `bin` is looked in.
    for holder in [".docker", ".orbstack", ".rd"] {
        std::fs::create_dir_all(home.path().join(holder)).unwrap();
    }
    let docker = Docker::at(found.path().join("docker"));
    let searched =
        docker.helpers_searched(Some("relative:/usr/bin:/opt/tools/bin"), Some(home.path()));
    let real = |path: &std::path::Path| path.canonicalize().unwrap();
    let mut expected = vec![found.path().to_path_buf(), real(linked.path())];
    expected.extend(
        DOCKER_INSTALLED
            .iter()
            .map(|at| std::path::Path::new(at).parent().unwrap().to_path_buf()),
    );
    expected.extend(
        DOCKER_IN_HOME
            .iter()
            .map(|at| home.path().join(at).parent().unwrap().to_path_buf()),
    );
    // `/usr/bin` once, where an installer puts `docker`; the relative folder not at all.
    expected.push("/opt/tools/bin".into());
    assert_eq!(searched, expected);
}

/// A run of `docker` is given Docker's own folders and the system's as its `PATH` (#2752),
/// whatever `PATH` the window was opened with: where every helper it is handed was found, so a
/// window opened from the Finder finds them too.
#[test]
fn a_run_of_docker_is_given_dockers_own_folders_as_its_path() {
    let dir = tempfile::tempdir().unwrap();
    stand_in::program(dir.path(), "docker", "#!/bin/sh\necho \"$PATH\"\n");
    let said = Docker::at(dir.path().join("docker"))
        .with_settings_in(dir.path().join("settings"))
        .run(&["version".into()], None, MOST_INSPECTED)
        .unwrap();
    let expected = std::env::join_paths(settings::run_path()).unwrap();
    assert_eq!(said.trim(), expected.to_str().unwrap());
}

#[test]
fn an_image_this_machine_does_not_hold_is_pulled_by_its_digest_before_it_is_read() {
    let fake = FakeDocker::new(&inspected());
    // No image held: it is pulled by its digest, and read again.
    assert!(fake.docker().declared(&image()).is_err());
    let log = fake.file("log");
    assert!(
        log.contains(&format!("pull --quiet {}", image().as_str())),
        "{log}"
    );
    assert_eq!(log.matches("image inspect").count(), 2, "{log}");
    // An image held is read, and nothing is pulled.
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "image",
        r#"[{"Config":{"User":"10001:10001","Env":["HOME=/home/purlis"]}}]"#,
    );
    assert!(fake.docker().declared(&image()).is_ok());
    assert!(!fake.file("log").contains("pull"), "{}", fake.file("log"));
}

/// Every run of `docker` is given purlis's checked copy of Docker's settings, in a folder made
/// for it that goes once it has run, and no context (#2752, the person's ruling of 2026-10-20).
#[test]
fn every_run_of_docker_is_given_a_checked_copy_of_its_settings_and_no_context() {
    let dir = tempfile::tempdir().unwrap();
    // The copy is kept aside to be read here, and never printed: it holds sign-ins.
    let kept = dir.path().join("copy.json");
    stand_in::program(
        dir.path(),
        "docker",
        &format!(
            "#!/bin/sh\necho \"$DOCKER_CONFIG\"\necho \"${{DOCKER_CONTEXT-unset}}\"\ncp \"$DOCKER_CONFIG/config.json\" '{}'\n",
            kept.display()
        ),
    );
    let settings_in = dir.path().join("settings");
    let docker = Docker::at(dir.path().join("docker")).with_settings_in(&settings_in);
    let said = docker
        .run(&["version".into()], None, MOST_INSPECTED)
        .unwrap();
    let mut lines = said.lines();
    let folder = std::path::PathBuf::from(lines.next().unwrap());
    assert!(folder.starts_with(&settings_in), "{}", folder.display());
    assert_eq!(lines.next(), Some("unset"));
    let copy: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&kept).unwrap()).unwrap();
    let keys: Vec<&String> = copy.as_object().unwrap().keys().collect();
    for gone in ["cliPluginsExtraDirs", "plugins", "currentContext"] {
        assert!(copy.get(gone).is_none(), "{keys:?}");
    }
    // The run's folder went with it.
    assert!(!folder.exists());
}

/// A `docker`, or a helper's folder, in the home is taken only where the installer's folder
/// that holds it is there as itself (#2752): not a link to somewhere else, and not another
/// spelling of its name, which a chat could have made before its sandbox held the name.
#[test]
fn a_home_candidate_is_taken_only_from_the_installers_own_folder() {
    // As on a machine where no installer put one in its own place.
    let installed: Option<std::path::PathBuf> = None;
    let found = |home: &std::path::Path| {
        Docker::found_in(&[], Some("relative:"), Some(home))
            .ok()
            .map(|docker| docker.program().to_path_buf())
    };
    // The installer's own folder, as itself: taken.
    let own = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(own.path().join(".orbstack/bin")).unwrap();
    stand_in::program(&own.path().join(".orbstack/bin"), "docker", "#!/bin/sh\n");
    assert!(its_own_in(own.path(), ".orbstack/bin/docker"));
    assert_eq!(
        found(own.path()),
        Some(
            installed
                .clone()
                .unwrap_or_else(|| own.path().join(".orbstack/bin/docker"))
        )
    );
    // A link in its place, to a folder holding a `docker`: passed over.
    let (linked, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::create_dir_all(elsewhere.path().join("bin")).unwrap();
    stand_in::program(&elsewhere.path().join("bin"), "docker", "#!/bin/sh\n");
    std::os::unix::fs::symlink(elsewhere.path(), linked.path().join(".orbstack")).unwrap();
    // Another spelling of its name, which a disk that folds case opens as the same folder.
    let spelled = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(spelled.path().join(".ORBSTACK/bin")).unwrap();
    stand_in::program(
        &spelled.path().join(".ORBSTACK/bin"),
        "docker",
        "#!/bin/sh\n",
    );
    for home in [linked.path(), spelled.path()] {
        assert!(
            !its_own_in(home, ".orbstack/bin/docker"),
            "{}",
            home.display()
        );
        assert_eq!(found(home), installed, "{}", home.display());
        let searched = Docker::at("/nonexistent/docker").helpers_searched(None, Some(home));
        assert!(
            !searched.contains(&home.join(".orbstack/bin")),
            "{}: {searched:?}",
            home.display()
        );
    }
}

#[test]
fn an_image_says_its_name_and_digest_and_whether_it_is_purlis_own() {
    let own = Image::pinned(&format!("ghcr.io/purlis/purlis-runner:main@{DIGEST}")).unwrap();
    assert_eq!(own.name(), "ghcr.io/purlis/purlis-runner");
    assert_eq!(own.digest(), DIGEST.strip_prefix("sha256:").unwrap());
    assert!(own.is_purlis_own());
    let team = Image::pinned(&format!("localhost:5000/team/runner@{DIGEST}")).unwrap();
    assert_eq!(team.name(), "localhost:5000/team/runner");
    assert!(!team.is_purlis_own());
    assert!(
        !Image::pinned(&format!("ghcr.io/purlis/purlis-runner-fork@{DIGEST}"))
            .unwrap()
            .is_purlis_own()
    );
}

#[test]
fn the_version_purlis_says_is_read_from_its_version_line_alone() {
    assert_eq!(
        version_in("purlis 0.4.2-dev.17 (dev-release profile)\n"),
        Some("0.4.2-dev.17")
    );
    assert_eq!(version_in("purlis 0.4.2 (release profile)"), Some("0.4.2"));
    for not in [
        "",
        "purlis",
        "charter 0.4.2 (release profile)",
        "purlis 0.4.2",
        "purlis 0.4.2 release",
    ] {
        assert_eq!(version_in(not), None, "{not:?}");
    }
}

#[test]
fn a_runners_version_is_asked_of_its_own_purlis_once_its_container_passes_the_check() {
    let fake = FakeDocker::new(&inspected());
    fake.set("paired", "purlis 0.4.2-dev.17 (dev-release profile)\n");
    let made = made();
    assert_eq!(fake.docker().version_of(&made).unwrap(), "0.4.2-dev.17");
    assert!(
        fake.file("log").contains(&format!(
            "exec -i --user 10001:10001 {ID} /usr/local/bin/purlis --version"
        )),
        "{}",
        fake.file("log")
    );
    fake.set("paired", "something else\n");
    assert!(fake.docker().version_of(&made).is_err());
}

/// The pool's runner as rootless Podman's runtime was asked to make it, on the run that recorded
/// `hosts/podman-rootless-*-oci.json`: its container's id read from what was recorded.
fn rootless_runner(name: &str, oci: &serde_json::Value) -> Made {
    let id = oci["mounts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|mount| mount["source"].as_str())
        .find_map(|source| source.split("/overlay-containers/").nth(1))
        .and_then(|rest| rest.split('/').next())
        .unwrap()
        .to_owned();
    Made {
        container: ContainerId::new(&id).unwrap(),
        runner: Runner::new(
            name,
            Image::pinned(&format!("localhost:5000/pool-stand-in@{DIGEST}")).unwrap(),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    }
}

/// Where rootless Podman kept that run's container, and its runtime config's path for `made`.
fn rootless_store(made: &Made) -> (PodmanStore, std::path::PathBuf) {
    let store = podman_store(&recorded("podman-rootless", "store")).unwrap();
    let config = store
        .graph_root
        .join("overlay-containers")
        .join(made.container.as_str())
        .join("userdata/config.json");
    (store, config)
}

/// Rootless Podman writes a device it was given nowhere `inspect` reads, only as a mount in what
/// it asked its runtime for (measured 2026-10-21, #2895). So on rootless Podman that, too, is
/// held to the pool's own: its devices none, and its mounts the runtime's own, the container's
/// own files from its own folders of Podman's storage, and its home's volume from Podman's
/// volumes, by exactly those paths.
#[test]
fn rootless_podmans_runtime_config_is_held_to_the_pools_own() {
    let own = rootless_now("made-oci");
    let made = rootless_runner("measured-8364", &own);
    let (store, config) = rootless_store(&made);
    assert_eq!(
        check_oci(
            &own,
            &made,
            &config,
            &store,
            Seccomp::Runners,
            &is_file_here
        ),
        Ok(())
    );
    for (case, name) in [
        ("device-oci", "device-8364"),
        ("host-folder-oci", "host-folder-8364"),
    ] {
        let oci = rootless_now(case);
        let made = rootless_runner(name, &oci);
        let (store, config) = rootless_store(&made);
        assert!(
            check_oci(
                &oci,
                &made,
                &config,
                &store,
                Seccomp::Runners,
                &is_file_here
            )
            .is_err(),
            "{case} passed"
        );
    }
    let changed = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut oci = own.clone();
        change(&mut oci);
        check_oci(
            &oci,
            &made,
            &config,
            &store,
            Seccomp::Runners,
            &is_file_here,
        )
    };
    // A device named for the runtime.
    assert!(
        changed(&|oci| oci["linux"]["devices"] = serde_json::json!([{"path": "/dev/fuse"}]))
            .is_err()
    );
    // A folder of the machine with `/userdata/` in its path, bound where the container's own is.
    let at = |to: &'static str, from: &'static str| {
        move |oci: &mut serde_json::Value| {
            for mount in oci["mounts"].as_array_mut().unwrap() {
                if mount["destination"] == to {
                    mount["source"] = from.into();
                }
            }
        }
    };
    assert!(changed(&at("/dev/shm", "/home/runner/elsewhere/userdata/shm")).is_err());
    assert!(
        changed(&at(
            "/etc/hosts",
            "/tmp/x/overlay-containers/other/userdata/hosts"
        ))
        .is_err()
    );
    // A home of a volume outside Podman's own volumes.
    assert!(
        changed(&at(
            "/home/purlis",
            "/tmp/volumes/purlis-runner-measured-8364-home/_data"
        ))
        .is_err()
    );
    // Podman's own init, as `--init` binds it read-only (#3702), and nothing else at its place.
    let init = |source: &str, options: serde_json::Value| {
        let (source, options) = (source.to_owned(), options);
        move |oci: &mut serde_json::Value| {
            oci["mounts"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({
                    "destination": "/run/podman-init",
                    "type": "bind",
                    "source": source.clone(),
                    "options": options.clone(),
                }));
        }
    };
    let read_only = serde_json::json!(["bind", "ro", "rprivate"]);
    let here = tempfile::tempdir().unwrap();
    let catatonit = here.path().join("catatonit");
    std::fs::write(&catatonit, "").unwrap();
    let catatonit = catatonit.display().to_string();
    assert_eq!(changed(&init(&catatonit, read_only.clone())), Ok(()));
    assert!(changed(&init("/home/runner/catatonit-not", read_only.clone())).is_err());
    assert!(changed(&init("catatonit", read_only.clone())).is_err());
    // A folder of that name is no init.
    let folder = tempfile::tempdir().unwrap();
    let named = folder.path().join("catatonit");
    std::fs::create_dir(&named).unwrap();
    assert!(changed(&init(&named.display().to_string(), read_only)).is_err());
    assert!(
        changed(&init(
            &catatonit,
            serde_json::json!(["bind", "rw", "rprivate"])
        ))
        .is_err()
    );
    // A config of another container, of another shape, or with no mounts.
    let elsewhere = store
        .graph_root
        .join("overlay-containers/other/userdata/config.json");
    assert!(
        check_oci(
            &own,
            &made,
            &elsewhere,
            &store,
            Seccomp::Runners,
            &is_file_here
        )
        .is_err()
    );
    assert!(
        check_oci(
            &serde_json::json!({}),
            &made,
            &config,
            &store,
            Seccomp::Runners,
            &is_file_here
        )
        .is_err()
    );
}

/// **Podman's init on another machine is judged there** (#6269): `--init` binds the `catatonit`
/// of the machine the engine runs on, so whether it is a file there is that machine's to say,
/// not this one's, where it may be nowhere at all (a Mac) or somewhere else (another Linux).
#[test]
fn podmans_init_on_another_machine_is_judged_on_that_machine() {
    let own = rootless_now("made-oci");
    let made = rootless_runner("measured-8364", &own);
    let (store, config) = rootless_store(&made);
    let there = "/usr/libexec/podman-on-the-other-machine-only/catatonit";
    assert!(!std::path::Path::new(there).exists());
    let mut oci = own.clone();
    oci["mounts"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "destination": "/run/podman-init",
            "type": "bind",
            "source": there,
            "options": ["bind", "ro", "rprivate"],
        }));
    let asked = std::cell::RefCell::new(Vec::new());
    let a_file_there = |path: &std::path::Path| {
        asked.borrow_mut().push(path.to_path_buf());
        path == std::path::Path::new(there)
    };
    assert_eq!(
        check_oci(
            &oci,
            &made,
            &config,
            &store,
            Seccomp::Runners,
            &a_file_there
        ),
        Ok(())
    );
    assert_eq!(*asked.borrow(), [std::path::PathBuf::from(there)]);
    // Nothing there, or not a file there: refused.
    assert!(check_oci(&oci, &made, &config, &store, Seccomp::Runners, &|_| false).is_err());
}

/// A runtime config that is no file, such as a FIFO a reader would wait on for ever, is refused
/// at once; and one that is not on this machine, as a Podman machine keeps it in its VM, says so.
#[test]
fn a_runtime_config_that_is_no_file_or_not_here_is_refused_and_said() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("config.json");
    assert!(
        crate::forklock::status(std::process::Command::new("mkfifo").arg(&fifo))
            .unwrap()
            .success()
    );
    let started = std::time::Instant::now();
    let refused = read_oci(&fifo).unwrap_err();
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(refused.0.contains("not a file"), "{refused}");
    let gone = read_oci(std::path::Path::new(
        "/var/home/core/.local/share/containers/storage/overlay-containers/x/userdata/config.json",
    ))
    .unwrap_err();
    assert!(gone.0.contains("Podman machine"), "{gone}");
}

// ---------------------------------------------------------------------------------------------
// #3410: the runner's seccomp profile, and the runtime's default on a runner made before it.
// ---------------------------------------------------------------------------------------------

/// `inspected` with its seccomp option taken out, as a runner made before #3410 was.
fn on_the_runtimes_default(mut inspected: serde_json::Value) -> serde_json::Value {
    inspected[0]["HostConfig"]["SecurityOpt"]
        .as_array_mut()
        .unwrap()
        .retain(|option| !option.as_str().unwrap().starts_with("seccomp="));
    inspected
}

/// A runner made before #3410 runs the runtime's own default profile, which is stricter than the
/// runner's: it is still linked, and the check says which profile it runs.
#[test]
fn a_runner_made_on_the_runtimes_default_profile_is_still_linked() {
    for host in ["docker-apparmor", "podman-rootful", "podman-rootless"] {
        assert_eq!(
            checked_on_its_engine(host, &on_the_runtimes_default(recorded(host, "made"))),
            Ok(Seccomp::RuntimeDefault),
            "{host}"
        );
    }
    assert_eq!(
        check_on(
            &on_the_runtimes_default(inspected()),
            &made(),
            Engine::default()
        ),
        Ok(Seccomp::RuntimeDefault)
    );
}

/// Rootless Podman's runtime config of a runner on the runtime's default holds a profile, which
/// `podman info`'s check holds to Podman's own; one with none is refused.
#[test]
fn rootless_podmans_runtime_config_on_the_runtimes_default_holds_a_profile() {
    let own = recorded("podman-rootless", "made-oci");
    let made = rootless_runner("measured-8364", &own);
    let (store, config) = rootless_store(&made);
    let mut default = own.clone();
    default["linux"]["seccomp"]["syscalls"]
        .as_array_mut()
        .unwrap()
        .retain(|rule| rule["names"] != serde_json::json!(["pidfd_getfd"]));
    assert_eq!(
        check_oci(
            &default,
            &made,
            &config,
            &store,
            Seccomp::RuntimeDefault,
            &is_file_here
        ),
        Ok(())
    );
    let mut none = own.clone();
    none["linux"].as_object_mut().unwrap().remove("seccomp");
    assert!(
        check_oci(
            &none,
            &made,
            &config,
            &store,
            Seccomp::RuntimeDefault,
            &is_file_here
        )
        .is_err()
    );
    // A profile that allows every call it does not name is no default of Podman's.
    let mut open = default.clone();
    open["linux"]["seccomp"]["defaultAction"] = "SCMP_ACT_ALLOW".into();
    assert!(
        check_oci(
            &open,
            &made,
            &config,
            &store,
            Seccomp::RuntimeDefault,
            &is_file_here
        )
        .is_err()
    );
}

/// Docker's runner is held to the runner's profile rule for rule, however its text is spaced.
#[test]
fn dockers_runner_is_held_to_the_runners_rules_however_they_are_spaced() {
    let with = |profile: String| {
        let mut one = inspected();
        one[0]["HostConfig"]["SecurityOpt"] =
            serde_json::json!(["no-new-privileges", format!("seccomp={profile}")]);
        check_on(&one, &made(), Engine::default())
    };
    assert_eq!(with(SECCOMP_PROFILE.to_owned()), Ok(Seccomp::Runners));
    // A runner made with the earlier profile (#3410 to #3298) is still known, and linked.
    assert_eq!(
        with(EARLIER_SECCOMP_PROFILE.to_owned()),
        Ok(Seccomp::RunnersEarlier)
    );
    let mut more: serde_json::Value = serde_json::from_str(SECCOMP_PROFILE).unwrap();
    more["syscalls"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"names": ["unshare"], "action": "SCMP_ACT_ALLOW"}));
    assert!(with(more.to_string()).is_err(), "one call more");
    assert!(with("not json".to_owned()).is_err());
}

/// Podman keeps only the path it read the runner's profile from: held to an absolute path to a
/// file of the runner's profile's name.
#[test]
fn podmans_runner_profile_is_named_by_an_absolute_path_to_its_file() {
    for (option, taken) in [
        ("seccomp=/run/purlis/run-x/runner-seccomp.json", true),
        ("seccomp=/run/purlis/run-x/runner-seccomp-engine.json", true),
        ("seccomp=run-x/runner-seccomp.json", false),
        ("seccomp=runner-seccomp.json", false),
        ("seccomp=/run/purlis/run-x/seccomp.json", false),
        ("seccomp=/run/purlis/run-x/runner-seccomp.json.old", false),
    ] {
        let mut one = recorded("podman-rootful", "made");
        one[0]["HostConfig"]["SecurityOpt"] = serde_json::json!(["no-new-privileges", option]);
        assert_eq!(
            checked_on_its_engine("podman-rootful", &one).is_ok(),
            taken,
            "{option}"
        );
    }
}

/// What rootless Podman compiled from the runner's profile is held to exactly what it makes of
/// it for a runner with no capability: one rule more, less or changed is refused.
#[test]
fn rootless_podmans_compiled_profile_is_exactly_the_runners() {
    let own = rootless_now("made-oci");
    let made = rootless_runner("measured-8364", &own);
    let (store, config) = rootless_store(&made);
    let changed = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut oci = own.clone();
        change(&mut oci["linux"]["seccomp"]);
        check_oci(
            &oci,
            &made,
            &config,
            &store,
            Seccomp::Runners,
            &is_file_here,
        )
    };
    assert_eq!(changed(&|_| {}), Ok(()));
    fn rules(seccomp: &serde_json::Value) -> Vec<serde_json::Value> {
        seccomp["syscalls"].as_array().unwrap().clone()
    }
    let cases: Vec<(&str, Change)> = vec![
        (
            "one call more",
            Box::new(|seccomp| {
                let mut more = rules(seccomp);
                more.push(serde_json::json!({"names": ["unshare"], "action": "SCMP_ACT_ALLOW"}));
                seccomp["syscalls"] = more.into();
            }),
        ),
        (
            "a rule widened",
            Box::new(|seccomp| {
                seccomp["syscalls"][0]["names"]
                    .as_array_mut()
                    .unwrap()
                    .push("mount".into());
            }),
        ),
        (
            "no pidfd_getfd rule",
            Box::new(|seccomp| {
                let mut less = rules(seccomp);
                less.retain(|rule| rule["names"] != serde_json::json!(["pidfd_getfd"]));
                seccomp["syscalls"] = less.into();
            }),
        ),
        (
            "pidfd_getfd behind a condition",
            Box::new(|seccomp| {
                for rule in seccomp["syscalls"].as_array_mut().unwrap() {
                    if rule["names"] == serde_json::json!(["pidfd_getfd"]) {
                        rule["args"] =
                            serde_json::json!([{"index": 0, "value": 1, "op": "SCMP_CMP_EQ"}]);
                    }
                }
            }),
        ),
        (
            "every call allowed but those named",
            Box::new(|seccomp| seccomp["defaultAction"] = "SCMP_ACT_ALLOW".into()),
        ),
        (
            "another architecture",
            Box::new(|seccomp| seccomp["architectures"] = serde_json::json!(["SCMP_ARCH_AARCH64"])),
        ),
        (
            "no profile",
            Box::new(|seccomp| *seccomp = serde_json::Value::Null),
        ),
    ];
    for (case, change) in cases {
        assert!(changed(&*change).is_err(), "{case} passed");
    }
    let mut none = own.clone();
    none["linux"].as_object_mut().unwrap().remove("seccomp");
    assert!(
        check_oci(
            &none,
            &made,
            &config,
            &store,
            Seccomp::Runners,
            &is_file_here
        )
        .is_err()
    );
}

/// The runner's profile is the Moby project's default, as pinned beside it byte for byte
/// (`seccomp-moby-v0.2.4.json`), with four rules added after its first: `pidfd_getfd` (#3410),
/// and `clone` and `unshare` making no namespace but a user, a process and a network one, and
/// `chroot`, for the browser engine's sandbox (#3298). The earlier profile is the first alone.
#[test]
fn the_runners_profile_is_the_pinned_upstream_default_and_four_rules() {
    let upstream: serde_json::Value =
        serde_json::from_str(include_str!("seccomp-moby-v0.2.4.json")).expect("JSON");
    // CLONE_NEWNS, CLONE_NEWCGROUP, CLONE_NEWUTS and CLONE_NEWIPC: refused.
    let no_other_namespace =
        serde_json::json!([{"index": 0, "value": 0x0E02_0000u32, "op": "SCMP_CMP_MASKED_EQ"}]);
    let added = [
        serde_json::json!({"names": ["pidfd_getfd"], "action": "SCMP_ACT_ALLOW"}),
        serde_json::json!({
            "names": ["clone"],
            "action": "SCMP_ACT_ALLOW",
            "args": no_other_namespace,
            "excludes": {"arches": ["s390", "s390x"]},
        }),
        // CLONE_NEWTIME too, which `unshare` alone takes (in `clone` it is part of the signal).
        serde_json::json!({
            "names": ["unshare"],
            "action": "SCMP_ACT_ALLOW",
            "args": [{"index": 0, "value": 0x0E02_0080u32, "op": "SCMP_CMP_MASKED_EQ"}],
        }),
        serde_json::json!({"names": ["chroot"], "action": "SCMP_ACT_ALLOW"}),
    ];
    let with = |rules: &[serde_json::Value]| {
        let mut it = upstream.clone();
        let syscalls = it["syscalls"].as_array_mut().unwrap();
        for (at, rule) in rules.iter().enumerate() {
            syscalls.insert(1 + at, rule.clone());
        }
        it
    };
    let ours: serde_json::Value = serde_json::from_str(SECCOMP_PROFILE).expect("JSON");
    assert_eq!(ours, with(&added));
    let earlier: serde_json::Value = serde_json::from_str(EARLIER_SECCOMP_PROFILE).expect("JSON");
    assert_eq!(earlier, with(&added[..1]));
}

/// Rootless Podman's runtime config of a runner made with the earlier profile is held to what
/// Podman makes of that profile, and is not taken as the runner's own (#3298).
#[test]
fn rootless_podmans_runner_of_the_earlier_profile_is_told_apart() {
    let earlier = recorded("podman-rootless", "made-oci");
    let made = rootless_runner("measured-8364", &earlier);
    let (store, config) = rootless_store(&made);
    assert_eq!(
        check_oci(
            &earlier,
            &made,
            &config,
            &store,
            Seccomp::RunnersEarlier,
            &is_file_here
        ),
        Ok(())
    );
    assert!(
        check_oci(
            &earlier,
            &made,
            &config,
            &store,
            Seccomp::Runners,
            &is_file_here
        )
        .is_err()
    );
    let now = rootless_now("made-oci");
    assert!(
        check_oci(
            &now,
            &made,
            &config,
            &store,
            Seccomp::RunnersEarlier,
            &is_file_here
        )
        .is_err()
    );
}

#[test]
fn a_suspended_runner_is_checked_as_it_was_made_then_started_again() {
    let mut stopped = inspected();
    stopped[0]["State"]["Running"] = false.into();
    let fake = FakeDocker::new(&stopped);
    // The fake's container stays stopped, so the whole check after the start refuses it: it was
    // started once it was checked as made, then stopped again, and not linked.
    // Seen red: with the stop after a refused check taken out, no `stop` is in the log.
    let resumed = fake.docker().resumed(&made());
    assert!(
        resumed.is_err(),
        "a container refused its check after the start is not linked"
    );
    let log = fake.file("log");
    assert!(log.contains(&format!("start {ID}")), "{log}");
    assert!(log.contains(&format!("stop {ID}")), "{log}");
}

#[test]
fn a_suspended_runner_not_as_it_was_made_is_never_started() {
    let mut changed = inspected();
    changed[0]["State"]["Running"] = false.into();
    changed[0]["HostConfig"]["Privileged"] = true.into();
    let fake = FakeDocker::new(&changed);
    // Seen red: with the check before the start taken out, the log holds a `start`.
    let resumed = fake.docker().resumed(&made());
    assert!(
        resumed
            .as_ref()
            .is_err_and(|why| why.0.contains("privileged")),
        "refused as privileged, before any start"
    );
    assert!(!fake.file("log").contains("start "), "{}", fake.file("log"));
}

#[test]
fn a_running_runner_is_only_checked() {
    let fake = FakeDocker::new(&inspected());
    assert_eq!(
        fake.docker()
            .resumed(&made())
            .map(|resumed| resumed.started),
        Ok(false)
    );
    assert!(fake.docker().running(&made()).unwrap());
    assert!(!fake.file("log").contains("start "), "{}", fake.file("log"));
}

/// How many of the fake's logged runs began with `words`.
pub(crate) fn runs_of(fake: &FakeDocker, words: &str) -> usize {
    fake.file("log")
        .lines()
        .filter(|line| line.starts_with(words))
        .count()
}

/// **A link's container check reads each fact once** (#7862, T6 Q2): the daemon, the container
/// and its home volume, one `docker` run each, where the check before the start and the whole
/// check after it read the daemon and the container twice.
/// Seen red: two `info` runs and two `container inspect` runs, before `checked` took what
/// `resumed` had read.
#[test]
fn a_running_runners_check_reads_its_daemon_container_and_home_once_each() {
    let fake = FakeDocker::new(&inspected());
    assert_eq!(
        fake.docker()
            .resumed(&made())
            .map(|resumed| resumed.started),
        Ok(false)
    );
    let log = fake.file("log");
    assert_eq!(runs_of(&fake, "info "), 1, "{log}");
    assert_eq!(runs_of(&fake, "container inspect "), 1, "{log}");
    assert_eq!(runs_of(&fake, "volume inspect "), 1, "{log}");
}

/// **A started runner's check reads its daemon once and its container again** (#7862): the start
/// changed the container, so it is inspected again after it; the daemon and the volume did not
/// change, and are not read again.
/// Seen red: two `info` runs, the daemon read again by the whole check after the start.
#[test]
fn a_started_runners_check_reads_its_container_again_and_nothing_else() {
    let mut stopped = inspected();
    stopped[0]["State"]["Running"] = false.into();
    let fake = FakeDocker::new(&inspected());
    fake.set("inspect-once", &stopped.to_string());
    assert_eq!(
        fake.docker()
            .resumed(&made())
            .map(|resumed| resumed.started),
        Ok(true)
    );
    let log = fake.file("log");
    assert_eq!(runs_of(&fake, "info "), 1, "{log}");
    assert_eq!(runs_of(&fake, "container inspect "), 2, "{log}");
    assert_eq!(runs_of(&fake, "volume inspect "), 1, "{log}");
}

/// **The daemon, the container and its home are read at once** (#7862, T6 Q2): each read waits,
/// in the stand-in, until all three have begun, and gives up after five seconds. Read one after
/// another, the first gives up, and the check is refused.
/// Seen red: refused, `docker info` read alone.
#[test]
fn a_containers_check_reads_its_daemon_container_and_home_at_once() {
    let fake = FakeDocker::new(&inspected());
    let dir = fake.dir.path();
    std::fs::create_dir(dir.join("together")).unwrap();
    stand_in::program(
        &dir.join("together"),
        "docker",
        &format!(
            "#!/bin/sh\ncase \"$1 $2\" in\n  'info '*|'container inspect'|'volume inspect') \
             touch '{dir}/arrived-'\"$1\"; n=0; \
             while [ \"$(ls '{dir}' | grep -c '^arrived-')\" -lt 3 ]; do \
             n=$((n+1)); [ $n -gt 100 ] && {{ echo \"$1 was read alone\" >&2; exit 1; }}; \
             sleep 0.05; done ;;\nesac\nexec '{docker}' \"$@\"\n",
            dir = dir.display(),
            docker = dir.join("docker").display(),
        ),
    );
    let docker = Docker::at(dir.join("together/docker")).with_settings_in(dir.join("settings"));
    assert_eq!(docker.check(&made()), Ok(()), "{}", fake.file("log"));
}

/// The stand-in's `docker info --format '{{json .}}'`, as a Docker of id `engine` with `options`
/// as its daemon's security options prints it.
pub(crate) fn info_of(engine: &str, options: &serde_json::Value) -> String {
    serde_json::json!({ "ID": engine, "SecurityOptions": options, "ServerErrors": [] }).to_string()
}

/// What the pin check of an engine found to be the pinned one reads and hands on (#7922).
fn pin_checked(docker: &Docker) -> String {
    docker.keep_for_the_daemon_check(docker.engine_id_read().expect("the engine answers"))
}

/// **On a cold link, the daemon's options are the pin's own `docker info`'s** (#7862, T6 Q2): the
/// engine's check through a forward just opened reads all of `docker info`, the daemon's security
/// options with it, and the container's check after it takes them from there. Taken once: the
/// next check reads them again.
/// Seen red: a second `docker info` (here answered as a whole info, which no check passes).
#[test]
fn a_cold_links_container_check_takes_the_daemon_from_the_pins_docker_info() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "info",
        &info_of(
            "ENGINE",
            &serde_json::json!(["name=seccomp,profile=builtin", "name=cgroupns"]),
        ),
    );
    let docker = fake
        .docker()
        .with_pin_clock_stopped_at(std::time::Instant::now())
        .keeping_what_its_pin_said();
    assert_eq!(pin_checked(&docker), "ENGINE");
    assert_eq!(
        docker.resumed(&made()).map(|resumed| resumed.started),
        Ok(false)
    );
    assert_eq!(runs_of(&fake, "info "), 1, "{}", fake.file("log"));
    // Taken once: the next check reads the daemon again, here as the whole info it can't pass.
    assert!(docker.check(&made()).is_err());
    assert!(runs_of(&fake, "info ") > 1, "{}", fake.file("log"));
}

/// **A daemon the pin's `docker info` says gives no built-in seccomp profile is refused as it
/// always was** (#7862): nothing is checked differently for where the options were read.
/// Seen red: "docker info did not say which security options its daemon has", the pin's info
/// not taken and the stand-in's whole info read as the options.
#[test]
fn a_daemon_the_pins_docker_info_finds_without_the_builtin_profile_is_refused() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "info",
        &info_of(
            "ENGINE",
            &serde_json::json!(["name=seccomp,profile=unconfined"]),
        ),
    );
    let docker = fake
        .docker()
        .with_pin_clock_stopped_at(std::time::Instant::now())
        .keeping_what_its_pin_said();
    assert_eq!(pin_checked(&docker), "ENGINE");
    let refused = docker.resumed(&made()).map(|_| ()).unwrap_err();
    assert_eq!(
        refused,
        check_daemon(&serde_json::json!(["name=seccomp,profile=unconfined"])).unwrap_err()
    );
    assert_eq!(runs_of(&fake, "info "), 1, "{}", fake.file("log"));
}

/// **A `docker` that was never a pool's pin keeps nothing of what `docker info` said** (#7862):
/// only the check of a pool's own link hands on what its pin read. A guard: it passed before the
/// hand-off, and fails if every `docker` kept what its info said.
#[test]
fn a_docker_not_pointed_at_a_pool_keeps_nothing_its_info_said() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "info",
        &info_of(
            "ENGINE",
            &serde_json::json!(["name=seccomp,profile=builtin"]),
        ),
    );
    let docker = fake.docker();
    assert_eq!(pin_checked(&docker), "ENGINE");
    assert!(docker.check(&made()).is_err(), "{}", fake.file("log"));
    assert!(runs_of(&fake, "info ") > 1, "{}", fake.file("log"));
}

/// **What the pin's `docker info` said stands for a few seconds, never longer** (#7922): on a link
/// the daemon's check follows the pin's within milliseconds, so what was read five seconds ago is
/// read again. The clock is the one handed in: `before` is read before the info is kept and
/// `after` after, so the bound is met on either side whatever the machine's speed.
/// Seen red: with the 30 s it had, what was read five seconds ago was taken.
#[test]
fn what_the_pins_docker_info_said_is_taken_up_to_its_few_seconds_and_never_after() {
    let fake = FakeDocker::new(&inspected());
    fake.set(
        "info",
        &info_of(
            "ENGINE",
            &serde_json::json!(["name=seccomp,profile=builtin"]),
        ),
    );
    let docker = fake.docker().keeping_what_its_pin_said();
    let five_seconds = std::time::Duration::from_secs(5);

    let before = std::time::Instant::now();
    assert_eq!(pin_checked(&docker), "ENGINE");
    assert_eq!(
        docker
            .pin_said
            .take_security_options_at(before + PIN_SAID_FOR),
        Some(serde_json::json!(["name=seccomp,profile=builtin"])),
        "taken at its bound"
    );

    assert_eq!(pin_checked(&docker), "ENGINE");
    let after = std::time::Instant::now();
    let late = after + PIN_SAID_FOR + std::time::Duration::from_millis(1);
    assert_eq!(docker.pin_said.take_security_options_at(late), None);

    assert_eq!(pin_checked(&docker), "ENGINE");
    let after = std::time::Instant::now();
    assert_eq!(
        docker
            .pin_said
            .take_security_options_at(after + five_seconds),
        None,
        "read five seconds ago"
    );
}

/// What the step guard wrote while `then` ran (#7182), at `debug` so a `docker` call is there too.
fn steps_said_while(then: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Said(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Said {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Said {
        type Writer = Said;
        fn make_writer(&'a self) -> Said {
            self.clone()
        }
    }
    let said = Said::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(said.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::DEBUG)
        .finish();
    tracing::subscriber::with_default(subscriber, then);
    String::from_utf8(said.0.lock().unwrap().clone()).unwrap()
}

fn step_line<'a>(out: &'a str, name: &str) -> &'a str {
    out.lines()
        .find(|line| line.contains(&format!("purlis: step {name} ")))
        .unwrap_or_else(|| panic!("no {name} line in {out}"))
}

/// **A runner's check names the step it is inside, and its start names the check** (#7182): the
/// rows with no parent are the ones a table sums; a `docker` call names none.
#[test]
fn a_container_check_inside_a_link_check_names_it_and_a_runner_start_names_the_check() {
    let mut stopped = inspected();
    stopped[0]["State"]["Running"] = false.into();
    let fake = FakeDocker::new(&stopped);
    let out = steps_said_while(|| {
        let link =
            purlis_session_protocol::steps::begin(purlis_session_protocol::steps::Name::LinkCheck);
        let _ = link.inside(|| fake.docker().resumed(&made()));
    });
    assert!(
        step_line(&out, "container_check").contains("(parent: link_check)"),
        "{out}"
    );
    assert!(
        step_line(&out, "runner_start").contains("(parent: container_check)"),
        "{out}"
    );
    assert!(
        !step_line(&out, "docker_container_inspect").contains("(parent:"),
        "{out}"
    );
    assert!(!step_line(&out, "link_check").contains("(parent:"), "{out}");
}

/// **Does a missing container fail the container check on a normal first start? No** (#7182):
/// the check runs for a runner that was made, so its container is there. Where Docker answers
/// "No such container" the runner was removed outside purlis (#4149), the link is refused, and the
/// step is a `container_check` refused, as it should be.
#[test]
fn a_container_docker_no_longer_has_is_a_container_check_refused() {
    let fake = FakeDocker::new(&inspected());
    stand_in::program(
        fake.dir.path(),
        "docker",
        &format!(
            "#!/bin/sh\ncase \"$1 $2\" in\n  'container inspect') echo 'Error: No such \
             container' >&2; exit 1 ;;\n  'info '*) case \"$*\" in *.ID*) cat '{engine}' \
             2>/dev/null || true ;; *) cat '{info}' ;; esac ;;\nesac\n",
            engine = fake.dir.path().join("engine").display(),
            info = fake.dir.path().join("info").display(),
        ),
    );
    let out = steps_said_while(|| {
        assert!(fake.docker().resumed(&made()).is_err());
    });
    assert!(
        step_line(&out, "container_check").contains("container_check refused after"),
        "{out}"
    );
}

/// **A runner whose container Docker no longer has was removed outside purlis** (#4149): the
/// person's cleanup took it, and Docker answers "No such container" to every check. It is told
/// apart from one only stopped or suspended, which Docker still lists, and says whether its
/// home volume, and so its sign-ins, went with it.
#[test]
fn a_runner_whose_container_docker_no_longer_lists_is_gone_with_or_without_its_home() {
    let fake = FakeDocker::new(&inspected());
    fake.set("containers", "");
    fake.set("volumes", "purlis-runner-first-home\n");
    assert_eq!(
        fake.docker().gone(&made()),
        Ok(Some(Gone { home_kept: true }))
    );
    fake.set("volumes", "purlis-runner-first-home-old\n");
    assert_eq!(
        fake.docker().gone(&made()),
        Ok(Some(Gone { home_kept: false }))
    );
}

/// **Only the engine that made a runner says it was removed** (#4166). Another engine lists no
/// container of its id either, and that says nothing of the runner.
#[test]
fn a_runner_is_removed_only_by_the_word_of_the_engine_that_made_it() {
    let fake = FakeDocker::new(&inspected());
    fake.set("containers", "");
    fake.set("volumes", "purlis-runner-first-home\n");
    fake.set("engine", "engine-a\n");
    assert_eq!(
        fake.docker().missing(&made(), Some("engine-a")),
        Ok(Some(Missing::Removed(Gone { home_kept: true })))
    );
    assert_eq!(
        fake.docker().missing(&made(), Some("engine-b")),
        Ok(Some(Missing::OnAnotherEngine))
    );
}

/// A runner made before the engine was kept is taken at Docker's word, as it was (#4166).
#[test]
fn a_runner_with_no_engine_kept_is_taken_at_dockers_word() {
    let fake = FakeDocker::new(&inspected());
    fake.set("containers", "");
    fake.set("engine", "engine-a\n");
    assert_eq!(
        fake.docker().missing(&made(), None),
        Ok(Some(Missing::Removed(Gone { home_kept: false })))
    );
}

/// An engine that does not say which it is cannot say a runner made on a known engine was
/// removed (#4166), and a runner it still lists is simply there.
#[test]
fn an_engine_that_names_itself_not_says_nothing_of_a_runner_kept_with_one() {
    let fake = FakeDocker::new(&inspected());
    fake.set("containers", "");
    assert!(fake.docker().missing(&made(), Some("engine-a")).is_err());
    fake.set("containers", &format!("{ID}\n"));
    assert_eq!(fake.docker().missing(&made(), Some("engine-a")), Ok(None));
}

/// A home's `CreatedAt` is read as Docker printed it, not as a time (#4167).
#[test]
fn a_homes_created_at_is_read_as_docker_printed_it() {
    let fake = FakeDocker::new(&inspected());
    assert_eq!(fake.docker().home_created(&made()), Ok(None));
    fake.set(
        "volume",
        r#"[{"CreatedAt":"2026-10-31 20:41:07 +0000 UTC"}]"#,
    );
    assert_eq!(
        fake.docker().home_created(&made()),
        Ok(Some("2026-10-31 20:41:07 +0000 UTC".to_owned()))
    );
}

/// A runner stopped or suspended is still listed by Docker, so it is not gone: it resumes as
/// before (#4149).
#[test]
fn a_stopped_runner_docker_still_lists_is_not_gone() {
    let mut stopped = inspected();
    stopped[0]["State"]["Running"] = false.into();
    let fake = FakeDocker::new(&stopped);
    fake.set("containers", &format!("{ID}\n"));
    assert_eq!(fake.docker().gone(&made()), Ok(None));
}

/// A Docker that does not answer says nothing of the runner: it is away, never taken as gone.
#[test]
fn a_docker_that_does_not_list_says_no_runner_is_gone() {
    let fake = FakeDocker::new(&inspected());
    std::fs::write(
        fake.file_path("docker"),
        "#!/bin/sh\necho 'Cannot connect to the Docker daemon' >&2\nexit 1\n",
    )
    .unwrap();
    assert!(fake.docker().gone(&made()).is_err());
}

/// The earlier profile as `docker inspect` writes it back.
fn earlier_seccomp() -> String {
    let profile: serde_json::Value = serde_json::from_str(EARLIER_SECCOMP_PROFILE).expect("JSON");
    format!("seccomp={profile}")
}

/// D-2050-26: only an image whose `purlis` holds what it starts from namespaces is made with the
/// profile that lets the browser engine make its sandbox; any other gets the earlier profile, and
/// is linked on it.
#[test]
fn a_runner_whose_purlis_holds_nothing_from_namespaces_is_made_with_the_earlier_profile() {
    let mut earlier = inspected();
    earlier[0]["HostConfig"]["SecurityOpt"] =
        serde_json::json!(["no-new-privileges", earlier_seccomp()]);
    let fake = FakeDocker::new(&earlier);
    fake.set("holds", "1");
    let made = fake
        .docker()
        .make(&runner())
        .expect("made on the earlier profile");
    assert_eq!(made.container.as_str(), ID);
    let log = fake.file("log");
    assert!(log.contains("--entrypoint /usr/local/bin/purlis"), "{log}");
    assert!(log.contains(EARLIER_SECCOMP_FILE), "{log}");
    assert!(!log.contains(SECCOMP_FILE), "{log}");

    // An image whose purlis holds them is made with the runner's own; one made so on the earlier
    // profile anyway is refused and removed.
    let fake = FakeDocker::new(&earlier);
    assert!(fake.docker().make(&runner()).is_err());
    let fake = FakeDocker::new(&inspected());
    assert!(fake.docker().make(&runner()).is_ok());
    assert!(fake.file("log").contains(SECCOMP_FILE));
}

/// The id the fake engine gives a probe's container.
const PROBE_ID: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";

/// **The probe of an image's `purlis` names no container, and removes only its own** (#3702): a
/// runner may be named `<pool>-probe`, and making pool `<pool>`'s runner leaves it be.
#[test]
fn a_pool_named_after_another_with_probe_survives_that_pools_runner_being_made() {
    let mut earlier = inspected();
    earlier[0]["HostConfig"]["SecurityOpt"] =
        serde_json::json!(["no-new-privileges", earlier_seccomp()]);
    let fake = FakeDocker::new(&earlier);
    fake.set("holds", "1");
    fake.docker()
        .make(&runner())
        .expect("made on the earlier profile");

    let log = fake.file("log");
    assert!(!log.contains("purlis-runner-first-probe"), "{log}");
    let probe = log
        .lines()
        .find(|line| line.contains("_no-namespaces"))
        .expect("the probe ran");
    assert!(!probe.contains("--name"), "{probe}");
    assert!(probe.contains("--cidfile"), "{probe}");
    // Its own container, by the id the engine gave it, and nothing else of a probe's.
    assert!(log.contains(&format!("rm --force {PROBE_ID}\n")), "{log}");
    assert_eq!(
        log.lines().filter(|line| line.starts_with("rm ")).count(),
        1,
        "{log}"
    );
}

/// D-2050-26: a runner on the profile that lets the browser engine make namespaces, whose purlis
/// does not hold its programs from them, is not linked.
#[test]
fn a_runner_on_the_engines_profile_whose_purlis_holds_nothing_is_not_linked() {
    let fake = FakeDocker::new(&inspected());
    assert_eq!(fake.docker().check(&made()), Ok(()));
    fake.set("holds", "1");
    let refused = fake.docker().check(&made()).unwrap_err();
    assert!(
        refused.0.contains("does not hold its programs"),
        "{refused}"
    );
    // A runner on the earlier profile is not asked.
    let mut earlier = inspected();
    earlier[0]["HostConfig"]["SecurityOpt"] =
        serde_json::json!(["no-new-privileges", earlier_seccomp()]);
    let fake = FakeDocker::new(&earlier);
    fake.set("holds", "1");
    assert_eq!(fake.docker().check(&made()), Ok(()));
}

/// What Docker says of a container's latest run is read in seconds (#3492): a time Docker never
/// set (`0001-01-01T00:00:00Z`, a container never started) is no time, and so is one it did not
/// write as RFC 3339.
#[test]
fn a_containers_latest_run_is_read_in_seconds_and_an_unset_time_is_none() {
    let mut running = inspected();
    running[0]["State"]["StartedAt"] = "2026-10-26T09:00:00.123456789Z".into();
    running[0]["State"]["FinishedAt"] = "0001-01-01T00:00:00Z".into();
    assert_eq!(
        ran(&running),
        Ran {
            running: true,
            started: Some(1_793_005_200),
            finished: None,
        }
    );
    let mut stopped = inspected();
    stopped[0]["State"] = serde_json::json!({
        "Running": false,
        "StartedAt": "2026-10-26T11:00:00+02:00",
        "FinishedAt": "yesterday",
    });
    assert_eq!(
        ran(&stopped),
        Ran {
            running: false,
            started: Some(1_793_005_200),
            finished: None,
        }
    );
}

// ---------------------------------------------------------------------------------------------
// Every run that only reads is held to a time (#3546)

/// A `docker` that never answers anything, in `dir`, its reads held to `within`: a read is
/// ended at its time whether or not a loaded machine has started the stand-in's shell yet.
fn a_wedged_docker(dir: &std::path::Path, within: std::time::Duration) -> Docker {
    stand_in::program(dir, "docker", "#!/bin/sh\nexec sleep 30\n");
    Docker::at(dir.join("docker"))
        .with_settings_in(dir.join("settings"))
        .within(within)
}

#[test]
fn every_run_that_only_reads_is_ended_when_its_time_is_up_and_says_it_did_not_answer() {
    let dir = tempfile::tempdir().unwrap();
    let docker = a_wedged_docker(dir.path(), std::time::Duration::from_millis(300));
    let made = made();
    type Read<'a> = Box<dyn Fn() -> Option<String> + 'a>;
    let reads: [(&str, Read<'_>); 5] = [
        ("ran", Box::new(|| docker.ran(&made).err().map(|why| why.0))),
        (
            "running",
            Box::new(|| docker.running(&made).err().map(|why| why.0)),
        ),
        (
            "check",
            Box::new(|| docker.check(&made).err().map(|why| why.0)),
        ),
        (
            "version_of",
            Box::new(|| docker.version_of(&made).err().map(|why| why.0)),
        ),
        (
            "made_suspending",
            Box::new(|| docker.made_suspending(&made).err().map(|why| why.0)),
        ),
    ];
    for (read, asked) in reads {
        let started = std::time::Instant::now();
        let why = asked().unwrap_or_else(|| panic!("{read} answered a docker that never does"));
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "{read} waited past its time"
        );
        assert!(why.contains("did not answer within"), "{read}: {why}");
    }
}

/// **A time that is up for a run only once its stand-in says it is waiting** (#8553): by the
/// file `dir/waiting.<its process id>`, which the stand-in writes as it stops answering. Never
/// a moment before, however slowly a loaded machine starts the stand-in's shell; and named as
/// `said` where a refusal names it.
fn up_once_waiting(dir: &std::path::Path, said: std::time::Duration) -> crate::boundedrun::Within {
    let dir = dir.to_owned();
    crate::boundedrun::Within::When {
        said,
        up: std::sync::Arc::new(move |pid| dir.join(format!("waiting.{pid}")).exists()),
    }
}

/// A `docker` whose reads answer at once and whose pull, once a read's time would be up for it
/// (it says it is waiting), goes on until its own time has been looked at (#8553), in `dir`.
/// A read's time is up only for a run that says it is waiting ([`up_once_waiting`]); a pull's
/// never is, and each look at it while it waits is marked `dir/looked.<its process id>`. So a
/// pull held to a read's time is ended, whatever the machine's load, and one held to its own
/// is waited for.
fn a_docker_whose_pull_outlasts_a_reads_time(dir: &std::path::Path) -> Docker {
    let at = dir.display().to_string();
    stand_in::program(
        dir,
        "docker",
        &format!(
            "#!/bin/sh\ncase \"$1 $2\" in\n  \
             'pull '*) touch '{at}/waiting.'$$; n=0; \
             until [ -f '{at}/looked.'$$ ]; do \
             n=$((n+1)); [ $n -gt 600 ] && exit 1; sleep 0.05; done; \
             rm -f '{at}/waiting.'$$; touch '{at}/pulled' ;;\n  \
             'image inspect') [ -f '{at}/pulled' ] || exit 1; \
             echo '[{{\"Config\":{{\"User\":\"10001:10001\",\"Env\":[\"HOME=/home/purlis\"]}}}}]' ;;\n  \
             *) exit 1 ;;\nesac\n"
        ),
    );
    let looked = dir.to_owned();
    Docker::at(dir.join("docker"))
        .with_settings_in(dir.join("settings"))
        .within(up_once_waiting(dir, std::time::Duration::from_secs(2)))
        .pulls_within(crate::boundedrun::Within::When {
            said: std::time::Duration::from_secs(60),
            up: std::sync::Arc::new(move |pid| {
                if looked.join(format!("waiting.{pid}")).exists() {
                    let _ = std::fs::write(looked.join(format!("looked.{pid}")), "");
                }
                false
            }),
        })
}

#[test]
fn a_pull_is_not_held_to_the_time_of_a_read() {
    let dir = tempfile::tempdir().unwrap();
    let docker = a_docker_whose_pull_outlasts_a_reads_time(dir.path());
    assert_eq!(
        docker.declared(&image()).unwrap(),
        (User::new(10001, 10001).unwrap(), "/home/purlis".to_owned()),
        "a pull that takes longer than a read may is waited for"
    );
}

/// A `docker` that holds no image and whose pull never ends, in `dir`, its pulls held to
/// `within` (#8489).
fn a_docker_whose_pull_never_ends(dir: &std::path::Path, within: std::time::Duration) -> Docker {
    stand_in::program(
        dir,
        "docker",
        "#!/bin/sh\ncase \"$1 $2\" in\n  \
         'pull '*) exec sleep 60 ;;\n  \
         *) exit 1 ;;\nesac\n",
    );
    Docker::at(dir.join("docker"))
        .with_settings_in(dir.join("settings"))
        .pulls_within(within)
}

/// **A runner image's download that never ends is ended at its time** (#8489): Add pool, Make
/// it again, a pool's follow and its changes all read the image through [`Docker::declared`],
/// and a registry that stalls held them for ever.
#[test]
fn a_runner_images_download_that_never_ends_is_ended_at_its_time_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let docker = a_docker_whose_pull_never_ends(dir.path(), std::time::Duration::from_secs(2));
    let started = std::time::Instant::now();
    let why = docker.declared(&image()).unwrap_err();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "it waited past its time: {:?}",
        started.elapsed()
    );
    assert!(
        why.0
            .contains("the runner image's download did not finish within 2 seconds"),
        "{why}"
    );
}

/// **Doctor's download of the runner image is held to the same time** (#8489).
#[test]
fn doctors_download_that_never_ends_is_ended_at_its_time_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let within = std::time::Duration::from_secs(2);
    let docker = a_docker_whose_pull_never_ends(dir.path(), within);
    let started = std::time::Instant::now();
    let why = docker.pull(&image()).unwrap_err();
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert!(
        matches!(why, Pulled::Late(late) if late == within),
        "it is said apart as late: {why:?}"
    );
}

/// **A download of a runner image is a step of the contract, under way for the Start it is
/// for** (#8489): what Pool setup's Create reads while it waits, and the log's `image_pull` line.
#[test]
fn a_runner_images_download_is_the_image_pull_step_under_way_for_its_start() {
    use purlis_session_protocol::steps;
    let dir = tempfile::tempdir().unwrap();
    let docker = a_docker_whose_pull_never_ends(dir.path(), std::time::Duration::from_secs(3));
    let id = steps::StartId::mint();
    // Held for the test's length: a Start that is dropped is over.
    let _starting = steps::starting(id.clone());
    let context = steps::current();
    let pulling = std::thread::spawn(move || context.run(|| docker.declared(&image())));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut seen = None;
    while seen.is_none() && std::time::Instant::now() < deadline {
        seen = steps::under_way_for(&id);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(seen, Some("image_pull"));
    assert!(pulling.join().unwrap().is_err());
    assert_eq!(
        steps::under_way_for(&id),
        None,
        "it is not under way once it ends"
    );
}

/// A `docker` whose every run is logged in `dir/log`, that never answers an inspect or an
/// `info`, and pulls at once. Each read's time is up once it is logged and says it is waiting
/// ([`up_once_waiting`], #8553), so none is ended before it is logged.
fn a_docker_that_never_answers_a_read(dir: &std::path::Path) -> Docker {
    let at = dir.display().to_string();
    stand_in::program(
        dir,
        "docker",
        &format!(
            "#!/bin/sh\necho \"$*\" >> '{at}/log'\ncase \"$1 $2\" in\n  \
             'pull '*) ;;\n  \
             *) touch '{at}/waiting.'$$; exec sleep 30 ;;\nesac\n"
        ),
    );
    Docker::at(dir.join("docker"))
        .with_settings_in(dir.join("settings"))
        .within(up_once_waiting(dir, std::time::Duration::from_secs(2)))
}

#[test]
fn an_image_inspect_that_does_not_answer_pulls_nothing_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let why = a_docker_that_never_answers_a_read(dir.path())
        .declared(&image())
        .unwrap_err();
    assert!(why.0.contains("did not answer within"), "{why}");
    let log = std::fs::read_to_string(dir.path().join("log")).unwrap_or_default();
    assert!(!log.contains("pull"), "{log}");
}

#[test]
fn an_engine_that_does_not_answer_is_not_asked_again_as_a_podman() {
    let dir = tempfile::tempdir().unwrap();
    let why = a_docker_that_never_answers_a_read(dir.path())
        .check(&made())
        .unwrap_err();
    assert!(why.0.contains("did not answer within"), "{why}");
    let log = std::fs::read_to_string(dir.path().join("log")).unwrap_or_default();
    assert_eq!(
        log.lines().filter(|line| line.starts_with("info")).count(),
        1,
        "{log}"
    );
}

/// What `docker system df -v` prints, cut to its sections (Docker 27).
const DOCKER_DF: &str = "Images space usage:

REPOSITORY                    TAG       IMAGE ID       CREATED       SIZE      SHARED SIZE   UNIQUE SIZE   CONTAINERS
ghcr.io/purlis/purlis-runner  <none>    0123456789ab   2 days ago    412MB     0B            412MB         2

Containers space usage:

CONTAINER ID   IMAGE          COMMAND                  LOCAL VOLUMES   SIZE      CREATED       STATUS                   NAMES
0123456789ab   0123456789ab   \"purlis serve\"           1               4.1kB     2 days ago    Exited (0) 3 hours ago   purlis-runner-first

Local Volumes space usage:

VOLUME NAME                 LINKS     SIZE
purlis-runner-first-home    1         1.234GB
purlis-runner-second-home   1         0B
someone-elses               0         512kB

Build cache usage: 0B

CACHE ID   CACHE TYPE   SIZE      CREATED   LAST USED   USAGE     SHARED
";

/// What `podman system df -v` prints of its volumes (Podman 5).
const PODMAN_DF: &str = "Images space usage:

REPOSITORY  TAG  IMAGE ID  CREATED  SIZE  SHARED SIZE  UNIQUE SIZE  CONTAINERS

Containers space usage:

CONTAINER ID  IMAGE  COMMAND  LOCAL VOLUMES  SIZE  CREATED  STATUS  NAMES

Local Volumes space usage:

VOLUME NAME               LINKS       SIZE
purlis-runner-first-home  1           20.48MB
";

#[test]
fn the_disk_each_volume_holds_is_read_from_what_docker_system_df_prints() {
    let held = homes_held(DOCKER_DF).unwrap();
    assert_eq!(
        held.get("purlis-runner-first-home"),
        Some(&Some(1_234_000_000))
    );
    assert_eq!(held.get("purlis-runner-second-home"), Some(&Some(0)));
    assert_eq!(held.get("someone-elses"), Some(&Some(512_000)));
    // Nothing of another section is taken for a volume.
    assert_eq!(held.len(), 3, "{held:?}");
}

#[test]
fn the_disk_each_volume_holds_is_read_from_what_podman_system_df_prints() {
    let held = homes_held(PODMAN_DF).unwrap();
    assert_eq!(
        held.get("purlis-runner-first-home"),
        Some(&Some(20_480_000))
    );
    assert_eq!(held.len(), 1, "{held:?}");
}

/// **A volume Docker lists is listed, whatever it says of its size** (#3856): one whose size is not
/// written as Docker writes one, or is not there, is kept with no size, never left out.
#[test]
fn a_volume_whose_size_is_not_written_as_docker_writes_one_is_listed_with_none() {
    let held = homes_held(
        "Local Volumes space usage:\n\nVOLUME NAME LINKS SIZE\na 1 12.3QB\nb 1 N/A\nc 1 -1B\nd 1 7B\ne 1\n",
    )
    .unwrap();
    assert_eq!(
        held.into_iter().collect::<Vec<_>>(),
        vec![
            ("a".to_owned(), None),
            ("b".to_owned(), None),
            ("c".to_owned(), None),
            ("d".to_owned(), Some(7)),
            ("e".to_owned(), None),
        ]
    );
}

/// An engine with no volume prints the table with its header alone, which is read: none is there.
#[test]
fn a_volumes_table_with_no_volume_in_it_is_read_as_none() {
    let held = homes_held("Local Volumes space usage:\n\nVOLUME NAME   LINKS     SIZE\n\n");
    assert_eq!(held, Ok(std::collections::BTreeMap::new()));
}

/// **An answer without the table, or with a header purlis does not know, is not a read** (#3856):
/// taken as one, every home counted as not listed, and the pool as holding 0 B.
#[test]
fn an_answer_with_no_volumes_table_purlis_knows_is_a_read_that_failed() {
    for printed in [
        "",
        "Images space usage:\n\nREPOSITORY TAG\n",
        "Local Volumes space usage:\n",
        "Local Volumes space usage:\n\nNAME   DRIVER   USED\npurlis-runner-first-home local 7B\n",
        "Local Volumes space usage:\n\nVOLUME NAME   SIZE   LINKS\npurlis-runner-first-home 7B 1\n",
    ] {
        let why = homes_held(printed).unwrap_err();
        assert!(why.0.contains("volumes"), "{printed:?}: {why}");
    }
}

#[test]
fn the_disk_volumes_hold_is_read_by_system_df_alone_starting_nothing() {
    let fake = FakeDocker::new(&inspected());
    fake.set("df", DOCKER_DF);
    let held = fake.docker().homes_held().unwrap();
    assert_eq!(
        held.get("purlis-runner-first-home"),
        Some(&Some(1_234_000_000))
    );
    assert_eq!(fake.file("log").trim(), "system df --verbose");
}

/// Runs [`COPY_PROFILES`] by the shell, as in the new runner's image, from the home `from` to
/// the home `to`: whether it ended well.
#[cfg(unix)]
fn carried(from: &std::path::Path, to: &std::path::Path) -> std::process::Output {
    carried_leaving(from, to, "")
}

/// [`carried`], leaving the profiles in `skip`.
#[cfg(unix)]
fn carried_leaving(
    from: &std::path::Path,
    to: &std::path::Path,
    skip: &str,
) -> std::process::Output {
    carried_under(from, to, skip, &[])
}

/// [`carried_leaving`], in an image whose environment sets `env`.
#[cfg(unix)]
fn carried_under(
    from: &std::path::Path,
    to: &std::path::Path,
    skip: &str,
    env: &[(&str, &str)],
) -> std::process::Output {
    let mut command = std::process::Command::new("/bin/sh");
    for name in ["PURLIS_DATA_HOME", "XDG_DATA_HOME", "CODEX_HOME"] {
        command.env_remove(name);
    }
    command
        .envs(env.iter().copied())
        .arg("-c")
        .arg(COPY_PROFILES)
        .arg("sh")
        .arg(from)
        .arg(to)
        .arg(crate::profilestore::carried_under_a_runner_home())
        .arg(crate::profilestore::carried_under_an_old_runner_home())
        .arg(skip)
        .args(crate::profilestore::carried_in_a_runner_home());
    crate::forklock::output(&mut command).unwrap()
}

/// **A profile signed out of the pool is not carried** (#4145): by a profile's own folder or a
/// harness's default one, and every other profile still is.
#[cfg(unix)]
#[test]
fn a_carry_leaves_a_profile_signed_out_of_the_pool() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let profiles = from.path().join(".local/share/purlis/profiles");
    for name in ["gone", "gone-too", "kept"] {
        let folder = profiles.join(name).join("config");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(".credentials.json"), name).unwrap();
    }
    std::fs::create_dir_all(from.path().join(".claude")).unwrap();
    std::fs::write(from.path().join(".claude/.credentials.json"), "own").unwrap();
    std::fs::create_dir_all(to.path().join(".local/share/purlis")).unwrap();

    let out = carried_leaving(from.path(), to.path(), "gone:claude");
    assert!(out.status.success(), "{out:?}");

    let stage = the_batch(to.path());
    assert!(!stage.join("gone").exists());
    assert!(!stage.join("claude").exists());
    assert_eq!(
        std::fs::read_to_string(stage.join("gone-too/config/.credentials.json")).unwrap(),
        "gone-too",
        "a name that only begins as a signed-out one's is carried"
    );
    assert_eq!(
        std::fs::read_to_string(stage.join("kept/config/.credentials.json")).unwrap(),
        "kept"
    );
}

/// Where a runner with the home `to` reads what was carried: under its data home, as it spells it
/// (`crate::datahome`).
#[cfg(unix)]
fn the_stage(to: &std::path::Path) -> std::path::PathBuf {
    crate::profilestore::carried_in(&crate::names::DATA_HOME.folder_at(&to.join(".local/share")))
}

/// **A carry never moves a running runner's data home** (only a migration makes the purlis
/// spelling, `crate::names`): a runner's data home under the old spelling stays there, its
/// profiles and projects with it, and what was carried is where it reads it.
#[cfg(unix)]
#[test]
fn a_carry_goes_under_the_data_home_the_runner_has() {
    for (spelling, makes) in [("charter", true), ("purlis", true), ("charter", false)] {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let signed_in = from
            .path()
            .join(".local/share/purlis/profiles/work/config/.credentials.json");
        std::fs::create_dir_all(signed_in.parent().unwrap()).unwrap();
        std::fs::write(&signed_in, "{}").unwrap();
        let data = to.path().join(".local/share").join(spelling);
        if makes {
            std::fs::create_dir_all(&data).unwrap();
        }
        let out = carried(from.path(), to.path());
        assert!(out.status.success(), "{out:?}");
        assert!(the_batch(to.path()).join("work").is_dir());
        assert_eq!(
            to.path().join(".local/share/purlis").exists(),
            makes && spelling == "purlis",
            "the purlis spelling is made by a migration alone"
        );
    }
}

/// **An image that names its data home by a variable carries nothing**: its runner reads that
/// folder, so what is carried would wait where no keep takes it in.
#[cfg(unix)]
#[test]
fn an_image_naming_its_data_home_carries_nothing() {
    for name in ["PURLIS_DATA_HOME", "XDG_DATA_HOME", "CODEX_HOME"] {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let signed_in = from
            .path()
            .join(".local/share/purlis/profiles/work/config/.credentials.json");
        std::fs::create_dir_all(signed_in.parent().unwrap()).unwrap();
        std::fs::write(&signed_in, "{}").unwrap();

        let out = carried_under(from.path(), to.path(), "", &[(name, "/elsewhere")]);

        assert!(!out.status.success(), "{name}: {out:?}");
        assert!(!to.path().join(".local").exists(), "{name}");
    }
}

/// **A link or a file where the purlis spelling goes carries nothing**: never to the old
/// spelling, where a runner reading the purlis one through the link would not find it.
#[cfg(unix)]
#[test]
fn a_link_for_the_data_home_carries_nothing() {
    for plant in [
        (|at: &std::path::Path| std::os::unix::fs::symlink("/nowhere", at).unwrap())
            as fn(&std::path::Path),
        |at| std::fs::write(at, "a file").unwrap(),
    ] {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let signed_in = from
            .path()
            .join(".local/share/purlis/profiles/work/config/.credentials.json");
        std::fs::create_dir_all(signed_in.parent().unwrap()).unwrap();
        std::fs::write(&signed_in, "{}").unwrap();
        let share = to.path().join(".local/share");
        std::fs::create_dir_all(&share).unwrap();
        plant(&share.join("purlis"));

        let out = carried(from.path(), to.path());

        assert!(!out.status.success(), "{out:?}");
        assert!(!share.join("charter").exists());
    }
}

/// The one batch a carry made under the home `to`.
#[cfg(unix)]
fn the_batch(to: &std::path::Path) -> std::path::PathBuf {
    let stage = the_stage(to);
    let batches: Vec<_> = std::fs::read_dir(&stage)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(batches.len(), 1, "{batches:?}");
    batches[0].clone()
}

/// **A carry takes a drained runner's sign-ins and nothing else** (#4011, #4055): each made
/// profile's sign-in file, and each harness's own sign-in file under the harness's name, into a
/// batch of its own under the new data home, with nothing written in a harness's folder. Not a
/// setting, hook or instruction of a harness, not the profiles' records, the runner's identity,
/// its harness installs or its projects, and never a link.
#[cfg(unix)]
#[test]
fn a_carry_takes_the_sign_ins_of_a_home_and_nothing_else() {
    use std::os::unix::fs::PermissionsExt;
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let put = |root: &std::path::Path, path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    let old = from.path();
    for (path, text) in [
        (
            ".local/share/purlis/profiles/work/config/.credentials.json",
            "work's sign-in",
        ),
        (
            ".local/share/purlis/profiles/work/config/settings.json",
            "work's hooks",
        ),
        (
            ".local/share/purlis/profiles/gpt/config/auth.json",
            "gpt's sign-in",
        ),
        (
            ".local/share/purlis/profiles/oc/data/opencode/auth.json",
            "oc's sign-in",
        ),
        (".local/share/purlis/harnesses/claude/2.1.0/claude", ""),
        (".config/purlis/profiles.json", "{}"),
        (".config/purlis/peers.json", "old peers"),
        (".claude/.credentials.json", "claude's sign-in"),
        (".claude/settings.json", "claude's hooks"),
        (".claude.json", "{}"),
        (".codex/auth.json", "codex's sign-in"),
        (".config/opencode/opencode.json", "{}"),
    ] {
        put(old, path, text);
    }
    std::fs::create_dir_all(old.join(".local/share/opencode")).unwrap();
    std::os::unix::fs::symlink(
        old.join(".config/purlis/peers.json"),
        old.join(".local/share/opencode/auth.json"),
    )
    .unwrap();
    put(
        old,
        &format!(
            ".local/share/purlis/profiles/{}",
            crate::profilestore::DEFAULTS_HELD
        ),
        "",
    );
    put(to.path(), ".codex/auth.json", "the new runner's own");

    let ran = carried(old, to.path());
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );

    let batch = the_batch(to.path());
    let read = |path: &str| std::fs::read_to_string(batch.join(path)).ok();
    assert_eq!(
        read("work/config/.credentials.json").as_deref(),
        Some("work's sign-in")
    );
    assert_eq!(
        std::fs::metadata(batch.join("work/config/.credentials.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        read("gpt/config/auth.json").as_deref(),
        Some("gpt's sign-in")
    );
    assert_eq!(
        read("oc/data/opencode/auth.json").as_deref(),
        Some("oc's sign-in")
    );
    assert_eq!(
        read("claude/config/.credentials.json").as_deref(),
        Some("claude's sign-in")
    );
    assert_eq!(
        read("codex/config/auth.json").as_deref(),
        Some("codex's sign-in")
    );
    // Nothing is written in a harness's folder of the new home: its own stays as it was.
    assert_eq!(
        std::fs::read_to_string(to.path().join(".codex/auth.json")).unwrap(),
        "the new runner's own"
    );
    for not in [
        ".claude",
        ".local/share/purlis/profiles/work",
        ".config",
        ".claude.json",
        ".local/share/opencode",
    ] {
        assert!(
            std::fs::symlink_metadata(to.path().join(not)).is_err(),
            "{not} was written"
        );
    }
    for not in [
        "work/config/settings.json",
        "opencode/data/opencode/auth.json",
    ] {
        assert!(
            std::fs::symlink_metadata(batch.join(not)).is_err(),
            "{not} was carried"
        );
    }
    // A folder the copy makes is the runner's user's alone.
    let mode = std::fs::metadata(&batch).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
}

/// **A carry writes nothing through a link the new home has on its way** (#4055): the new
/// runner serves chats as it runs, so a link where the carry's folder would be, to a folder a
/// chat reads, is refused and nothing is carried there or anywhere.
#[cfg(unix)]
#[test]
fn a_carry_writes_nothing_through_a_link_on_its_way() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let signed = from
        .path()
        .join(".local/share/purlis/profiles/work/config/.credentials.json");
    std::fs::create_dir_all(signed.parent().unwrap()).unwrap();
    std::fs::write(&signed, "claude's sign-in").unwrap();
    let project = to.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let stage = to
        .path()
        .join(crate::profilestore::carried_under_a_runner_home());
    std::fs::create_dir_all(stage.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("../../../../project", &stage).unwrap();

    carried(from.path(), to.path());

    assert_eq!(std::fs::read_dir(&project).unwrap().count(), 0);
}

/// **A runner that left no mark carries no default-folder sign-in**: its profiles' it does.
#[cfg(unix)]
#[test]
fn a_runner_with_no_mark_carries_no_default_folder() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for file in [
        ".claude/.credentials.json",
        ".local/share/purlis/profiles/work/config/.credentials.json",
    ] {
        let at = from.path().join(file);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, "a sign-in").unwrap();
    }

    let ran = carried(from.path(), to.path());

    assert!(ran.status.success(), "{ran:?}");
    let batch = the_batch(to.path());
    assert!(batch.join("work").is_dir());
    assert!(!batch.join("claude").exists());
}

/// **opencode's default-folder sign-in is carried only from a runner that keeps its opencode
/// chats out of that folder** (ruled 2026-11-08): one that left the older mark alone carries
/// Claude Code's and Codex's, and not opencode's; one that left both carries opencode's too,
/// under the harness's name.
#[cfg(unix)]
#[test]
fn opencodes_default_folder_is_carried_only_from_a_runner_that_left_its_mark() {
    for opencode_held in [false, true] {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        for (file, text) in [
            (".claude/.credentials.json", "claude's sign-in"),
            (".local/share/opencode/auth.json", "opencode's sign-in"),
        ] {
            let at = from.path().join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        let marks = from.path().join(".local/share/purlis/profiles");
        std::fs::create_dir_all(&marks).unwrap();
        std::fs::write(marks.join(crate::profilestore::DEFAULTS_HELD), "").unwrap();
        if opencode_held {
            std::fs::write(marks.join(crate::profilestore::OPENCODE_DEFAULT_HELD), "").unwrap();
        }

        let ran = carried(from.path(), to.path());

        assert!(ran.status.success(), "{ran:?}");
        let batch = the_batch(to.path());
        assert_eq!(
            std::fs::read_to_string(batch.join("claude/config/.credentials.json")).unwrap(),
            "claude's sign-in"
        );
        assert_eq!(
            std::fs::read_to_string(batch.join("opencode/data/opencode/auth.json")).ok(),
            opencode_held.then(|| "opencode's sign-in".to_owned()),
            "with its mark: {opencode_held}"
        );
    }
}

/// **A runner's marks are read only in its data home**: a folder of another name under
/// `.local/share`, which a chat could make, leaves no mark, and every spelling of the data home is
/// looked in.
#[cfg(unix)]
#[test]
fn a_mark_counts_only_in_the_runners_data_home() {
    let spellings: Vec<&str> = crate::names::DATA_HOME.spellings().collect();
    assert!(
        COPY_PROFILES.contains(&format!("for data in {}; do", spellings.join(" "))),
        "the script looks in every spelling: {spellings:?}"
    );
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let signed = from.path().join(".claude/.credentials.json");
    std::fs::create_dir_all(signed.parent().unwrap()).unwrap();
    std::fs::write(&signed, "a sign-in").unwrap();
    let elsewhere = from.path().join(".local/share/made-by-a-chat/profiles");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join(crate::profilestore::DEFAULTS_HELD), "").unwrap();

    let ran = carried(from.path(), to.path());

    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(std::fs::read_dir(the_stage(to.path())).unwrap().count(), 0);
}

/// **A carry takes nothing through a link inside the old home either**: a profile's folder that
/// is a link to a harness's default folder there is passed over.
#[cfg(unix)]
#[test]
fn a_carry_takes_nothing_through_a_link_inside_the_old_home() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let own = from.path().join(".claude");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join(".credentials.json"), "the default folder's").unwrap();
    let profile = from.path().join(".local/share/purlis/profiles/work");
    std::fs::create_dir_all(&profile).unwrap();
    std::os::unix::fs::symlink(&own, profile.join("config")).unwrap();

    let ran = carried(from.path(), to.path());

    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(std::fs::read_dir(the_stage(to.path())).unwrap().count(), 0);
}

/// A home with no sign-in carries nothing, and a sign-in that cannot be read is passed over: the
/// copy ends well either way, so it never holds a pool back.
#[cfg(unix)]
#[test]
fn a_home_with_no_sign_in_or_one_unread_carries_nothing_and_ends_well() {
    use std::os::unix::fs::PermissionsExt;
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let ran = carried(from.path(), to.path());
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let stage = the_stage(to.path());
    assert_eq!(std::fs::read_dir(&stage).unwrap().count(), 0);

    let locked = from
        .path()
        .join(".local/share/purlis/profiles/work/config/.credentials.json");
    std::fs::create_dir_all(locked.parent().unwrap()).unwrap();
    std::fs::write(&locked, "codex's sign-in").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let ran = carried(from.path(), to.path());
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

/// **A carry takes nothing a folder linked out of the old home holds** (#4055): a profile's
/// folder in the old home that is a link to the new home's own sign-in is passed over.
#[cfg(unix)]
#[test]
fn a_carry_takes_nothing_through_a_link_out_of_the_old_home() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let own = to.path().join(".claude");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join(".credentials.json"), "the new runner's own").unwrap();
    let profile = from.path().join(".local/share/purlis/profiles/work");
    std::fs::create_dir_all(&profile).unwrap();
    std::os::unix::fs::symlink(&own, profile.join("config")).unwrap();

    let ran = carried(from.path(), to.path());
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );

    let stage = the_stage(to.path());
    assert_eq!(std::fs::read_dir(&stage).unwrap().count(), 0);
}

/// **A sign-out that asks has a terminal, on the engine shown to be the person's** (#4124).
#[test]
fn a_sign_out_in_a_terminal_is_typed_with_a_terminal() {
    let args = made().sign_out_in_a_terminal_args("work");
    assert_eq!(args[..2], ["exec", "-it"]);
    assert_eq!(args[args.len() - 3..], ["profile", "sign-out", "work"]);
}

/// **A standing is asked with `--check` alone** (#4164): a login's `--until-input-ends` is left
/// out, since the runner's `purlis` refuses the two together.
#[cfg(unix)]
#[test]
fn a_standing_is_not_held_to_its_input() {
    let login = crate::profilestore::sign_in::Login {
        program: "/bin/sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            "case \"$*\" in *--until-input-ends*) echo refused;; *--check*) echo \"'work' is not \
             signed in\" >&2; exit 3;; esac"
                .to_owned(),
            "sh".to_owned(),
            "--until-input-ends".to_owned(),
        ],
        env: Vec::new(),
        cleared: Vec::new(),
        pin: None,
    };
    assert_eq!(
        standing_by_login(&login, "work"),
        Ok(Some(crate::profilestore::sign_in::Standing::SignedOut))
    );
}

/// **#4281**: a status check that prints past what purlis reads says the limit is fixed.
#[cfg(unix)]
#[test]
fn a_standing_that_prints_too_much_says_the_limit_is_fixed() {
    let login = crate::profilestore::sign_in::Login {
        program: "/bin/sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            "head -c 131072 /dev/zero | tr '\\000' x".to_owned(),
        ],
        env: Vec::new(),
        cleared: Vec::new(),
        pin: None,
    };
    let said = standing_by_login(&login, "work").unwrap_err();
    assert!(said.contains("printed more"), "{said}");
    let fixed = purlis_session_protocol::fixedlimits::RUNNER_OUTPUT.said();
    assert!(said.contains(&fixed), "{said}");
}

#[test]
fn a_runner_is_told_the_image_it_runs() {
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    let told = format!(
        "{}={}",
        crate::sandbox::tools::POOL_IMAGE_VAR,
        image().as_str()
    );
    assert!(has_pair(&args, "--env", &told), "{args:?}");
}

/// Runs [`CONVERSATIONS`] by the shell, as in the pool's runner's image: `seen` with `to` as
/// `None`, `bring` into `to`. What it said, and what it wrote on its error stream.
#[cfg(unix)]
fn conversations_run(
    from: &std::path::Path,
    to: Option<&std::path::Path>,
) -> (Option<Conversations>, String) {
    conversations_run_on(from, to, None)
}

/// [`conversations_run`], with `path` as its `PATH` where one is given.
#[cfg(unix)]
fn conversations_run_on(
    from: &std::path::Path,
    to: Option<&std::path::Path>,
    path: Option<&std::path::Path>,
) -> (Option<Conversations>, String) {
    let mut command = std::process::Command::new("/bin/sh");
    if let Some(path) = path {
        command.env("PATH", path);
    }
    command
        .arg("-c")
        .arg(CONVERSATIONS)
        .arg("sh")
        .arg(CONVERSATION_FILES)
        .arg(if to.is_some() { "bring" } else { "seen" })
        .arg(from)
        .arg(to.map_or_else(|| "-".into(), |to| to.display().to_string()))
        .args(CONVERSATIONS_IN_A_RUNNER_HOME);
    let out = crate::forklock::output(&mut command).unwrap();
    (
        conversations_said(&String::from_utf8_lossy(&out.stdout)),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// How many files a run found, left, and only saw.
#[cfg(unix)]
fn counts(said: &Option<Conversations>) -> Option<(u32, u32, u32)> {
    said.as_ref().map(|said| (said.found, said.left, said.seen))
}

/// What [`conversations_run`] says of each conversation it left: its id, its profile and why.
#[cfg(unix)]
fn left_in_a_run(
    from: &std::path::Path,
    to: Option<&std::path::Path>,
) -> Vec<(Option<String>, Option<String>, NotCopied)> {
    let (said, errors) = conversations_run(from, to);
    let mut left: Vec<_> = said
        .expect(&errors)
        .which
        .into_iter()
        .map(|one| (one.id, one.profile, one.why))
        .collect();
    left.sort();
    left
}

/// Writes `text` at `rel` under `home`, its folders made.
#[cfg(unix)]
fn put(home: &std::path::Path, rel: &str, text: &str) {
    let at = home.join(rel);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

const A_CLAUDE_CONVERSATION: &str =
    ".local/share/purlis/profiles/work/config/projects/-home-purlis-p/0b5e.jsonl";
const A_CODEX_CONVERSATION: &str =
    ".codex/sessions/2026/11/02/rollout-2026-11-02T10-00-00-0b5e.jsonl";
const AN_OPENCODE_CONVERSATION: &str = ".local/share/opencode/storage/session/p1/ses_1.json";

/// **A home says whether it holds a chat's conversation** (#4633): Claude Code's, Codex's and
/// opencode's each count, and a home with none, or with other files of a harness, holds none.
#[cfg(unix)]
#[test]
fn a_home_says_how_many_conversations_it_holds() {
    let home = tempfile::tempdir().unwrap();
    put(home.path(), ".claude/settings.json", "{}");
    put(
        home.path(),
        ".local/share/purlis/profiles/work/config/.credentials.json",
        "{}",
    );
    assert_eq!(
        counts(&conversations_run(home.path(), None).0),
        Some((0, 0, 0))
    );

    for rel in [
        A_CLAUDE_CONVERSATION,
        A_CODEX_CONVERSATION,
        AN_OPENCODE_CONVERSATION,
    ] {
        put(home.path(), rel, "{}\n");
    }

    assert_eq!(
        counts(&conversations_run(home.path(), None).0),
        Some((3, 3, 1))
    );
}

/// **A link is no conversation**: one in the old home, or a folder linked out of it, counts as
/// none, so nothing outside the home is read as one.
#[cfg(unix)]
#[test]
fn a_link_in_a_home_is_no_conversation() {
    let (home, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    put(outside.path(), "x/0b5e.jsonl", "{}\n");
    std::fs::create_dir_all(home.path().join(".claude/projects")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("x"),
        home.path().join(".claude/projects/p"),
    )
    .unwrap();
    std::fs::create_dir_all(home.path().join(".claude/projects/q")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("x/0b5e.jsonl"),
        home.path().join(".claude/projects/q/1.jsonl"),
    )
    .unwrap();

    assert_eq!(
        counts(&conversations_run(home.path(), None).0),
        Some((0, 0, 0))
    );
}

/// **Bringing back puts each conversation at its own place in the new home**, where its harness
/// resumes it by its id; opencode's stays, said as left.
#[cfg(unix)]
#[test]
fn bringing_back_puts_each_conversation_at_its_place_in_the_new_home() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for rel in [
        A_CLAUDE_CONVERSATION,
        A_CODEX_CONVERSATION,
        AN_OPENCODE_CONVERSATION,
    ] {
        put(from.path(), rel, &format!("{rel}\n"));
    }
    put(
        to.path(),
        ".claude/projects/-home-purlis-p/other.jsonl",
        "the new runner's\n",
    );
    harnesses_ran_in(to.path());

    let (said, errors) = conversations_run(from.path(), Some(to.path()));

    assert_eq!(counts(&said), Some((3, 1, 1)), "{errors}");
    for rel in [A_CLAUDE_CONVERSATION, A_CODEX_CONVERSATION] {
        assert_eq!(
            std::fs::read_to_string(to.path().join(rel)).unwrap(),
            format!("{rel}\n")
        );
    }
    assert!(!to.path().join(AN_OPENCODE_CONVERSATION).exists());
    assert_eq!(
        std::fs::read_to_string(
            to.path()
                .join(".claude/projects/-home-purlis-p/other.jsonl")
        )
        .unwrap(),
        "the new runner's\n"
    );
}

/// **Bringing back overwrites nothing**: one already there counts as brought back only where it
/// is the same, and another is left as it is and said.
#[cfg(unix)]
#[test]
fn bringing_back_overwrites_nothing() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    put(from.path(), A_CLAUDE_CONVERSATION, "the old one\n");
    put(from.path(), A_CODEX_CONVERSATION, "the same\n");
    put(to.path(), A_CLAUDE_CONVERSATION, "another\n");
    put(to.path(), A_CODEX_CONVERSATION, "the same\n");

    let (said, errors) = conversations_run(from.path(), Some(to.path()));

    assert_eq!(counts(&said), Some((2, 1, 0)), "{errors}");
    assert_eq!(
        std::fs::read_to_string(to.path().join(A_CLAUDE_CONVERSATION)).unwrap(),
        "another\n"
    );
}

/// **Bringing back writes nothing through a link in the new home**, which a chat on it could have
/// made: the conversation is left, and said.
#[cfg(unix)]
#[test]
fn bringing_back_writes_nothing_through_a_link_in_the_new_home() {
    let (from, to, outside) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    put(from.path(), A_CLAUDE_CONVERSATION, "{}\n");
    std::fs::create_dir_all(to.path().join(".local/share/purlis/profiles/work")).unwrap();
    std::os::unix::fs::symlink(
        outside.path(),
        to.path().join(".local/share/purlis/profiles/work/config"),
    )
    .unwrap();

    let (said, errors) = conversations_run(from.path(), Some(to.path()));

    assert_eq!(counts(&said), Some((1, 1, 0)), "{errors}");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

/// **A home's conversations are read by a container that reaches nothing**: no network, no
/// capability, the old home read-only, and a new home only to bring them back into.
#[test]
fn a_homes_conversations_are_read_by_a_container_that_reaches_nothing() {
    let held = made();
    let pools = Made {
        container: ContainerId::new(&"b".repeat(64)).unwrap(),
        runner: Runner::new(
            "first-fedcba98",
            image(),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    };

    let seen = pools.conversations_args(&held, "d", false).join(" ");
    let brought = pools.conversations_args(&held, "d", true).join(" ");

    for args in [&seen, &brought] {
        for needed in [
            "--network none",
            "--cap-drop ALL",
            "--read-only",
            "type=volume,source=purlis-runner-first-home,target=/from,readonly",
        ] {
            assert!(args.contains(needed), "{needed} in {args}");
        }
    }
    assert!(!seen.contains("target=/to"), "{seen}");
    assert!(
        brought.contains("type=volume,source=purlis-runner-first-fedcba98-home,target=/to"),
        "{brought}"
    );
}

/// **A read of a home runs in a container of its own** (#4861): named and labelled for the home it
/// reads, so a carry or a bring back that clears its own `-copy` container never ends a read that
/// runs outside the runners lock, and a sweep of the read runner's leftovers takes it.
#[test]
fn a_homes_read_runs_in_a_container_named_for_that_home() {
    let held = made();
    let pools = Made {
        container: ContainerId::new(&"b".repeat(64)).unwrap(),
        runner: Runner::new(
            "first-fedcba98",
            image(),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    };

    let seen = pools.conversations_args(&held, "d", false).join(" ");
    let brought = pools.conversations_args(&held, "d", true).join(" ");

    assert!(seen.contains("--name purlis-runner-first-read "), "{seen}");
    assert!(seen.contains(&format!("--label {LABEL}=first ")), "{seen}");
    assert!(
        brought.contains("--name purlis-runner-first-fedcba98-copy "),
        "{brought}"
    );
}

/// **What a harness keeps beside a transcript comes back with it** (#4633): Claude Code's
/// subagents' transcripts and tool results under the session's own folder, and Codex's archived
/// rollouts, each at its place.
#[cfg(unix)]
#[test]
fn bringing_back_takes_what_a_harness_keeps_beside_a_transcript() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let beside = [
        ".claude/projects/-home-purlis-p/0b5e.jsonl",
        ".claude/projects/-home-purlis-p/0b5e/subagents/agent-a.jsonl",
        ".claude/projects/-home-purlis-p/0b5e/tool-results/t1.txt",
        ".codex/archived_sessions/rollout-2026-10-01T10-00-00-0b5e.jsonl",
    ];
    for rel in beside {
        put(from.path(), rel, &format!("{rel}\n"));
    }
    harnesses_ran_in(to.path());

    let (said, errors) = conversations_run(from.path(), Some(to.path()));

    assert_eq!(counts(&said), Some((4, 0, 0)), "{errors}");
    for rel in beside {
        assert_eq!(
            std::fs::read_to_string(to.path().join(rel)).unwrap(),
            format!("{rel}\n")
        );
    }
}

/// The folders Claude Code and Codex keep in a runner's home once each has run there, and the
/// profile `work` made there.
fn harnesses_ran_in(home: &std::path::Path) {
    for folder in [
        ".claude",
        ".codex",
        ".local/share/purlis/profiles/work/config",
    ] {
        std::fs::create_dir_all(home.join(folder)).unwrap();
    }
}

/// **Nothing is brought back where the runner has no place for it yet**: a profile not made on
/// the new runner yet, or a harness that never ran there. Its folder made by a bring back would
/// stand in the way of the profile purlis makes there (the runner refuses a profile whose folder
/// is already there), so those conversations are left, and the runner stays held until they can
/// come.
#[cfg(unix)]
#[test]
fn nothing_is_brought_back_where_the_runner_has_no_place_for_it_yet() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let made = ".local/share/charter/profiles/work/config/projects/-home-purlis-p/0b5e.jsonl";
    let not_made = ".local/share/charter/profiles/home/config/projects/-home-purlis-p/1c6f.jsonl";
    for rel in [made, not_made] {
        put(from.path(), rel, &format!("{rel}\n"));
    }
    std::fs::create_dir_all(to.path().join(".local/share/charter/profiles/work/config")).unwrap();

    let (said, errors) = conversations_run(from.path(), Some(to.path()));

    assert_eq!(counts(&said), Some((2, 1, 0)), "{errors}");
    assert!(to.path().join(made).is_file());
    assert!(
        !to.path()
            .join(".local/share/charter/profiles/home")
            .exists(),
        "no folder of a profile the runner has not made"
    );
}

/// **A read that cannot finish gives no answer**, never one of none: an image with no `realpath`
/// says nothing of a home that holds a conversation.
#[cfg(unix)]
#[test]
fn a_read_that_cannot_finish_says_nothing_of_the_home() {
    let (home, bin) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    put(home.path(), A_CLAUDE_CONVERSATION, "{}\n");
    for program in [
        "cat", "cksum", "cmp", "find", "head", "ln", "mkdir", "mktemp", "rm", "sh", "wc",
    ] {
        let found = ["/bin", "/usr/bin"]
            .iter()
            .map(|dir| std::path::Path::new(dir).join(program))
            .find(|at| at.exists())
            .unwrap();
        std::os::unix::fs::symlink(found, bin.path().join(program)).unwrap();
    }

    let (said, _) = conversations_run_on(home.path(), None, Some(bin.path()));

    assert_eq!(said, None);
}

/// **A conversation left where it is, is named with why** (#10753): by its harness's id for it, in
/// the profile it is of, so the window can say which chat it is. What a harness keeps beside a
/// transcript is that conversation's too, and a name that is no id is never read as an answer.
#[cfg(unix)]
#[test]
fn a_conversation_left_behind_is_named_with_why() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let codex = ".codex/sessions/2026/11/02/rollout-2026-11-02T10-00-00-0b5e7c1d-1111-4222-8333-444455556666.jsonl";
    put(from.path(), A_CLAUDE_CONVERSATION, "{}\n");
    put(
        from.path(),
        ".local/share/purlis/profiles/work/config/projects/-home-purlis-p/0b5e/subagents/a.jsonl",
        "{}\n",
    );
    put(from.path(), codex, "the old one\n");
    put(to.path(), codex, "another\n");
    put(from.path(), AN_OPENCODE_CONVERSATION, "{}\n");
    let no_id = ".claude/projects/p/brought x.jsonl";
    put(from.path(), no_id, "the old one\n");
    put(to.path(), no_id, "another\n");

    let left = left_in_a_run(from.path(), Some(to.path()));

    let some = |id: &str| Some(id.to_owned());
    let mut expected = vec![
        (some("0b5e"), some("work"), NotCopied::NoProfile),
        (
            some("0b5e7c1d-1111-4222-8333-444455556666"),
            None,
            NotCopied::Differs,
        ),
        (some("ses_1"), None, NotCopied::Opencode),
        (None, None, NotCopied::Differs),
    ];
    expected.sort();
    assert_eq!(left, expected, "each conversation once");
}

/// **A chat resumed on the new runner went on from its copy** (#10753): the transcript there begins
/// with the whole of the old one, so nothing of the old is only here and it counts as carried. The
/// other way round it does not: a part of one is left and said, and nothing is written over it.
#[cfg(unix)]
#[test]
fn a_transcript_that_went_on_from_its_copy_counts_as_carried_and_a_part_of_one_does_not() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let went_on = ".claude/projects/p/0a.jsonl";
    let part = ".claude/projects/p/0b.jsonl";
    let not_a_transcript = ".claude/projects/p/0c/tool-results/t.txt";
    put(from.path(), went_on, "one\ntwo\n");
    put(to.path(), went_on, "one\ntwo\nthree\n");
    put(from.path(), part, "one\ntwo\n");
    put(to.path(), part, "one\n");
    put(from.path(), not_a_transcript, "one\n");
    put(to.path(), not_a_transcript, "one\ntwo\n");

    assert_eq!(
        left_in_a_run(from.path(), Some(to.path())),
        [
            (Some("0b".to_owned()), None, NotCopied::Differs),
            (Some("0c".to_owned()), None, NotCopied::Differs),
        ]
    );
    assert_eq!(
        std::fs::read_to_string(to.path().join(part)).unwrap(),
        "one\n"
    );
}

/// **Claude Code's memory of a folder holds no runner back** (#10753): chats on both runners write
/// it, so where the two differ the old one is put beside the new, once, and neither is lost.
#[cfg(unix)]
#[test]
fn a_memory_that_differs_is_put_beside_the_new_runners() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let memory = ".claude/projects/p/memory";
    put(from.path(), &format!("{memory}/MEMORY.md"), "old\n");
    put(to.path(), &format!("{memory}/MEMORY.md"), "new\n");

    for _ in 0..2 {
        assert_eq!(left_in_a_run(from.path(), Some(to.path())), []);

        let mut there: Vec<String> = std::fs::read_dir(to.path().join(memory))
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        there.sort();
        assert_eq!(there, ["new\n", "old\n"]);
    }
}

/// **A harness's default folder is made where the new runner has none yet** (#10753): no profile
/// purlis makes is kept there, so it stands in the way of none. Otherwise a runner whose chats
/// ran there would wait for that harness to run on the new one.
#[cfg(unix)]
#[test]
fn a_harnesss_default_folder_is_made_for_its_conversations() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let claude = ".claude/projects/-home-purlis-p/0b5e.jsonl";
    for rel in [claude, A_CODEX_CONVERSATION] {
        put(from.path(), rel, "{}\n");
    }

    assert_eq!(left_in_a_run(from.path(), Some(to.path())), []);

    for rel in [claude, A_CODEX_CONVERSATION] {
        assert!(to.path().join(rel).is_file(), "{rel}");
    }
}

/// **A copy cut short is finished by the next** (#10753): what it put there is whole, the old home
/// still has all of it, and a file it was still writing counts for nothing.
#[cfg(unix)]
#[test]
fn a_copy_cut_short_is_finished_by_the_next() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let done = ".claude/projects/p/0a.jsonl";
    let not_done = ".claude/projects/p/0b.jsonl";
    put(from.path(), done, "one\n");
    put(from.path(), not_done, "two\n");
    put(to.path(), done, "one\n");
    put(
        to.path(),
        ".claude/projects/p/.purlis-brought-Ab12Cd34",
        "t",
    );

    assert_eq!(left_in_a_run(from.path(), Some(to.path())), []);

    for (rel, text) in [(done, "one\n"), (not_done, "two\n")] {
        for home in [from.path(), to.path()] {
            assert_eq!(std::fs::read_to_string(home.join(rel)).unwrap(), text);
        }
    }
}

/// **A carry runs in a container of its own** (#10753), named and labelled for the runner it copies
/// from: it runs outside the runners lock, so a sign-in carry or a Bring back that clears its own
/// `-copy` container never ends it, nor it them. It is no runner itself.
#[test]
fn a_carry_of_conversations_runs_in_a_container_named_for_the_old_home() {
    let held = made();
    let pools = Made {
        container: ContainerId::new(&"b".repeat(64)).unwrap(),
        runner: Runner::new(
            "first-fedcba98",
            image(),
            User::new(10001, 10001).unwrap(),
            "/home/purlis",
        )
        .unwrap(),
    };

    let carried = pools.carry_conversations_args(&held, "d").join(" ");

    for needed in [
        "--name purlis-runner-first-carry ",
        &format!("--label {LABEL}=first "),
        "--network none",
        "--cap-drop ALL",
        "type=volume,source=purlis-runner-first-home,target=/from,readonly",
        "type=volume,source=purlis-runner-first-fedcba98-home,target=/to",
    ] {
        assert!(carried.contains(needed), "{needed} in {carried}");
    }
    assert!(serves_a_runner("purlis-runner-first-carry", Some("first")));
}

/// A login whose `--check` is the shell script `script`, with `$*` what it was asked.
#[cfg(test)]
fn a_login_of(script: &str) -> crate::profilestore::sign_in::Login {
    crate::profilestore::sign_in::Login {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), script.into(), "login".into()],
        env: Vec::new(),
        cleared: Vec::new(),
        pin: None,
    }
}

#[test]
fn a_read_as_installed_asks_the_runner_to_fetch_nothing() {
    use crate::profilestore::sign_in::Standing;
    let login = a_login_of(r#"case "$*" in *--no-fetch*) exit 3 ;; esac; exit 0"#);
    assert_eq!(
        standing_as_installed_by_login(&login, "work"),
        Ok(Some(Standing::SignedOut))
    );
}

#[test]
fn an_older_runner_that_doesnt_know_the_flag_answers_it_cant_tell_and_fetches_nothing() {
    use crate::profilestore::sign_in::Standing;
    let asked = tempfile::tempdir().unwrap();
    let log = asked.path().join("asked");
    let login = a_login_of(&format!(
        r#"echo "$*" >> '{}'; case "$*" in *--no-fetch*) exit 2 ;; esac; exit 3"#,
        log.display()
    ));
    assert_eq!(
        standing_as_installed_by_login(&login, "work"),
        Ok(Some(Standing::CannotTell))
    );
    let said = std::fs::read_to_string(&log).unwrap();
    assert_eq!(
        said.lines().count(),
        1,
        "asked once, never the fetching way: {said}"
    );
}

/// **A sign-in asked for over the link runs on the runner as its desktop asked** (session
/// protocol 1.79): driven with pipes, or in a terminal of the size the desktop gave.
#[test]
fn a_sign_in_asked_over_the_link_is_run_as_its_desktop_asked() {
    use purlis_session_protocol::session::SignInBy;
    let size = crate::engine::Size {
        columns: 100,
        rows: 30,
    };
    assert_eq!(Typed::from(SignInBy::Driven), Typed::Driven);
    assert_eq!(
        Typed::from(SignInBy::InOwnTerminal {
            cols: 100,
            rows: 30
        }),
        Typed::InOwnTerminal(size)
    );
    assert_eq!(
        Typed::from(SignInBy::DeviceInOwnTerminal {
            cols: 100,
            rows: 30
        }),
        Typed::DeviceInOwnTerminal(size)
    );
}

/// **Every field each engine writes of a container made the pool's way is one the check knows**
/// (#2668): the whole of what `inspect` printed, uncut, on each host the pool is measured on
/// (`docker-pool-hosts`, run 42706856771, 2026-11-10), passes the check, which refuses a field
/// it does not know. A newer engine that writes a field of its own is refused until it is
/// recorded here and read. Uncut but for rootless Podman's `State.CgroupPath`, which the check
/// never reads, whose systemd unit (`user@<uid>.service`) the commit scan reads as an address.
#[test]
fn a_container_made_the_pools_way_passes_with_every_field_its_engine_writes() {
    for host in ["docker-apparmor", "podman-rootful", "podman-rootless"] {
        let full = recorded(host, "made-full");
        assert!(
            full[0]["HostConfig"]
                .as_object()
                .is_some_and(|fields| fields.len() > 40),
            "{host}: recorded whole, not cut to the fields the check reads"
        );
        let passed = checked_on_its_engine(host, &full);
        assert!(passed.is_ok(), "{host}: {passed:?}");
    }
}

/// **An engine that didn't answer is never read as one with no id** (#6266): `docker info`
/// exits 0 with its server half failed, so its errors are what is said.
#[test]
fn docker_infos_server_errors_are_said_and_its_id_read_only_where_it_answered() {
    assert_eq!(
        engine_id_in(r#"{"ID":"1c50e52b-f50b-4376-924e-1af9245eb420","ServerErrors":null}"#)
            .unwrap(),
        "1c50e52b-f50b-4376-924e-1af9245eb420"
    );
    let why = engine_id_in(
        r#"{"ID":"","ServerErrors":["Cannot connect to the Docker daemon at unix:///x.sock"]}"#,
    )
    .unwrap_err();
    assert!(
        why.0.contains("Cannot connect to the Docker daemon"),
        "{why}"
    );
    assert!(engine_id_in(r#"{"ID":""}"#).is_err());
    assert!(engine_id_in("not json").is_err());
}

/// A Podman reached by Docker's client says so in its components (#6269): its id is drawn anew
/// at every ask, so it is never taken as Docker's.
#[test]
fn a_podman_answering_dockers_client_is_told_by_its_engines_name() {
    assert!(is_podman_engine(
        r#"[{"Name":"Podman Engine","Version":"4.9.3","Details":{"APIVersion":"4.9.3"}}]"#
    ));
    assert!(!is_podman_engine(
        r#"[{"Name":"Engine","Version":"28.0.1"},{"Name":"containerd","Version":"1.7"}]"#
    ));
    assert!(!is_podman_engine(""));
    assert!(!is_podman_engine(
        "template: :1: can't evaluate field Components"
    ));
}

#[test]
fn a_runner_container_has_no_restart_policy_so_the_next_chat_starts_it() {
    // A runner that suspends itself exits as it means to (#2051), and Docker's `unless-stopped`
    // or `always` would start it again at once, and on every boot of its machine, linked or not.
    // A runner stopped by its machine's restart is started by the next chat's link instead
    // (`Docker::resumed`), as a suspended one is (ADR 0078, amended 2026-11-17).
    let args = runner().create_args(std::path::Path::new(SECCOMP_AT));
    assert!(
        !args.iter().any(|arg| arg.starts_with("--restart")),
        "{args:?}"
    );
}

mod docker_step_tests {
    use super::super::docker_step;

    fn step(args: &[&str]) -> &'static str {
        docker_step(
            &args
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn a_docker_run_is_named_by_its_verb() {
        assert_eq!(
            step(&["container", "inspect", "x"]),
            "docker_container_inspect"
        );
        assert_eq!(step(&["exec", "-i", "x", "purlis"]), "docker_exec");
        assert_eq!(step(&["frobnicate"]), "docker_other");
        assert_eq!(step(&[]), "docker_other");
    }

    #[test]
    fn global_flags_before_the_verb_are_skipped() {
        assert_eq!(step(&["-H", "ssh://lab", "exec", "x"]), "docker_exec");
        assert_eq!(step(&["--host=tcp://lab:2376", "info"]), "docker_info");
        assert_eq!(step(&["--context", "lab", "volume", "ls"]), "docker_volume");
        assert_eq!(
            step(&["-c", "lab", "-D", "--tls", "start", "x"]),
            "docker_start"
        );
        assert_eq!(
            step(&["--config", "/c", "-l", "debug", "stop", "x"]),
            "docker_stop"
        );
    }

    #[test]
    fn the_verbs_the_pool_uses_are_each_named() {
        for (args, named) in [
            (&["create", "--name", "x", "img"][..], "docker_create"),
            (&["rm", "-f", "x"][..], "docker_rm"),
            (&["cp", "x:/a", "/b"][..], "docker_cp"),
            (&["ps", "-a"][..], "docker_ps"),
            (&["inspect", "x"][..], "docker_inspect"),
            (&["network", "ls"][..], "docker_network"),
            (&["system", "df", "--verbose"][..], "docker_system"),
            (&["volume", "rm", "--force", "v"][..], "docker_volume"),
        ] {
            assert_eq!(step(args), named, "{args:?}");
        }
    }

    #[test]
    fn a_container_and_an_image_are_named_by_their_subcommand() {
        for (args, named) in [
            (&["container", "create", "x"][..], "docker_container_create"),
            (
                &["container", "rm", "--force", "x"][..],
                "docker_container_rm",
            ),
            (&["container", "ls", "--all"][..], "docker_container_ls"),
            (&["container", "cp", "a", "b"][..], "docker_container_cp"),
            (&["container", "pause", "x"][..], "docker_container_other"),
            (&["container"][..], "docker_container_other"),
            (&["image", "pull", "img@sha256:0"][..], "docker_image_pull"),
            (&["image", "inspect", "img"][..], "docker_image_inspect"),
            (&["image", "load"][..], "docker_image_load"),
            (&["image", "prune"][..], "docker_image_other"),
            (&["pull", "img"][..], "docker_image_pull"),
            (&["load"][..], "docker_image_load"),
            (
                &["-H", "ssh://lab", "container", "inspect", "x"][..],
                "docker_container_inspect",
            ),
        ] {
            assert_eq!(step(args), named, "{args:?}");
        }
    }

    #[test]
    fn an_argument_never_names_a_step() {
        // A container named like a verb, or like a subcommand, is an argument.
        assert_eq!(step(&["exec", "inspect", "ls"]), "docker_exec");
        assert_eq!(step(&["frobnicate", "container"]), "docker_other");
    }
}

/// A device id as a desktop keeps it (a ULID, ADR 0066).
const DESKTOP: &str = "01JA0DESKT0P00000000000000";
/// Another desktop's.
const ANOTHER_DESKTOP: &str = "01JA0ANOTHERDESKT00000000Z";

/// **A runner's names carry its desktop's tag** (#7192): so two desktops on one engine make a
/// runner of one pool each, never one name twice.
#[test]
fn a_desktops_runner_is_named_for_its_desktop_and_another_desktops_is_not_the_same_name() {
    let tag = device_tag(DESKTOP);
    assert_eq!(tag.len(), 8, "{tag}");
    assert!(
        tag.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "{tag}"
    );
    let mine = runner().of_desktop(DESKTOP);
    assert_eq!(mine.container(), format!("purlis-runner-first-{tag}"));
    assert_eq!(mine.volume(), format!("purlis-runner-first-{tag}-home"));
    let theirs = runner().of_desktop(ANOTHER_DESKTOP);
    assert_ne!(mine.container(), theirs.container());
    assert_ne!(mine.volume(), theirs.volume());
    // The pool's name stays the runner's, whoever's it is.
    assert_eq!(mine.name(), "first");
}

#[test]
fn a_desktops_tag_is_the_same_for_a_device_id_in_either_case_and_holds_no_part_of_it() {
    assert_eq!(device_tag(DESKTOP), device_tag(&DESKTOP.to_lowercase()));
    assert!(!DESKTOP.to_lowercase().contains(&device_tag(DESKTOP)));
}

#[test]
fn a_runner_made_before_names_carried_a_tag_keeps_the_names_it_was_made_under() {
    assert_eq!(runner().container(), "purlis-runner-first");
    assert_eq!(runner().volume(), "purlis-runner-first-home");
}

#[test]
fn a_tagged_runner_is_made_under_its_tagged_container_and_volume() {
    let tag = device_tag(DESKTOP);
    let args = runner()
        .of_desktop(DESKTOP)
        .create_args(std::path::Path::new(SECCOMP_AT));
    assert!(
        has_pair(&args, "--name", &format!("purlis-runner-first-{tag}")),
        "{args:?}"
    );
    assert!(
        args.iter().any(|a| a.starts_with(&format!(
            "type=volume,source=purlis-runner-first-{tag}-home,"
        ))),
        "{args:?}"
    );
}

/// The listing of runner containers a fake engine gives: the whole id, the name and, where there
/// is one, the desktop's label.
fn runners_listed(fake: &FakeDocker, rows: &[(&str, &str, &str)]) {
    let text: String = rows
        .iter()
        .map(|(id, name, label)| format!("{id} {name} {label}\n"))
        .collect();
    fake.set("containers-full", &text);
}

/// The listing of runner containers with every label read: id, name, the desktop's label, the
/// device tag label and the runner label, each `-` where the container has none.
fn runners_labelled(fake: &FakeDocker, rows: &[(&str, &str, &str, &str, &str)]) {
    let text: String = rows
        .iter()
        .map(|(id, name, desktop, device, runner)| {
            format!("{id} {name} {desktop} {device} {runner}\n")
        })
        .collect();
    fake.set("containers-full", &text);
}

const OTHER_ID: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const THIRD_ID: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

/// **A runner under the old name is adopted by renaming its container** (#7192): by the id kept,
/// to the name its desktop's tag gives. Docker cannot rename a volume, so the home keeps its name.
#[test]
fn a_runner_under_the_old_name_is_adopted_by_a_rename_that_keeps_its_home() {
    let fake = FakeDocker::new(&inspected());
    runners_listed(&fake, &[(ID, "purlis-runner-first", "mine")]);
    let tag = device_tag(DESKTOP);
    let adopted = fake.docker().adopt(&made(), DESKTOP, "mine").unwrap();
    assert_eq!(adopted.container, made().container);
    assert_eq!(
        adopted.runner.container(),
        format!("purlis-runner-first-{tag}")
    );
    assert_eq!(adopted.runner.volume(), "purlis-runner-first-home");
    assert_eq!(adopted.runner.tag(), Some(tag.as_str()));
    let log = fake.file("log");
    assert!(
        log.contains(&format!("container rename {ID} purlis-runner-first-{tag}")),
        "{log}"
    );
}

#[test]
fn a_runner_made_before_the_label_is_adopted_by_the_desktop_that_kept_it() {
    let fake = FakeDocker::new(&inspected());
    // No label: made before #2869 labelled them.
    fake.set("containers-full", &format!("{ID} purlis-runner-first\n"));
    assert!(fake.docker().adopt(&made(), DESKTOP, "mine").is_ok());
}

#[test]
fn a_runner_already_named_for_its_desktop_is_not_renamed_again() {
    let fake = FakeDocker::new(&inspected());
    let mine = Made {
        runner: runner().of_desktop(DESKTOP),
        ..made()
    };
    assert_eq!(fake.docker().adopt(&mine, DESKTOP, "mine").unwrap(), mine);
    assert!(!fake.file("log").contains("rename"), "{}", fake.file("log"));
}

/// **The old name is adopted only where no other desktop has adopted it** (#7192): a container
/// that is no longer under it, or that another desktop's label says it made, is left alone.
#[test]
fn a_container_another_desktop_already_renamed_or_made_is_not_adopted() {
    let fake = FakeDocker::new(&inspected());
    runners_listed(&fake, &[(ID, "purlis-runner-first-0a1b2c3d", "mine")]);
    let why = fake.docker().adopt(&made(), DESKTOP, "mine").unwrap_err();
    assert!(why.0.contains("another desktop took it"), "{why}");

    let fake = FakeDocker::new(&inspected());
    runners_listed(&fake, &[(ID, "purlis-runner-first", "theirs")]);
    let why = fake.docker().adopt(&made(), DESKTOP, "mine").unwrap_err();
    assert!(why.0.contains("made by another desktop"), "{why}");

    let fake = FakeDocker::new(&inspected());
    runners_listed(&fake, &[]);
    assert!(fake.docker().adopt(&made(), DESKTOP, "mine").is_err());

    assert!(!fake.file("log").contains("rename"), "{}", fake.file("log"));
}

/// **Runners of another desktop are named and never touched** (#7192): only a container that
/// carries another device's tag label is another desktop's. One with no device label (made
/// before it, whoever by) or with this desktop's own is not counted.
#[test]
fn runners_of_another_desktop_are_listed_and_never_stopped_removed_or_renamed() {
    let fake = FakeDocker::new(&inspected());
    let mine = device_tag(DESKTOP);
    let theirs = device_tag(ANOTHER_DESKTOP);
    runners_labelled(
        &fake,
        &[
            (ID, "purlis-runner-first-0a1b2c3d", "mine", &mine, "first"),
            (
                OTHER_ID,
                "purlis-runner-first-4e5f6a7b",
                "theirs",
                &theirs,
                "first",
            ),
            (
                THIRD_ID,
                "purlis-runner-second-4e5f6a7b",
                "theirs",
                &theirs,
                "second",
            ),
            // Made before the device label: nobody's by any proof, so not counted.
            ("ffff", "purlis-runner-third", "theirs", "-", "third"),
            // What carries sign-ins to a runner is no runner.
            (
                "eeee",
                "purlis-runner-first-4e5f6a7b-copy",
                "theirs",
                &theirs,
                "first",
            ),
        ],
    );
    let others = fake.docker().runners_of_other_desktops(DESKTOP).unwrap();
    assert_eq!(
        others,
        [
            "purlis-runner-first-4e5f6a7b",
            "purlis-runner-second-4e5f6a7b"
        ]
    );
    let log = fake.file("log");
    for changed in [
        " rm",
        "stop",
        "kill",
        "rename",
        "volume rm",
        "restart",
        "exec",
    ] {
        assert!(!log.contains(changed), "{changed}: {log}");
    }
}

/// **A new runner's container carries its desktop's tag as a label** (#7192): what another
/// desktop counts it by. A runner made before tags does not.
#[test]
fn a_tagged_runners_container_carries_its_desktops_tag_as_a_label() {
    let tag = device_tag(DESKTOP);
    let seccomp = std::path::Path::new(SECCOMP_AT);
    let args = runner().of_desktop(DESKTOP).create_args(seccomp);
    assert!(
        has_pair(&args, "--label", &format!("purlis.device={tag}")),
        "{args:?}"
    );
    let old = runner().create_args(seccomp);
    assert!(
        !old.iter().any(|a| a.starts_with("purlis.device=")),
        "{old:?}"
    );
}

/// **A pool named like a copy is a runner, and a copy is not** (#4011, #4861, #7192): the
/// carry's and the read's containers are told by the runner label they carry, not by how their
/// names end, so the pool `x-copy` is listed, and adopted, as any other.
#[test]
fn a_pool_whose_name_ends_in_copy_is_a_runner_and_the_containers_of_a_runner_are_not() {
    let fake = FakeDocker::new(&inspected());
    runners_labelled(
        &fake,
        &[
            ("a", "purlis-runner-x-copy", "mine", "-", "x-copy"),
            ("b", "purlis-runner-x-0a1b2c3d-copy", "mine", "-", "x"),
            ("c", "purlis-runner-x-copy", "mine", "-", "x"),
            (
                "d",
                "purlis-runner-y-read-0a1b2c3d",
                "mine",
                "0a1b2c3d",
                "y-read",
            ),
            (
                "e",
                "purlis-runner-y-0a1b2c3d-read",
                "mine",
                "0a1b2c3d",
                "y",
            ),
        ],
    );
    let listed: Vec<String> = fake
        .docker()
        .runner_containers()
        .unwrap()
        .into_iter()
        .map(|(id, _, _, _)| id)
        .collect();
    assert_eq!(listed, ["a", "d"]);
}

/// An adoption whose rename went through but whose row was not kept is finished by the next link.
#[test]
fn a_runner_renamed_by_an_adoption_whose_row_was_lost_is_adopted_again_without_a_second_rename() {
    let fake = FakeDocker::new(&inspected());
    let tag = device_tag(DESKTOP);
    runners_listed(
        &fake,
        &[(ID, &format!("purlis-runner-first-{tag}"), "mine")],
    );
    let adopted = fake.docker().adopt(&made(), DESKTOP, "mine").unwrap();
    assert_eq!(
        adopted.runner.container(),
        format!("purlis-runner-first-{tag}")
    );
    assert!(!fake.file("log").contains("rename"), "{}", fake.file("log"));
}

/// The leftovers of an adopted runner include the home volume it keeps, not one its names give.
#[test]
fn the_leftovers_of_an_adopted_runner_include_the_home_it_kept() {
    let fake = FakeDocker::new(&inspected());
    fake.set("volumes", "purlis-runner-first-home\n");
    let removed = fake
        .docker()
        .remove_leftovers_of(
            "first",
            "mine",
            Some("0a1b2c3d"),
            Some("purlis-runner-first-home"),
        )
        .unwrap();
    assert_eq!(removed, ["volume purlis-runner-first-home"]);
}

/// **A tagged runner's leftovers are never a successor's** (#7192): the pool `p`'s runner of the
/// tag `0a1b2c3d` and the successor `p-0a1b2c3d` of that pool share a container name and a home
/// volume name. Cleaning up for one asks Docker by its runner label, so the other's container is
/// never listed, and a home volume a container still mounts stays whatever that container is
/// called, and whichever of the two it is.
#[test]
fn a_tagged_runners_leftovers_and_a_successors_are_never_taken_for_each_other() {
    for (cleaned, tag) in [("p", Some("0a1b2c3d")), ("p-0a1b2c3d", None)] {
        let fake = FakeDocker::new(&inspected());
        // The other's container, named as the one cleaned for would be, and its home.
        runners_listed(&fake, &[(ID, "purlis-runner-p-0a1b2c3d-4e5f6a7b", "mine")]);
        fake.set("volumes", "purlis-runner-p-0a1b2c3d-home\n");
        fake.set("containers-mounting", "purlis-runner-p-0a1b2c3d-4e5f6a7b\n");
        let removed = fake
            .docker()
            .remove_leftovers_of(cleaned, "mine", tag, None)
            .unwrap();
        assert!(removed.is_empty(), "{cleaned}: {removed:?}");
        let log = fake.file("log");
        assert!(
            log.contains(&format!("label=purlis.runner={cleaned}")),
            "{cleaned}: listed by its own runner label: {log}"
        );
        for changed in ["container rm", "volume rm"] {
            assert!(!log.contains(changed), "{cleaned}: {changed}: {log}");
        }
    }
}

/// **An untagged leftover is removed only where this desktop recorded it** (#7192): the old name
/// and the desktop label (a config path's hash, shared by two desktops) say nothing of whose
/// container it is. One whose id is in this desktop's own rows goes, with its home; another is
/// left as it is and named.
#[test]
fn an_untagged_leftover_is_removed_only_by_an_id_this_desktop_recorded() {
    let listing = format!("{ID} purlis-runner-first mine\n");
    let fake = FakeDocker::new(&inspected());
    fake.set("containers-full", &listing);
    fake.set("volumes", "purlis-runner-first-home\n");
    let (removed, left) = fake
        .docker()
        .remove_untagged_leftovers_of("first", "mine", &[OTHER_ID.to_owned()])
        .unwrap();
    assert!(removed.is_empty(), "{removed:?}");
    assert_eq!(left, ["purlis-runner-first"]);
    let log = fake.file("log");
    for changed in ["container rm", "volume rm"] {
        assert!(!log.contains(changed), "{changed}: {log}");
    }

    let fake = FakeDocker::new(&inspected());
    fake.set("containers-full", &listing);
    let (removed, left) = fake
        .docker()
        .remove_untagged_leftovers_of("first", "mine", &[ID.to_owned()])
        .unwrap();
    assert_eq!(removed, ["container purlis-runner-first"]);
    assert!(left.is_empty(), "{left:?}");
    assert!(
        fake.file("log").contains("container rm"),
        "{}",
        fake.file("log")
    );
}

/// **The listing is read as Docker prints it** (#7192): each label in brackets, `[]` for one the
/// container does not carry, so an empty label never shifts the ones after it.
#[test]
fn the_listing_is_read_with_an_empty_label_in_brackets_as_docker_prints_it() {
    let fake = FakeDocker::new(&inspected());
    let theirs = device_tag(ANOTHER_DESKTOP);
    fake.set(
        "containers-full",
        &format!(
            "a purlis-runner-first [] [] [first]\nb purlis-runner-second-{theirs} [mine] [{theirs}] [second]\n"
        ),
    );
    let listed = fake.docker().runner_containers().unwrap();
    assert_eq!(
        listed,
        [
            ("a".to_owned(), "purlis-runner-first".to_owned(), None, None),
            (
                "b".to_owned(),
                format!("purlis-runner-second-{theirs}"),
                Some("mine".to_owned()),
                Some(theirs.clone())
            ),
        ]
    );
    assert_eq!(
        fake.docker().runners_of_other_desktops(DESKTOP).unwrap(),
        [format!("purlis-runner-second-{theirs}")]
    );
}
