// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `packaging/ci/upload.sh` and `publish.sh` against a stand-in for the
//! storage step, which keeps each store as a folder: where a build goes,
//! how the step is fetched, what publishing checks and writes, and that the
//! update manifest's signature is a real one.

use std::path::PathBuf;

use super::{desktop, run, script, Ran, Scratch};
use crate::dist::sha256_hex;

/// The storage step: the private store is `$STORE/builds`, the release
/// store `$STORE/release`. It writes down what it was asked and whether it
/// was handed a key.
pub const STEP: &str = r#"echo "store $*" >> "$CALLS"
echo "keys: ${ISONOMIC_STORE_KEY:-}${ISONOMIC_UPDATE_SIGNING_KEY:-}${ISONOMIC_RUN_TOKEN:-}${GITHUB_TOKEN:-}" >> "$SEEN"
! ls "${RUNNER_TEMP:-/nonexistent}"/isonomic-publish.*/key.pem > /dev/null 2>&1 || echo "keys: a signing key file" >> "$SEEN"
case $1 in
check) [ "${NO_STORE:-}" != "$2" ] ;;
put) mkdir -p "$STORE/builds/$3" && cp -R "$2/." "$STORE/builds/$3/" ;;
get) [ ! -d "$STORE/builds/$2" ] || cp -R "$STORE/builds/$2/." "$3/" ;;
release) mkdir -p "$STORE/release/$3" && cp -R "$2/." "$STORE/release/$3/" ;;
point) mkdir -p "$(dirname "$STORE/release/$3")" && cp "$2" "$STORE/release/$3" ;;
refresh) ;;
*) exit 2 ;;
esac
"#;

const BUILDS: &str = "builds";
const RELEASE: &str = "release";
const COMMIT: &str = "0123456789ab";

pub struct World {
    pub scratch: Scratch,
    desktop: PathBuf,
}

impl World {
    pub fn new(name: &str) -> Self {
        let scratch = Scratch::new(name);
        let desktop = desktop(&scratch, "work/isonomic-desktop");
        scratch.commit(&desktop, "the window");
        scratch.write("steps/desktop-release/store.sh", STEP);
        Self { scratch, desktop }
    }

    pub fn script(&self, name: &str, args: &[&str], env: &[(&str, &str)]) -> Ran {
        let mut command = self.scratch.command("bash", &self.desktop);
        command
            .arg(script(name))
            .args(args)
            .env("ISONOMIC_STORE_STEPS", self.scratch.path("steps"))
            .env("STORE", self.scratch.path("store"))
            .env("SEEN", self.scratch.path("seen"))
            .env("RUNNER_TEMP", &self.scratch.0)
            .envs(env.iter().copied());
        run(command)
    }

    fn stored(&self, key: &str) -> PathBuf {
        self.scratch.path("store").join(key)
    }

    /// This checkout's key in the private store, for `kind`.
    fn key(&self, kind: &str) -> String {
        let head = self
            .scratch
            .git(&self.desktop, &["rev-parse", "--short=12", "HEAD"]);
        format!("{kind}/0.9.0-1-{head}")
    }
}

#[test]
fn a_build_goes_to_the_private_store_under_its_kind_and_commit() {
    let world = World::new("upload");
    world.scratch.write(
        "work/isonomic-desktop/dist/release/Isonomic.tar.gz",
        "archive",
    );
    let env = [("ISONOMIC_BUILD_KIND", "nightly")];
    let key = world.key("nightly");
    let ran = world.script("upload.sh", &["--check"], &env);
    assert!(
        ran.ok && ran.text.contains(&format!("under {key}/")),
        "{}",
        ran.text
    );
    assert!(!world.stored(BUILDS).exists());

    let ran = world.script("upload.sh", &[], &env);
    assert!(ran.ok, "{}", ran.text);
    let file = world.stored(&format!("{BUILDS}/{key}/Isonomic.tar.gz"));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "archive");
    assert!(
        ran.text.contains(&format!("- `{key}/Isonomic.tar.gz`")),
        "{}",
        ran.text
    );
    // Nothing went to the release store.
    assert!(!world.stored(RELEASE).exists());
    assert!(!world.scratch.calls().contains("store release"));

    // A tag's build, and any other branch's, have their own keys.
    let ran = world.script(
        "upload.sh",
        &["--check"],
        &[("ISONOMIC_BUILD_KIND", "tags")],
    );
    assert!(ran.text.contains(&world.key("tags")), "{}", ran.text);
    let ran = world.script("upload.sh", &["--check"], &[]);
    assert!(ran.text.contains(&world.key("branches")), "{}", ran.text);
}

