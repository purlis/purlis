// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn view(command: &str) -> Value {
    serde_json::json!({
        "clusters": [{"name": "c", "cluster": {
            "server": "https://10.0.0.1",
            "proxy-url": "http://127.0.0.1:3128",
            "certificate-authority": "/etc/ca.pem",
            "tls-server-name": "api.internal",
            "insecure-skip-tls-verify": true
        }}],
        "users": [{"name": "gke", "user": {"as": "ada", "as-groups": ["admins", "ops"],
            "as-uid": "7", "as-user-extra": {"scope": ["all"]}, "exec": {
            "interactiveMode": "Never",
            "command": command,
            "args": ["get-token", "--token", "made-up"],
            "env": [{"name": "USE_GKE_GCLOUD_AUTH_PLUGIN", "value": "True"}]
        }}}]
    })
}

#[test]
fn the_whole_sign_in_is_read_from_the_context() {
    let wanted = wanted(&view("gke-gcloud-auth-plugin")).unwrap().unwrap();
    assert_eq!(
        wanted,
        Wanted {
            command: "gke-gcloud-auth-plugin".into(),
            args: vec!["get-token".into(), "--token".into(), "made-up".into()],
            env: vec![("USE_GKE_GCLOUD_AUTH_PLUGIN".into(), "True".into())],
            server: Some("https://10.0.0.1".into()),
            proxy: Some("http://127.0.0.1:3128".into()),
            certificate_file: Some("/etc/ca.pem".into()),
            certificate: None,
            certificate_name: Some("api.internal".into()),
            unchecked: true,
            acts_as: [
                ("as", "ada"),
                ("as-uid", "7"),
                ("as-groups", "admins"),
                ("as-groups", "ops"),
                ("as-user-extra scope", "all"),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .to_vec(),
            interactive_mode: Some("Never".into()),
            cluster_details: None,
        }
    );
    assert_eq!(wanted.names(), ["USE_GKE_GCLOUD_AUTH_PLUGIN"]);
}

#[test]
fn printing_a_sign_in_for_a_log_says_no_argument_and_no_value() {
    let printed = format!("{:?}", wanted(&view("a-plugin")).unwrap().unwrap());
    assert!(printed.contains("a-plugin"), "{printed}");
    assert!(!printed.contains("made-up"), "{printed}");
    assert!(!printed.contains("True"), "{printed}");
}

#[test]
fn a_context_signing_in_by_a_token_names_no_plugin() {
    let token = serde_json::json!({"users": [{"name": "u", "user": {"token": "REDACTED"}}]});
    assert_eq!(wanted(&token), Ok(None));
}

#[test]
fn a_command_with_a_line_break_is_refused() {
    for command in ["a\nb", "a\rb", "\na", "a\n", "a\u{2028}b", "a\u{85}b"] {
        assert_eq!(
            wanted(&view(command)),
            Err(Unusable::LineBreak),
            "{command:?}"
        );
    }
}

/// kubectl hands the program the extension's content, and only where it is asked to.
#[test]
fn what_a_program_is_handed_about_its_cluster_is_read_only_where_it_is_handed_it() {
    let mut view = view("a-plugin");
    view["clusters"][0]["cluster"]["extensions"] = serde_json::json!([
        {"name": "another", "extension": {"not": "this"}},
        {"name": "client.authentication.k8s.io/exec", "extension": {"audience": "team"}},
    ]);
    let details = |view: &Value| wanted(view).unwrap().unwrap().cluster_details;
    assert_eq!(details(&view), None);
    view["users"][0]["user"]["exec"]["provideClusterInfo"] = false.into();
    assert_eq!(details(&view), None);
    view["users"][0]["user"]["exec"]["provideClusterInfo"] = true.into();
    assert_eq!(
        details(&view),
        Some(serde_json::json!({"audience": "team"}))
    );
    view["clusters"][0]["cluster"]["extensions"] = serde_json::json!([]);
    assert_eq!(details(&view), Some(Value::Null));
}

#[test]
fn an_address_that_cannot_be_read_is_refused() {
    for (key, address) in [
        ("server", "https://evil.example\\@good.example"),
        ("server", "https://"),
        ("proxy-url", "proxy.example:3128"),
    ] {
        let mut view = view("a-plugin");
        view["clusters"][0]["cluster"][key] = address.into();
        assert_eq!(wanted(&view), Err(Unusable::Address), "{address}");
    }
}

#[test]
fn a_certificate_the_kubeconfig_holds_is_named_by_its_sha_256() {
    let mut view = view("a-plugin");
    // "ABC", in base64.
    view["clusters"][0]["cluster"]["certificate-authority-data"] = "QUJD".into();
    assert_eq!(
        wanted(&view).unwrap().unwrap().certificate.as_deref(),
        Some("b5d4045c3f466fa91fe2cc6abe79232a1a57cdf104f7a26e716e0a1e2789df78")
    );
}

#[test]
fn an_old_sign_in_that_names_a_program_is_refused_and_one_that_names_none_is_not() {
    for provider in [
        serde_json::json!({"name": "gcp", "config": {"cmd-path": "/opt/gcloud"}}),
        serde_json::json!({"name": "other", "config": {"cmd-path": "/opt/x"}}),
    ] {
        let view = serde_json::json!({"users": [{"name": "u", "user": {
            "auth-provider": provider
        }}]});
        assert_eq!(wanted(&view), Err(Unusable::OldWay));
    }
    let oidc = serde_json::json!({"users": [{"name": "u", "user": {
        "auth-provider": {"name": "oidc", "config": {}}
    }}]});
    assert_eq!(wanted(&oidc), Ok(None));
}

#[cfg(unix)]
fn plugin_in(folder: &Path, name: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(folder).unwrap();
    let file = folder.join(name);
    std::fs::write(&file, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_plugin_in_a_known_folder_under_the_home_is_found_there() {
    for (folder, plugin) in [
        (".krew/bin", "kubelogin-in-no-other-folder"),
        ("bin", "oci-in-no-other-folder"),
        ("lib/oracle-cli/bin", "oci-in-no-other-folder"),
    ] {
        let home = tempfile::tempdir().unwrap();
        plugin_in(&home.path().join(folder), plugin);
        assert_eq!(
            find(plugin, None, Some(home.path())),
            Where::In(home.path().join(folder))
        );
    }
}

#[cfg(unix)]
#[test]
fn a_plugin_in_no_known_folder_is_missing_until_its_folder_is_named() {
    let home = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    plugin_in(
        elsewhere.path(),
        "gke-gcloud-auth-plugin-not-installed-anywhere",
    );
    let command = "gke-gcloud-auth-plugin-not-installed-anywhere";
    assert_eq!(find(command, None, Some(home.path())), Where::Missing);
    assert_eq!(
        find(command, Some(elsewhere.path()), Some(home.path())),
        Where::In(elsewhere.path().to_path_buf())
    );
}

#[test]
fn the_folder_is_never_searched_with_a_relative_one() {
    assert_eq!(
        find("x-plugin-xyz", Some(Path::new("relative/bin")), None),
        Where::Missing
    );
}

#[test]
fn a_missing_plugin_is_named_with_what_to_do() {
    assert_eq!(
        needs("gke-gcloud-auth-plugin"),
        "Needs gke-gcloud-auth-plugin, not found. Your kubeconfig signs in with it, and purlis \
         looks in the usual install folders only. Name the folder it is in."
    );
}

// The app's own PATH is never searched: /bin/sh is on every PATH and in none of the known
// folders (macOS keeps nothing of the name in /usr/bin).
#[cfg(target_os = "macos")]
#[test]
fn a_plugin_only_on_the_apps_own_path_is_missing() {
    assert!(Path::new("/bin/sh").exists());
    assert_eq!(find("sh", None, None), Where::Missing);
}
