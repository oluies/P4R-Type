# Publishing to Maven Central

This library publishes to **Maven Central** so consumers (QuackMPP) resolve it
with no authentication:

```scala
// Mill 0.12+/1.x
mvn"io.github.oluies::p4rt-scala:0.2.3"
// Mill 0.11 and earlier
ivy"io.github.oluies::p4rt-scala:0.2.3"
```

Releases are cut by **CI, on a tag** — `.github/workflows/release.yml`. Nothing
about a release is done by hand on a laptop, and no credential ever sits in a
shell history: the signing key and the Portal token are repo secrets, the
artifact is built from a clean checkout, and the published version cannot
disagree with the tag because it *is* the tag (`v0.1.0` → `RELEASE_VERSION=0.1.0`,
consumed by `version` in `build.sbt`). Between releases `main` stays on the next
`-SNAPSHOT`; no release ever edits a tracked file.

**Released:** `0.2.3` on 2026-12-17 from tag `v0.2.3`, `0.2.2` on 2026-12-02,
`0.2.1` on 2026-10-17, `0.2.0` on 2026-10-01, `0.1.0` on 2026-07-22.

Every release is checked from a consumer's position once it is public, which is
the only check that covers the Portal's own publishing step — a workflow that
reports success has uploaded a bundle, not published an artifact. Four things,
and they are deliberately about what a resolver sees rather than what the build
intended:

* all eight files serve (`.pom`, `.jar`, `-sources.jar`, `-javadoc.jar`, and an
  `.asc` beside each);
* `maven-metadata.xml` lists the new version as both `<latest>` and `<release>`;
* the published `.jar.md5` matches the md5 of the downloaded jar;
* the POM declares the dependency versions the release was cut for, and the
  `scala3-library_3` version that sets the consumer's floor.

The last one is the point of the exercise: it is what confirms the bump actually
reached consumers, and whether the release was a patch or a minor.

The figures are not recorded here per release, because a number copied into prose
goes stale the moment the next one ships — run the check instead.

## Why the setup is non-standard

The usual sbt path — `sbt-sonatype` + `sbt-ci-release` — **does not work on this
build**, and the reasons are worth recording so nobody re-discovers them:

* `sbt-sonatype` is **deprecated** (Sonatype retired the legacy OSSRH API it
  drove) and has **no sbt 2 build**. Confirmed: `org/xerial/sbt/sbt-sonatype`
  publishes only `_2.12_1.0` (sbt 1), not `_sbt2_3`.
* `sbt-ci-release` likewise has no sbt 2 build.
* The sbt 2.x Central recipe uses native `sonaUpload` / `localStaging` commands,
  but those are **not in sbt 2.1.2** either. Re-checked on each bump, now that the
  2.1 line is stable rather than at milestone: `help sonaUpload` and
  `help localStaging` both report "No matches". So this is not a wait-for-stable
  problem that 2.1 solved; the commands are simply not there yet.

So the working path is: **sbt-pgp signs into a local staging tree, and the
workflow uploads that tree as a bundle to the Central Portal Publisher API.**

## One-time setup (yours — it involves credentials)

**Never send any of these to the assistant.** Every command below is one you run.

### 1. Central Portal account + namespace

Register at <https://central.sonatype.com> and verify the namespace
`io.github.oluies`. The Portal verifies an `io.github.<user>` namespace by having
you create a throwaway public GitHub repo with the name it gives you. (The
`io.github.oluies` groupId in `build.sbt` was chosen for exactly this — it is
verifiable through your GitHub account, unlike a vanity domain, which needs DNS.)

*Status: done and verified.*

### 2. A GPG key, published to a keyserver

Central requires signed artifacts and checks the public key on a keyserver:

```bash
gpg --full-generate-key                                  # use a passphrase
gpg --keyserver keyserver.ubuntu.com --send-keys <KEY_ID>
```

Use **keyserver.ubuntu.com**. `keys.openpgp.org` is not sufficient on its own: it
strips user IDs from keys whose email is unconfirmed, and Central queries the
Ubuntu keyserver. Verify it actually landed:

```bash
gpg --keyserver keyserver.ubuntu.com --recv-keys <KEY_ID>
```

*Status: key `A04D7C30CE634B97` confirmed present on keyserver.ubuntu.com.*

