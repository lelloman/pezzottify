# Paravoid Android integration

The Android app uses a Paravoid commit build, not a public release (none has been
released yet): the `paravoid` version in `gradle/libs.versions.toml` is a
12-character paravoid-android commit. By default JitPack's public build of it is
used, which builds every normal variant but no shell. With `paravoidSource=fucina`
it is the `<commit>-gradle9-bt36` build, published as
`com.lelloman.paravoid:<module>:<version>` to the private Fucina Maven registry
(`https://fucina.homelab/api/packages/lelloman/maven`). Paravoid's Gradle plugins are Groovy and must
be compiled by the same Gradle major as the app, and Gradle 9 uses Groovy 4 (a
Gradle 8 build of the plugins fails at payload packaging here). The shell runtime
classes must also match the installed shell byte for byte: shell 0.5.1939 was built
from Paravoid source with AGP 9, build-tools 36.0.0 and Gradle 9, and its AIDL
classes differ from a build-tools 35 build. A new shell can move to whichever
published build it is built with. The same version pins the
core and Hilt Gradle plugins and the API and runtime libraries. Changing it changes
the shell runtime and contract, so it needs a new shell before any payload.
It adds the `paravoidPackaging` dimension: `normal` and `paravoidAndroid`.
With `paravoidSource=fucina`, Paravoid phone/debug and phone/paravoidTestRelease are enabled; the
production opt-in enables phone/paravoidRelease. Normal
phone/TV build types remain available. Shell TV (LEANBACK) and shrinking are not
supported yet.

## Build

The shell variants below need Fucina's Paravoid build. Select it with
`paravoidSource=fucina` in `local.properties` or `~/.gradle/gradle.properties`, or
with `-PparavoidSource=fucina`. CI and the publish scripts always set it, and
complete packaging refuses to run without it.