#[test]
fn a_build_with_nowhere_to_go_stops_before_it_is_made() {
    let world = World::new("nowhere");
    // No storage step is set up.
    let ran = world.script("upload.sh", &["--check"], &[("ISONOMIC_STORE_STEPS", "")]);
    assert!(
        !ran.ok && ran.text.contains("no storage step is set up"),
        "{}",
        ran.text
    );
    // A folder that does not hold the step.
    let empty = world.scratch.path("empty");
    let ran = world.script(
        "upload.sh",
        &["--check"],
        &[("ISONOMIC_STORE_STEPS", empty.to_str().unwrap())],
    );
    assert!(!ran.ok && ran.text.contains("is missing"), "{}", ran.text);
    // The step cannot reach the store.
    let ran = world.script("upload.sh", &["--check"], &[("NO_STORE", "builds")]);
    assert!(
        !ran.ok && ran.text.contains("cannot reach the private store"),
        "{}",
        ran.text
    );

    let ran = world.script(
        "upload.sh",
        &["--check"],
        &[("ISONOMIC_BUILD_KIND", "public")],
    );
    assert!(
        !ran.ok && ran.text.contains("nightly, tags or branches"),
        "{}",
        ran.text
    );

    // Nothing built: nothing to upload.
    let ran = world.script("upload.sh", &[], &[]);
    assert!(
        !ran.ok && ran.text.contains("nothing was built"),
        "{}",
        ran.text
    );
    assert!(!world.stored(BUILDS).exists());
}

/// A build in the private store, as the Mac and a Linux machine upload it,
/// and a signing key. Returns the build's key.
fn a_build(world: &World) -> String {
    let build = format!("tags/0.9.0-225-{COMMIT}");
    let put = |file: &str, text: &str| {
        world
            .scratch
            .write(&format!("store/{BUILDS}/{build}/{file}"), text);
    };
    // The Linux manifest as package.sh writes it, the Mac's as the release
    // task does.
    let linux = "Isonomic-0.9.0-225-linux-x86_64";
    put(&format!("{linux}.tar.gz"), "the archive");
    let hash = sha256_hex(b"the archive");
    put(
        &format!("{linux}.tar.gz.sha256"),
        &format!("{hash}  {linux}.tar.gz\n"),
    );
    put(
        &format!("{linux}.json"),
        &format!(
            "{{\n  \"name\": \"Isonomic\",\n  \"version\": \"0.9.0\",\n  \"build\": \"225\",\n  \"file\": \"{linux}.tar.gz\",\n  \"size_bytes\": 11,\n  \"sha256\": \"{hash}\",\n  \"os\": \"linux\",\n  \"architectures\": [\"x86_64\"]\n}}\n"
        ),
    );
    let mac = "Isonomic-0.9.0-225";
    put(&format!("{mac}.dmg"), "the image");
    let hash = sha256_hex(b"the image");
    put(
        &format!("{mac}.dmg.sha256"),
        &format!("{hash}  {mac}.dmg\n"),
    );
    let download = crate::dist::Download {
        file: &format!("{mac}.dmg"),
        size: 9,
        sha256: &hash,
        architectures: &["x86_64", "aarch64"],
        signed: "ad-hoc",
        notarized: false,
    };
    put(
        &format!("{mac}.json"),
        &crate::dist::manifest("0.9.0", "225", &download),
    );
    put("Opening Isonomic the first time.md", "the note");

    let mut openssl = world.scratch.command("openssl", &world.scratch.0);
    openssl.args(["genpkey", "-algorithm", "ed25519", "-out", "key.pem"]);
    assert!(run(openssl).ok);
    build
}

