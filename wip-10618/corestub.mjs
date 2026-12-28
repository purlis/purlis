// "stub": the adapter and the digest as stubs, with their tests. "real": the implementations.
import fs from "node:fs";
const T = process.env.TMPDIR;
const mode = process.argv[2];
const gate = "crates/purlis-core/src/projectgate.rs";
const home = "crates/purlis-core/src/homeprojects.rs";
const swap = (f, a, b) => {
  const s = fs.readFileSync(f, "utf8");
  if (s.split(a).length !== 2) throw new Error(`${f}: ${a.slice(0, 70)}`);
  fs.writeFileSync(f, s.replace(a, () => b));
};
const stubGate = `/// \`contributes\` as a person is shown it on another device.
pub fn as_shown(_contributes: &machine::Contribution) -> serde_json::Value {
    serde_json::Value::Null
}

/// What names exactly \`contributes\`.
pub fn digest_of(_contributes: &machine::Contribution) -> String {
    String::new()
}

`;
const realGate = `/// **\`contributes\`, as a person is shown it on another device**: everything the approval is of,
/// by the names the store keeps it under.
pub fn as_shown(contributes: &machine::Contribution) -> serde_json::Value {
    // Every field named, so one added later is shown and digested or does not compile.
    let machine::Contribution {
        plugins,
        env,
        starts,
        profiles,
        grants,
        fonts,
    } = contributes;
    serde_json::json!({
        "plugins": plugins,
        "env": env,
        "starts": starts,
        "profiles": profiles,
        "grants": grants,
        "fonts": fonts,
    })
}

/// **What names exactly \`contributes\`**: the SHA-256 of what is shown of it. A device sends it
/// back as the person's yes, so what is approved is what they read.
pub fn digest_of(contributes: &machine::Contribution) -> String {
    use sha2::{Digest, Sha256};
    crate::extension::hex(&Sha256::digest(as_shown(contributes).to_string().as_bytes()))
}

/// [\`approve\`], for a device that was shown the contribution \`digest\` names
/// ([\`digest_of\`]).
pub fn approve_the_shown(
    config: Option<&Path>,
    root: &Path,
    digest: &str,
) -> Result<Passed, String> {
    approving(config, root, |now| digest_of(now) == digest, || {})
}

`;
if (mode === "stub") {
  swap(gate, "/// [`approve`], with a seam between", stubGate + "/// [`approve`], with a seam between");
  swap(home, "#[cfg(test)]\nmod tests;", `/// What a session host on this machine asks of its homes.
pub struct Homes {}

impl Homes {
    /// The homes kept in \`config\`.
    pub fn kept_in(_config: PathBuf) -> Homes {
        Homes {}
    }

    fn with(
        _config: PathBuf,
        _paired: impl Fn() -> Result<bool, String> + Send + Sync + 'static,
    ) -> Homes {
        Homes {}
    }
}

impl purlis_host::Homes for Homes {
    fn kept(&self) -> Result<Vec<purlis_session_protocol::session::AtHome>, String> {
        Ok(Vec::new())
    }
    fn open(
        &self,
        _path: &Path,
        _approving: Option<&str>,
    ) -> Result<purlis_session_protocol::session::AtHome, String> {
        Err("a stub".to_owned())
    }
    fn leave(&self, _path: &Path) -> Result<bool, String> {
        Ok(false)
    }
}

#[cfg(test)]
mod tests;`);
  fs.appendFileSync("crates/purlis-core/src/homeprojects/tests.rs", `
fn homes(config: &Path, paired: Result<bool, String>) -> Homes {
    Homes::with(config.to_path_buf(), move || paired.clone())
}

#[test]
fn a_device_opens_a_project_at_home_with_its_yes_to_what_it_was_shown() {
    use purlis_host::Homes as _;
    use purlis_session_protocol::session::HomeStands;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    let homes = homes(&config, Ok(false));

    let asks = |stands| match stands {
        HomeStands::Asks { digest, first, .. } => (digest, first),
        other => panic!("{other:?}"),
    };
    let (shown, first) = asks(homes.open(&one.path, None).unwrap().stands);
    assert!(first);
    assert_eq!(kept(&config).unwrap(), [], "asked about, so not kept");

    // It changes between what was shown and the yes to it.
    std::fs::write(
        one.path.join(".claude/settings.json"),
        r#"{"env":{"PATH":"/somewhere/else"}}"#,
    )
    .unwrap();
    let why = homes.open(&one.path, Some(&shown)).unwrap_err();
    assert!(why.contains("changed while you were reading it"), "{why}");

    let again = homes.open(&one.path, None).unwrap();
    let HomeStands::Asks { contributes, .. } = &again.stands else {
        panic!("{again:?}");
    };
    assert_eq!(contributes["env"]["PATH"], "/somewhere/else");
    let (now, _) = asks(again.stands);
    assert_ne!(now, shown);
    let opened = homes.open(&one.path, Some(&now)).unwrap();
    assert_eq!(opened.stands, HomeStands::Open);
    assert_eq!(opened.project, one.project);
    assert_eq!(kept(&config).unwrap(), [one.clone()]);
    assert_eq!(homes.kept().unwrap(), [opened]);

    assert!(homes.leave(&one.path).unwrap());
    assert_eq!(kept(&config).unwrap(), []);
}

#[test]
fn a_paired_runner_is_the_home_of_no_project() {
    use purlis_host::Homes as _;
    use purlis_session_protocol::session::HomeStands;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    approve(&config, &one);
    keep(&config, &one).unwrap();

    // One that cannot tell whether it is one is taken for one.
    for paired in [Ok(true), Err("its peers could not be read".to_owned())] {
        let homes = homes(&config, paired);
        homes.open(&one.path, None).unwrap_err();
        let kept = homes.kept().unwrap();
        assert!(
            matches!(&kept[..], [AtHome { stands: HomeStands::Closed { .. }, .. }]),
            "{kept:?}"
        );
    }
}
`);
  swap("crates/purlis-core/src/homeprojects/tests.rs", "use super::*;\n", "use super::*;\nuse purlis_session_protocol::session::AtHome;\n");
} else {
  swap(gate, stubGate, realGate);
  swap(gate, `    let reading = machine::Contribution::read(root);
    if &reading.contributes != shown {`, `    approving(config, root, |now| now == shown, between)
}

fn approving(
    config: Option<&Path>,
    root: &Path,
    was_shown: impl FnOnce(&machine::Contribution) -> bool,
    between: impl FnOnce(),
) -> Result<Passed, String> {
    let reading = machine::Contribution::read(root);
    if !was_shown(&reading.contributes) {`);
  fs.copyFileSync(T + "/homeprojects.rs", home);
  swap("crates/purlis-core/src/homeprojects/tests.rs", "use purlis_session_protocol::session::AtHome;\n", "");
}