Fucina needs LAN or VPN access, Fucina's CA
in the JDK trust store and a package read token. The token comes from
`FUCINA_MAVEN_TOKEN`, else the file named by `FUCINA_MAVEN_TOKEN_FILE`, else
`~/.config/fucina/lellodesign-maven-consume.token`. No Paravoid checkout is needed.
To try unpublished Paravoid changes, publish a pushed revision to Fucina (see
paravoid-android's `release-tests/FUCINA.md`) or use Gradle's `--include-build`
for a one-off local build; do not commit a path to a Paravoid checkout.

No credentials or release signing files are included in this branch.

```sh
ANDROID_HOME=/path/to/sdk ./gradlew \
  :app:assembleNormalPhoneDebug :app:assembleParavoidAndroidPhoneDebug \
  -PparavoidSource=fucina
```

The normal app keeps minSdk 24; the experiment uses
minSdk 30. The normal app depends only on Paravoid's API/base Application class;
the shell runtime is a `paravoidAndroidImplementation` dependency.

For live phone testing, `paravoidTestRelease` is non-debuggable, unshrunk, and
signed with the debug key. It uses release dependency variants; it is **not** a
production-signed release. Normal builds do not expose this test build type.

```sh
ANDROID_HOME=/path/to/sdk ./gradlew \
  :app:assembleParavoidAndroidPhoneParavoidTestRelease \
  -PparavoidSource=fucina \
  -PconnectionPropertiesFile=/path/to/original/android/local.properties
```

The external file supplies only the OIDC issuer/client and server URL; it is not
copied into this worktree. OIDC settings must be nonempty when this option is used.
Do not commit local configuration or signing material. The `.paravoid` identity
and callback registration remain the same as the debug experiment.

## Identity and authentication

| Mode | Application ID | OIDC redirect URI |
| --- | --- | --- |
| Normal phone | `com.lelloman.pezzottify.android` | `com.lelloman.pezzottify.android://oauth/callback` |
| Paravoid disposable test phone | `com.lelloman.pezzottify.android.paravoid` | `com.lelloman.pezzottify.android.paravoid://oauth/callback` |

Production Paravoid uses `com.lelloman.pezzottify.android` and its original OAuth
callback, signing certificate and icon, updating the existing app in place. Only
disposable test builds use `.paravoid` and coexist with separate data.
Provider authorities use `${applicationId}`.
The callback manifest, request URI and callback handler share the flavor's
redirect scheme. **Register the Paravoid URI with the OIDC provider before trying
real login.** Keeping the original scheme would make the two installs compete
for callbacks. Changing the Paravoid application ID later also requires reviewing
this explicitly configured scheme and the provider registration.

OIDC issuer/client settings still come from local.properties. Without those
settings and a test account, startup/callback routing is not proof of login.
The optional trusted authorization broker (README, "Trusted authorization
broker") stays off unless local.properties configures it; its registration with
the identity provider is a separate validation gate.

## Packaging scope

`PezzottifyApplication` extends `ParavoidAndroidApplication`; the optional Hilt
adapter rewrites payload-side injection lookups. The installed manifest keeps
AppAuth/Androidoscopy Activities and other dependency components. Their code goes
into the payload. Adding/changing component declarations requires a new shell.

The default remains embedded DEX packaging: resources, assets and native libraries
stay in the installed APK. Opt-in complete packaging moves those components into
a signed VPK; see the build and delivery acceptance instructions below.
Build and emulator results must be recorded separately from authenticated server,
playback and background-sync coverage. Do not install the normal APK on a personal
device as part of this experiment: its identity is the everyday app's identity.

## Repeatable checks

After the x86_64 build, from this directory:

```sh
python3 check-paravoid.py
python3 smoke-paravoid.py --serial emulator-5584
```

The first command reads APKs and generated manifests. The second refuses physical
device serials and requires an emulator; use a disposable emulator without logged-in
accounts. It installs **both** APKs, force-stops/restarts them, temporarily rotates
the display (restoring its settings), sends a callback without an auth code, and
checks copies of their Room databases. It does not clear app data or use a server.

The initial integration's API-30 and API-36.1/x86_64 runs passed for both modes: login Compose UI, cold start,
restart, Androidoscopy initialization, rotation, isolated callback resolution and
SQLite integrity/Room identity for `StaticsDb` and `user_content`. APK inspection
found five payload DEX files totaling 70,789,516 bytes, requiring Paravoid's updated
32 MiB/file and 128 MiB total bounds (older shells reject this payload).

Not yet proved: real OIDC login/token exchange; Androidoscopy Dashboard/Session
screens; AppAuth's browser Activity lifecycle; authenticated background sync,
playback or assistant JNI execution. ADB cannot directly launch these non-exported
library Activities as the shell UID; do not weaken their exported flags for a test.
Startup and packaged native libraries are not evidence that all those flows work.

## Latest dependency upgrade validation

On 2026-10-02, revision `33340c6` passed both phone/debug APK builds and
`check-paravoid.py` (five payload DEX files totaling 70,950,800 bytes). Both
packaging modes passed lint and all 50 app unit tests each. Normal phone release
and TV debug Kotlin compilation and the standalone player debug APK build passed.
A disposable API-36.1/x86_64 emulator passed `smoke-paravoid.py` for both modes: cold
start, restart, login UI, Androidoscopy initialization, rotation, isolated OAuth
callback routing and Room database integrity. This upgrade did not rerun API 30
or authenticated login, playback and background-sync scenarios.

## Complete packaging

The former `codex/paravoid-v1-packaging` and `codex/paravoid-release-realapp`
experiments are integrated into `dev`. Complete packaging is opt-in; ordinary
normal and embedded DEX builds retain their existing commands.

Generate disposable test keys with `prepare-paravoid-test-keys.py` (a copy of
Paravoid's `packaging-tests/prepare-keys.py`; requires Python `cryptography`),
then build from this directory:

```sh
python3 prepare-paravoid-test-keys.py \
  --application-id com.lelloman.pezzottify.android.paravoid \
  --output /tmp/pezzottify-paravoid-test-keys
./gradlew :app:assembleParavoidAndroidPhoneDebug \
  -PparavoidSource=fucina \
  -PparavoidComplete=true \
  -PparavoidTrustPolicy=/tmp/pezzottify-paravoid-test-keys/trust.json \
  -PparavoidReleaseKey=/tmp/pezzottify-paravoid-test-keys/release.der
python3 check-paravoid-complete.py
```

Outputs under `app/build/outputs/paravoid/paravoidAndroidPhoneDebug/` include
`shell.apk`, `payload.vpk`, its signed `release.json`, `payload.sha256`, packaging
reports and a `baseline-candidate/`. The final ordinary APK output is also the
complete shell. This is embedded bootstrap with updates disabled by default.
Keys stay outside Git; disposable test keys are unsuitable for published artifacts.

To produce a compatible next payload, pass a monotonically increasing
`-PparavoidPayloadVersion=N` and `-PparavoidBaseline=/path/to/accepted`, where
`accepted/paravoidAndroidPhoneDebug/` contains the first build's baseline candidate.
The plugin checks resource IDs and the shell contract against that baseline.
A contract change requires a new shell APK. Complete shells require Android 11
(API 30); the Paravoid-only Room overlay disables pre-unlock execution of Room's
multi-instance invalidation service. Normal APK declarations are unchanged.

## Production APK publication

The production trust policy must name `com.lelloman.pezzottify.android`.
The production variant uses the existing APK release keystore, an app-specific
persistent RSA payload key, and the update server's public head/grant trust keys.
The initial local identity lives in ignored `android/.paravoid-signing/`;
back up `release.pk8` securely and retain `trust.json` for future releases.
Never regenerate this identity for an update or substitute disposable fixture keys.

```sh
./gradlew :app:assembleParavoidAndroidPhoneParavoidRelease \
  -PparavoidSource=fucina \
  -PparavoidComplete=true -PparavoidProduction=true \
  -PparavoidTrustPolicy=.paravoid-signing/trust.json \
  -PparavoidReleaseKey=.paravoid-signing/release.pk8 \
  -PparavoidPayloadVersion=<git-commit-count>
python3 check-paravoid-complete.py \
  app/build/outputs/paravoid/paravoidAndroidPhoneParavoidRelease \
  --application-id com.lelloman.pezzottify.android
```

The production build reads its update server from deployment settings, never from
a built-in host. Set these in `local.properties` (or the file passed with
`-PconnectionPropertiesFile`):

```properties
# HTTPS base URL of the Paravoid update API, ending in /
paravoid.updateBaseUrl=https://updates.example.com/api/paravoid/
# Optional: an installed app allowed to hint the shell to check for updates,
# pinned to its signing-certificate SHA-256 (64 hex characters). Set both or neither.
paravoid.updateTriggerPackage=com.example.store
paravoid.updateTriggerCertificate=<sha256-hex>
```

This non-debuggable, unshrunk release embeds its signed VPK and enables HTTPS
updates at `paravoid.updateBaseUrl` with APK-key authentication, crash recovery and
an App updates button in Settings. There is no separate update launcher. The
configured trigger app, if any, is the sole trusted local update-hint caller,
pinned to its signing certificate. Its hints queue the shell's own authenticated
update check. Background checks and downloads are enabled, with checks every 48
hours (6-hour flex) as a fallback for missed hints; background downloads use
unmetered networks. Acceptance markers remain disabled. Normal production variants
retain their existing shrinking configuration.

While music plays locally (paused playback and controlling another device don't
count), `ParavoidBusyReporter` reports the app busy with `ParavoidUpdates.setBusy`
from the main process: the shell holds automatic restarts and restart prompts, and
every complete shell forwards the state to LelloStore (`busyReportStores`) so it
holds shell APK installs. The normal APK answers LelloStore's consent broadcast
with `UpdateConsentReceiver` instead. This needs a new shell: `setBusy` lives in
the shell's runtime, and the store list and its `<queries>` entry in the shell
manifest, so the contract differs from earlier shell baselines and payloads built
from here on are refused for them. Publish a shell (`kind=apk`) before any payload.

The publish scripts hand the generated artifacts to the update server's publisher,
a command named by `PARAVOID_PUBLISHER` that implements `upload`, `upload-vpk`,
`upload-status`, `distribution` and `publish-vpk`. The publisher's own settings
(server URL, OIDC issuer, client ID, token) come from its environment. Keep them,
with `PARAVOID_PUBLISHER`, in the untracked `scripts/local/paravoid-publish.env`,
which both scripts source when it exists.

Run the publisher's `upload --distribution-mode paravoid --dry-run --json` on the
generated `shell.apk` before authentication. Upload as a draft, inspect the validated
installer and distribution, then use the separate `publish` command with its current
expected revision. Preserve the `baseline-candidate/` after the shell is accepted;
compatible future VPK builds must use that baseline and an increasing payload version.

`bash ../scripts/publish-paravoid-vpk.sh <shell-version-code>` publishes a payload-only
update for an already published shell: it builds against that shell's saved baseline
with `-PparavoidShellVersionCode` pinning the shell version (the manifest is part of
the contract), refuses unless the result is compatible with the accepted contract,
then uploads, waits for validation and publishes the VPK.

`bash ../scripts/publish-paravoid-apk.sh --dry-run --json` builds and validates
this exact production identity. With an authorized `--yes --json`, it uploads
the shell draft for the existing Pezzottify entry. It never publishes the
disposable `.paravoid` test identity.

## Disposable update-delivery acceptance

`-PparavoidAcceptance=true` requires `-PparavoidComplete=true` and enables debug
HTTP updates at `http://127.0.0.1:19165/` and the shell-owned **App updates**
launcher used by the harness. Ordinary complete shells leave this launcher off.
Paravoid acceptance is limited to
debug variants; normal variants keep acceptance disabled. `-PparavoidAcceptanceGeneration=A|B|broken|repair` selects the
Application marker; `broken` deliberately fails startup so the shell's quarantine
and forward-repair paths can be tested. This property is rejected outside acceptance
mode. Normal builds have acceptance disabled, and release-derived builds disable
the marker and fault regardless of build properties.

Paravoid's `release-tests/pezzottify-build.sh` (in the paravoid-android repository)
builds immutable A1/B2/broken4/repair5 artifacts from this app. Use this repository's
`accept-paravoid-delivery.py` for the current controls UI; the older upstream
`pezzottify-device.py` still expects the previous labels and download behavior.
The driver retains the upstream assertions for signed delivery, activation,
incompatible-release refusal, quarantine, repair, app preferences and Room integrity.
It loads the reference distributor and lifecycle-record reader from Paravoid's
source at the pinned version: by default it clones that revision from GitHub into a
temporary directory, or `--paravoid-checkout` names an existing checkout of it. See
paravoid-android's `release-tests/PEZZOTTIFY.md` for the build script's
environment variables. After building the four immutable artifact directories:

```sh
python3 accept-paravoid-delivery.py \
  --serial emulator-5588 --avd YourDisposableAvd \
  --a /path/to/cases/A --b /path/to/cases/B \
  --broken /path/to/cases/broken --repair /path/to/cases/repair \
  --keys /path/to/test-keys --reopen-controls
```

Use only a fresh disposable emulator; the driver refuses a physical device or an
existing app installation. The historical branch/commit references in the upstream
document describe the original fixture, whose properties are now available in `dev`.

CI checks ordinary APK packaging first, then builds complete packaging with
throwaway keys and inspects embedded/standalone payload integrity and code separation.
Delivery acceptance remains an explicit emulator run.

## Combined branch validation

On 2026-10-02, after rebasing the remaining experiments onto `dev` including the
new gravity/steering work, 788 downstream unit tests passed. Both app variants
and all downstream Android modules passed lint after compilation was separated
from lint to avoid a KAPT generated-source race. Normal/DEX APK inspection,
normal phone release compilation and standalone player debug/release builds passed.
A complete updates-disabled shell built and passed payload integrity/separation checks.

Fresh complete acceptance artifacts A1/B2/broken4/repair5 passed on a disposable
API-36.1/x86_64 emulator using `accept-paravoid-delivery.py --reopen-controls`:
embedded Compose/Hilt/Room startup, signed download and confirmed cold activation,
rotation and rejected OAuth callback routing, signed wrong-contract version-3 refusal,
broken-version quarantine, forward repair, retained app-owned preference and both
Room database identities/integrity, and offline final startup. The installed shell
path and SHA-256 stayed unchanged. All four artifacts passed the complete-packaging
integrity/separation checker. This is logged-out emulator evidence; authenticated
login/playback/background sync, assistant JNI calls and physical ARM64 are untested.
