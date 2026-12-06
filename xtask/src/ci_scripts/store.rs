// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! `packaging/ci/upload.sh` and `publish.sh` against a stand-in for the
//! buckets' command line, which keeps a bucket as a folder: where a build
//! goes, what publishing checks and writes, and that the update manifest's
//! signature is a real one.

use std::path::PathBuf;

use super::{desktop, run, script, Ran, Scratch};
use crate::dist::sha256_hex;

/// `aws`, with `s3://<bucket>/<key>` kept as `$STORE/<bucket>/<key>`.
const AWS: &str = r#"at() { echo "$1" | sed "s|^s3://|$STORE/|"; }
case "$1 $2" in
"sts get-caller-identity")
    [ -z "${NO_SIGN_IN:-}" ] || exit 1
    echo "signed in as ${AWS_ACCESS_KEY_ID:-the machine}" >> "$SEEN" ;;
"sts assume-role-with-web-identity")
    # The run's identity token arrives as a file.
    echo "token: $(cat "${8#file://}")" >> "$SEEN"
    echo "KEYID SECRET SESSION" ;;
"s3 cp")
    from=$(at "$3"); to=$(at "$4")
    case "$*" in
    *--recursive*) [ -d "$from" ] || exit 0; mkdir -p "$to"; cp -R "$from/." "$to/" ;;
    *) mkdir -p "$(dirname "$to")"; cp "$from" "$to" ;;
    esac ;;
esac"#;

const BUILDS: &str = "the-builds-bucket";
const RELEASE: &str = "the-release-bucket";
const COMMIT: &str = "0123456789ab";

struct World {
    scratch: Scratch,
    desktop: PathBuf,
}

impl World {
    fn new(name: &str) -> Self {
        let scratch = Scratch::new(name);
        let desktop = desktop(&scratch, "work/isonomic-desktop");
        scratch.commit(&desktop, "the window");
        scratch.tool("aws", AWS);
        Self { scratch, desktop }
    }

    fn script(&self, name: &str, args: &[&str], env: &[(&str, &str)]) -> Ran {
        let mut command = self.scratch.command("bash", &self.desktop);
        command
            .arg(script(name))
            .args(args)
            .env("STORE", self.scratch.path("store"))
            .env("SEEN", self.scratch.path("seen"))
            .env("RUNNER_TEMP", &self.scratch.0)
            .envs(env.iter().copied());
        run(command)
    }

    fn stored(&self, key: &str) -> PathBuf {
        self.scratch.path("store").join(key)
    }

    /// This checkout's folder in the builds bucket, for `kind`.
    fn key(&self, kind: &str) -> String {
        let head = self
            .scratch
            .git(&self.desktop, &["rev-parse", "--short=12", "HEAD"]);
        format!("{kind}/0.9.0-1-{head}")
    }
}

#[test]
fn a_build_goes_to_the_private_bucket_under_its_kind_and_commit() {
    let world = World::new("upload");
    world.scratch.write(
        "work/isonomic-desktop/dist/release/Isonomic.tar.gz",
        "archive",
    );
    let env = [
        ("ISONOMIC_BUILDS_BUCKET", BUILDS),
        ("ISONOMIC_BUILD_KIND", "nightly"),
    ];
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
    // The bucket's name is hidden from the log before anything names it.
    let mask = format!("::add-mask::{BUILDS}");
    assert!(ran.text.find(&mask).unwrap() <= ran.text.find(BUILDS).unwrap());

    // A tag's build, and any other branch's, have their own folders.
    let ran = world.script(
        "upload.sh",
        &["--check"],
        &[env[0], ("ISONOMIC_BUILD_KIND", "tags")],
    );
    assert!(ran.text.contains(&world.key("tags")), "{}", ran.text);
    let ran = world.script("upload.sh", &["--check"], &[env[0]]);
    assert!(ran.text.contains(&world.key("branches")), "{}", ran.text);
}

#[test]
fn a_build_with_nowhere_to_go_stops_before_it_is_made() {
    let world = World::new("nowhere");
    let ran = world.script("upload.sh", &["--check"], &[]);
    assert!(
        !ran.ok && ran.text.contains("ISONOMIC_BUILDS_BUCKET is not set"),
        "{}",
        ran.text
    );

    let bucket = ("ISONOMIC_BUILDS_BUCKET", BUILDS);
    let ran = world.script("upload.sh", &["--check"], &[bucket, ("NO_SIGN_IN", "1")]);
    assert!(
        !ran.ok && ran.text.contains("cannot sign in"),
        "{}",
        ran.text
    );

    let ran = world.script(
        "upload.sh",
        &["--check"],
        &[bucket, ("ISONOMIC_BUILD_KIND", "public")],
    );
    assert!(
        !ran.ok && ran.text.contains("nightly, tags or branches"),
        "{}",
        ran.text
    );

    // Nothing built: nothing to upload.
    let ran = world.script("upload.sh", &[], &[bucket]);
    assert!(
        !ran.ok && ran.text.contains("nothing was built"),
        "{}",
        ran.text
    );

    // A role needs the run's identity token.
    let ran = world.script(
        "upload.sh",
        &["--check"],
        &[bucket, ("ISONOMIC_AWS_ROLE", "a-role")],
    );
    assert!(
        !ran.ok && ran.text.contains("id-token: write"),
        "{}",
        ran.text
    );
}