fn publish(world: &World, build: &str, env: &[(&str, &str)]) -> Ran {
    let key = world.scratch.read("key.pem");
    let mut all = vec![("ISONOMIC_UPDATE_SIGNING_KEY", key.as_str())];
    all.extend_from_slice(env);
    world.script("publish.sh", &[build], &all)
}

#[test]
fn publishing_copies_the_build_and_signs_the_update_manifest() {
    let world = World::new("publish");
    let build = a_build(&world);
    // A file no manifest names, as anyone who can write to the private
    // store could add one.
    world
        .scratch
        .write(&format!("store/{BUILDS}/{build}/stray.txt"), "unchecked");
    let ran = publish(&world, &build, &[]);
    assert!(ran.ok, "{}", ran.text);

    // Each download, its hash file and its manifest are published, and
    // nothing else: the note and the stray file stay private, and the
    // summary says so.
    let folder = format!("{RELEASE}/releases/0.9.0-225-{COMMIT}");
    let mut published: Vec<String> = std::fs::read_dir(world.stored(&folder))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    published.sort();
    assert_eq!(
        published,
        [
            "Isonomic-0.9.0-225-linux-x86_64.json",
            "Isonomic-0.9.0-225-linux-x86_64.tar.gz",
            "Isonomic-0.9.0-225-linux-x86_64.tar.gz.sha256",
            "Isonomic-0.9.0-225.dmg",
            "Isonomic-0.9.0-225.dmg.sha256",
            "Isonomic-0.9.0-225.json",
        ]
    );
    let not_published = ran.text.split("Not published").nth(1).unwrap_or_default();
    for file in ["stray.txt", "Opening Isonomic the first time.md"] {
        assert!(
            not_published.contains(&format!("- `{file}`")),
            "{}",
            ran.text
        );
    }
    let manifest = world.stored(&format!("{RELEASE}/updates/stable.json"));
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
    assert_eq!(value["channel"], "stable");
    assert_eq!(value["version"], "0.9.0");
    assert_eq!(value["build"], "225");
    assert_eq!(value["commit"], COMMIT);
    assert_eq!(
        value["path"],
        format!("releases/0.9.0-225-{COMMIT}/").as_str()
    );
    // It is the feed a window reads: both downloads, each found on the
    // feed's server under the release's folder, with its hash.
    let feed_url = "https://updates.example/updates/stable.json";
    let feed = updates::feed::Feed::parse(&std::fs::read(&manifest).unwrap()).unwrap();
    assert_eq!(feed.releases.len(), 2, "{value}");
    for release in &feed.releases {
        let bytes = std::fs::read(world.stored(&format!("{folder}/{}", release.file))).unwrap();
        assert_eq!(release.sha256, sha256_hex(&bytes));
        assert_eq!(
            release.location(feed_url),
            format!(
                "https://updates.example/releases/0.9.0-225-{COMMIT}/{}",
                release.file
            )
        );
    }
    let machine = |os: &str| updates::feed::Machine {
        os: os.into(),
        arch: "x86_64".into(),
        system: Some(vec![14]),
    };
    let older = updates::feed::Version::parse("0.8", "1").unwrap();
    for os in ["macos", "linux"] {
        assert!(feed.newest_for(&machine(os), &older).is_some(), "{os}");
    }

    // The signature beside it is the key's, over the feed's bytes, and a
    // window checks it with the public key the summary gives.
    let public = ran
        .text
        .split("ISONOMIC_UPDATE_KEY=")
        .nth(1)
        .and_then(|rest| rest.get(..64))
        .unwrap_or_default()
        .to_string();
    let key = updates::verify::PublicKey::from_hex(&public).expect("the summary's public key");
    let verify = |manifest: &PathBuf| {
        let signature = std::fs::read_to_string(format!("{}.sig", manifest.display())).unwrap();
        key.verify(&std::fs::read(manifest).unwrap(), &signature)
            .is_ok()
    };
    assert!(verify(&manifest));
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, text.replace("0.9.0", "9.9.9")).unwrap();
    assert!(!verify(&manifest));

    // The summary gives the public key; the key itself was a file only
    // while it signed, never an argument, and never handed to the step.
    assert!(
        ran.text.contains("-----BEGIN PUBLIC KEY-----"),
        "{}",
        ran.text
    );
    let calls = world.scratch.calls();
    let secret = world.scratch.read("key.pem");
    let secret = secret.lines().nth(1).unwrap();
    assert!(!calls.contains(secret) && !ran.text.contains(secret));
    assert!(!world.scratch.read("seen").contains(secret));
    // The signature goes up before the manifest, and the distribution is
    // told what changed last.
    let asked: Vec<&str> = calls
        .lines()
        .filter(|line| line.starts_with("store "))
        .collect();
    let id = format!("0.9.0-225-{COMMIT}");
    assert_eq!(asked[0], "store check release");
    assert!(
        asked[1].starts_with(&format!("store get {build} ")),
        "{calls}"
    );
    assert!(asked[2].ends_with(&format!(" releases/{id}")), "{calls}");
    assert!(
        asked[3].ends_with(" updates/stable.json.sig text/plain"),
        "{calls}"
    );
    assert!(
        asked[4].ends_with(" updates/stable.json application/json"),
        "{calls}"
    );
    assert_eq!(
        asked[5],
        format!("store refresh /releases/{id}/* /updates/stable.json /updates/stable.json.sig")
    );
    assert_eq!(asked.len(), 6, "{calls}");
    // Nothing is left behind.
    let left: Vec<_> = std::fs::read_dir(&world.scratch.0)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().contains("publish"))
        .collect();
    assert!(left.is_empty());

    // Another channel, with the key in base64.
    let encoded = {
        let mut command = world.scratch.command("openssl", &world.scratch.0);
        command.args(["base64", "-A", "-in", "key.pem"]);
        run(command).text
    };
    let ran = world.script(
        "publish.sh",
        &[&build, "beta"],
        &[("ISONOMIC_UPDATE_SIGNING_KEY", &encoded)],
    );
    assert!(ran.ok, "{}", ran.text);
    assert!(verify(
        &world.stored(&format!("{RELEASE}/updates/beta.json"))
    ));
}