### 3. Four repo secrets

```bash
# The secret key, armored and base64'd — this is what CI imports.
gpg --armor --export-secret-keys <KEY_ID> | base64 | tr -d '\n' \
  | gh secret set PGP_SECRET

gh secret set PGP_PASSPHRASE            # prompts; paste the key's passphrase
gh secret set CENTRAL_TOKEN_USERNAME    # from Portal -> Account -> Generate User Token
gh secret set CENTRAL_TOKEN_PASSWORD
```

The key **fingerprint is not a secret and is not stored** — the workflow derives
it from the imported key and echoes it, so signing with the wrong key is visible
in the log.

> If a Portal token is ever exposed (pasted into a chat, a log, a screenshot),
> revoke it in the Portal and generate a new one. Tokens are cheap; a compromised
> one can publish under your namespace permanently, because Central releases are
> immutable.

## Cutting a release

### 1. Dry run first

Actions → **Release** → *Run workflow*, leaving `dry_run` checked. This compiles,
runs the full suite, signs, verifies every signature and checksum, and attaches
the bundle to the run — but uploads nothing. It exercises every step except the
upload.

### 2. Tag

Set the version once so no command names a number that has already shipped
(`0.1.0`, `0.2.0`, `0.2.1`, `0.2.2` and `0.2.3` are released and immutable — the
next patch is `0.2.4`, and a change that moves the consumer Scala floor again is a
minor, `0.3.0`):

```bash
VERSION=0.2.4
git tag "v$VERSION" && git push origin "v$VERSION"
```

That triggers the real release. The workflow refuses any version containing
`SNAPSHOT`, and runs `testFull` *before* signing — an artifact whose own tests
fail must never reach Central, because a released version can only be
superseded, never withdrawn.

### 3. Press Publish

The default `publishingType` is `USER_MANAGED`, so the deployment stops at
*validated* and waits for you at
<https://central.sonatype.com/publishing/deployments>. Review it, then publish.
Switch the input to `AUTOMATIC` once you trust the pipeline.

### 4. Wait for the sync

A first-ever artifact takes ~15–30 min to appear on `repo1.maven.org`. After
that, QuackMPP resolves it with no auth, and the `.p4rt-version` marker /
build-from-source job on the QuackMPP side can be deleted.

### 5. Bump

Three kinds of literal version to move after a release; all are easy to leave
behind, and a consumer reads the second kind:

1. **The snapshot fallback** in `build.sbt` — move it to the next `-SNAPSHOT`
   (`0.2.4-SNAPSHOT` now that `0.2.3` is out) so local and CI builds stop
   claiming a number that is already published and immutable. The released
   version comes from the tag regardless, so this only affects non-release
   builds — but a snapshot sharing a number with a released artifact is exactly
   the ambiguity that makes a resolver report the wrong thing.

2. **The consumer coordinate**, wherever a released version is quoted for people
   to copy. Today that is: `README.md` (sbt and Mill snippets near the top),
   this file's header, and `UPGRADE.md` (the `mvnDeps` line). The Maven Central
   badge in `README.md` auto-updates; the prose examples do not. Bump these only
   when a release actually lands, not at the snapshot bump.

3. **The next-version literals** in this file, which name a number nobody has
   shipped yet rather than one that is out: §2's `VERSION=` and the same line in
   *Releasing from a laptop instead* below. These are the easiest to miss,
   because they read as correct right up until someone pastes one — and the
   laptop path has no CI to catch a version that disagrees with the tag. A
   release in 2026-10 moved §2 and left the laptop copy on `0.1.1`.

## What has actually been verified, and what has not

Publishing is the one area of this repo where "it looks right" is cheapest and
worth least, so: the signing path was exercised end to end against a **throwaway
GPG key in an isolated keyring**, not merely reasoned about. Confirmed:

* `publishSigned` signs unattended with no TTY, given `PGP_PASSPHRASE`. sbt-pgp's
  `CommandLineGpgSigner` then runs `gpg --batch --pinentry-mode loopback
  --passphrase …`; without a passphrase set it uses `--use-agent` and dies on a
  runner with `gpg: signing failed: Inappropriate ioctl for device`.