#[test]
fn a_role_is_taken_with_the_runs_identity_and_no_token_on_a_command_line() {
    let world = World::new("role");
    world.scratch.tool(
        "curl",
        "cat >> \"$SEEN\"; echo '{\"count\":1,\"value\":\"the-identity\"}'",
    );
    let ran = world.script(
        "upload.sh",
        &["--check"],
        &[
            ("ISONOMIC_BUILDS_BUCKET", BUILDS),
            ("ISONOMIC_AWS_ROLE", "a-role"),
            ("ISONOMIC_AWS_REGION", "a-region"),
            ("ACTIONS_ID_TOKEN_REQUEST_URL", "https://token.test/?v=1"),
            ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "the-request-token"),
        ],
    );
    assert!(ran.ok, "{}", ran.text);
    let seen = world.scratch.read("seen");
    // The request's own token went to curl on its input.
    assert!(
        seen.contains("Authorization: bearer the-request-token"),
        "{seen}"
    );
    assert!(seen.contains("token: the-identity\n"), "{seen}");
    // What follows is signed in with the role's keys.
    assert!(seen.ends_with("signed in as KEYID\n"), "{seen}");
    let calls = world.scratch.calls();
    assert!(calls.contains("--role-arn a-role"), "{calls}");
    for secret in ["the-request-token", "the-identity", "SECRET", "SESSION"] {
        assert!(!calls.contains(secret), "{calls}");
        assert!(!ran.text.contains(secret), "{}", ran.text);
    }
    // The token's file is gone.
    let left: Vec<_> = std::fs::read_dir(&world.scratch.0)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().contains("identity"))
        .collect();
    assert!(left.is_empty());
}

/// A build in the builds bucket, as the Mac and a Linux machine upload it,
/// and a signing key. Returns the build's folder.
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
            "{{\n  \"name\": \"Isonomic\",\n  \"version\": \"0.9.0\",\n  \"build\": \"225\",\n  \"file\": \"{linux}.tar.gz\",\n  \"size_bytes\": 11,\n  \"sha256\": \"{hash}\",\n  \"os\": \"linux\"\n}}\n"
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
    let mut all = vec![
        ("ISONOMIC_BUILDS_BUCKET", BUILDS),
        ("ISONOMIC_RELEASE_BUCKET", RELEASE),
        ("ISONOMIC_UPDATE_SIGNING_KEY", key.as_str()),
    ];
    all.extend_from_slice(env);
    world.script("publish.sh", &[build], &all)
}

#[test]
fn publishing_copies_the_build_and_signs_the_update_manifest() {
    let world = World::new("publish");
    let build = a_build(&world);
    let ran = publish(&world, &build, &[("ISONOMIC_RELEASE_DISTRIBUTION", "DIST")]);
    assert!(ran.ok, "{}", ran.text);

    let folder = format!("{RELEASE}/releases/0.9.0-225-{COMMIT}");
    for file in [
        "Isonomic-0.9.0-225.dmg",
        "Isonomic-0.9.0-225-linux-x86_64.tar.gz",
        "Opening Isonomic the first time.md",
    ] {
        assert!(
            world.stored(&format!("{folder}/{file}")).is_file(),
            "{file}"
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
    let downloads = value["downloads"].as_array().unwrap();
    assert_eq!(downloads.len(), 2);
    for download in downloads {
        let file = download["file"].as_str().unwrap();
        let bytes = std::fs::read(world.stored(&format!("{folder}/{file}"))).unwrap();
        assert_eq!(download["sha256"], sha256_hex(&bytes).as_str());
    }

    // The signature beside it is the key's, over the manifest's bytes.
    let verify = |manifest: &PathBuf| {
        let sh = "openssl pkey -in key.pem -pubout -out public.pem \
            && openssl base64 -d -A -in \"$1.sig\" -out signature \
            && openssl pkeyutl -verify -pubin -inkey public.pem -rawin -in \"$1\" -sigfile signature";
        let mut command = world.scratch.command("sh", &world.scratch.0);
        command.args(["-c", sh, "sh"]).arg(manifest);
        run(command).ok
    };
    assert!(verify(&manifest));
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, text.replace("0.9.0", "9.9.9")).unwrap();
    assert!(!verify(&manifest));

    // The summary gives the public key; the key itself was a file only
    // while it signed, and never an argument. Both buckets are hidden.
    assert!(
        ran.text.contains("-----BEGIN PUBLIC KEY-----"),
        "{}",
        ran.text
    );
    let calls = world.scratch.calls();
    let secret = world.scratch.read("key.pem");
    let secret = secret.lines().nth(1).unwrap();
    assert!(!calls.contains(secret) && !ran.text.contains(secret));
    assert!(ran.text.contains(&format!("::add-mask::{RELEASE}")));
    assert!(calls.contains(
        "aws cloudfront create-invalidation --distribution-id DIST --paths /releases/0.9.0-225-0123456789ab/* /updates/stable.json /updates/stable.json.sig"
    ), "{calls}");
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
        &[
            ("ISONOMIC_BUILDS_BUCKET", BUILDS),
            ("ISONOMIC_RELEASE_BUCKET", RELEASE),
            ("ISONOMIC_UPDATE_SIGNING_KEY", &encoded),
        ],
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
    let ran = publish(&world, &build, &[("ISONOMIC_RELEASE_BUCKET", BUILDS)]);
    assert!(
        !ran.ok && ran.text.contains("builds must stay private"),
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
        ("GITHUB_TOKEN", "the-run-token"),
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
    assert!(world
        .stored(&format!("{RELEASE}/updates/stable.json"))
        .is_file());
}