#[test]
fn nothing_is_published_that_does_not_check_out() {
    let refused = |name: &str, spoil: &dyn Fn(&World, &str), why: &str| {
        let world = World::new(name);
        let build = a_build(&world);
        spoil(&world, &build);
        let ran = publish(&world, &build, &[]);
        assert!(!ran.ok && ran.text.contains(why), "{name}: {}", ran.text);
        assert!(!world.stored(RELEASE).exists(), "{name}");
    };
    let file = |build: &str, name: &str| format!("store/{BUILDS}/{build}/{name}");
    refused(
        "changed-file",
        &|world, build| {
            world
                .scratch
                .write(&file(build, "Isonomic-0.9.0-225.dmg"), "another image");
        },
        "has SHA-256",
    );
    refused(
        "changed-hash",
        &|world, build| {
            let name = file(build, "Isonomic-0.9.0-225-linux-x86_64.tar.gz.sha256");
            world.scratch.write(&name, "00  x\n");
        },
        "is missing or differs",
    );
    refused(
        "longer-hash-file",
        &|world, build| {
            let name = file(build, "Isonomic-0.9.0-225-linux-x86_64.tar.gz.sha256");
            let text = format!("{}another line\n", world.scratch.read(&name));
            world.scratch.write(&name, &text);
        },
        "is missing or differs",
    );
    refused(
        "named-twice",
        &|world, build| {
            let name = file(build, "Isonomic-0.9.0-225.json");
            let text = world.scratch.read(&name);
            world
                .scratch
                .write(&file(build, "Isonomic-0.9.0-225-again.json"), &text);
        },
        "does not hold",
    );
    refused(
        "missing-file",
        &|world, build| {
            std::fs::remove_file(world.scratch.path(&file(build, "Isonomic-0.9.0-225.dmg")))
                .unwrap();
        },
        "does not hold",
    );
    refused(
        "other-version",
        &|world, build| {
            let name = file(build, "Isonomic-0.9.0-225.json");
            let text = world.scratch.read(&name).replace("\"225\"", "\"224\"");
            world.scratch.write(&name, &text);
        },
        "is not version 0.9.0, build 225",
    );
    refused(
        "no-build",
        &|world, build| {
            std::fs::remove_dir_all(world.scratch.path(&format!("store/{BUILDS}/{build}")))
                .unwrap();
        },
        "holds no build",
    );
    refused(
        "bad-key",
        &|world, _| {
            world.scratch.write("key.pem", "not a key");
        },
        "not a private key",
    );
    refused(
        "other-key",
        &|world, _| {
            let mut openssl = world.scratch.command("openssl", &world.scratch.0);
            openssl.args([
                "genpkey",
                "-algorithm",
                "EC",
                "-pkeyopt",
                "ec_paramgen_curve:P-256",
            ]);
            openssl.args(["-out", "key.pem"]);
            assert!(run(openssl).ok);
        },
        "not an Ed25519 key",
    );

    // What the script will not start with.
    let world = World::new("settings");
    let build = a_build(&world);
    let ran = publish(&world, &build, &[("NO_STORE", "release")]);
    assert!(
        !ran.ok && ran.text.contains("cannot reach the release store"),
        "{}",
        ran.text
    );
    let ran = publish(&world, &build, &[("ISONOMIC_UPDATE_SIGNING_KEY", "")]);
    assert!(
        !ran.ok && ran.text.contains("never published unsigned"),
        "{}",
        ran.text
    );
    let ran = publish(&world, "tags/../elsewhere", &[]);
    assert!(!ran.ok && ran.text.contains("usage"), "{}", ran.text);
    assert!(!world.stored(RELEASE).exists());
}