* The staged tree contains `.jar`, `-sources.jar`, `-javadoc.jar` and `.pom`,
  each with `.asc`, `.md5` and `.sha1` — the full set Central requires.
* All four signatures **cryptographically verify**, not just exist.
* The verification step *fails* when it should: tampering with a jar and
  emptying a `.asc` were both caught, and it passed again once restored.
* The POM carries every field Central demands and no `SNAPSHOT` dependency.
* The published jar has nothing in the default package and no `examples`.

**The upload is now proven too.** `0.1.0` was released through this workflow on
the `v0.1.0` tag and is live on Maven Central. Verified from a consumer's
position rather than from the build that produced it: every artifact and its
`.asc`/`.md5`/`.sha1` is present under
<https://repo1.maven.org/maven2/io/github/oluies/p4rt-scala_3/0.1.0/>, the
published `.sha1` matches the downloaded jar, and both the jar and POM
signatures verify against the key fetched fresh from `keyserver.ubuntu.com` —
not from a local keyring, which would only have proved the key signs its own
output. `0.2.0` followed on the `v0.2.0` tag and is live the same way.

**The gate outlived its own assumption, and it cost a tag.** The first `v0.2.0`
attempt failed at *Verify the staged bundle* with `missing or empty
…p4rt-scala_3-0.2.0.jar.asc.md5`. The bundle was fine; the check was wrong.
[Central's requirements](https://central.sonatype.org/publish/requirements/)
say plainly that "`.asc` files don't need checksum files" — but sbt 2.0.3
emitted them anyway, so `0.1.0` shipped with them and this loop grew to demand
them. A newer sbt stopped, and the gate started rejecting a bundle Central
would have taken. Confirmed from the other side afterwards: `0.2.0` published
with `.jar.asc.md5` returning 404 on `repo1.maven.org`.

Two things are worth keeping from that:

* **It was not sbt-pgp.** 2.3.2's notes advertise *"Removes direct reference to
  Ivy"*, which is exactly the plausible cause, and it is the wrong one — a dry
  run pinned back to 2.3.1 failed identically. The change is in sbt itself,
  somewhere in 2.0.3 → 2.0.9. Pinning the obvious suspect would have wasted a
  second tag.
* **The release path is only exercised at release time.** sbt moved under it
  across four versions with nothing noticing, because CI runs compile and test
  and never `publishSigned`. A dry run gated on changes to `publish.sbt` or
  `release.yml`, or simply run periodically, would have caught this before a
  tag was spent. Nothing does that yet.

**A trap worth naming:** the staging tree is **not** at `target/central-staging`.
sbt 2 resolves `target.value` per project, so it lands at
`target/out/jvm/scala-<scalaVersion>/p4rt-scala/central-staging` — a path that
moves with the Scala version. This document previously gave the wrong one. The
workflow therefore *finds* it (`find target -type d -name central-staging`)
rather than hardcoding it.

## Releasing from a laptop instead

Only if CI is unavailable, and it is genuinely more error-prone — the two
guardrails the workflow gives you for free have to be written out by hand here.
`gpg` must be able to prompt, so run this in a real terminal:

```bash
cd P4R-Type
VERSION=0.2.4

# sbt 2's server outlives the shell that started it and keeps the environment it
# was born with, so a server already running in this project would stage the old
# snapshot version and ignore RELEASE_VERSION entirely (the exact failure the CI
# workflow was restructured to make impossible). Kill it first.
sbt shutdown 2>/dev/null || true

RELEASE_VERSION=$VERSION sbt "clean; publishSigned"

STAGE=$(find target -type d -name central-staging -print -quit)
# Assert what was actually staged before bundling. `find` returning non-empty is
# not enough: a stale server stages a full, valid tree at the *wrong* version,
# which the Portal only rejects after you have signed and uploaded it by hand.
test -d "$STAGE/io/github/oluies/p4rt-scala_3/$VERSION" \
  || { echo "sbt staged the wrong version (stale server?) — expected $VERSION"; exit 1; }

(cd "$STAGE" && zip -qr "/tmp/p4rt-scala-$VERSION-bundle.zip" io)
```

Then upload `/tmp/p4rt-scala-$VERSION-bundle.zip` through the Portal web UI. Tag
the commit afterwards so history matches what was published.