#[test]
fn a_run_publishes_only_from_an_environment_with_a_reviewer() {
    let run_env = [
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_API_URL", "https://api.test"),
        ("GITHUB_REPOSITORY", "isonomic-org/isonomic-desktop"),
        ("ISONOMIC_RUN_TOKEN", "the-run-token"),
        ("ISONOMIC_ENVIRONMENT", "release"),
    ];
    // An environment nobody set up approves everything: refused.
    for (name, answer) in [
        (
            "open",
            r#"echo '{"name": "release", "protection_rules": []}'"#,
        ),
        ("unread", "exit 22"),
    ] {
        let world = World::new(name);
        let build = a_build(&world);
        world
            .scratch
            .tool("curl", &format!("cat >> \"$SEEN\"; {answer}"));
        let ran = publish(&world, &build, &run_env);
        assert!(
            !ran.ok && ran.text.contains("no required reviewer"),
            "{}",
            ran.text
        );
        assert!(!world.stored(RELEASE).exists());
    }

    let world = World::new("reviewed");
    let build = a_build(&world);
    world.scratch.tool(
        "curl",
        r#"cat >> "$SEEN"; echo '{"protection_rules": [{"id": 1, "type": "required_reviewers"}]}'"#,
    );
    let ran = publish(&world, &build, &run_env);
    assert!(ran.ok, "{}", ran.text);
    let seen = world.scratch.read("seen");
    assert!(
        seen.contains("https://api.test/repos/isonomic-org/isonomic-desktop/environments/release"),
        "{seen}"
    );
    assert!(!world.scratch.calls().contains("the-run-token"));
    // The step saw no key, no token and no signing key file.
    assert!(
        seen.lines()
            .filter(|line| line.starts_with("keys:"))
            .all(|line| line == "keys: "),
        "{seen}"
    );
    assert!(world
        .stored(&format!("{RELEASE}/updates/stable.json"))
        .is_file());
}
