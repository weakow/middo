# Contributing to Middo

For a first change, try the [sample workspace](README.md#try-the-reader-without-a-github-account). A reproducible bug report, a keyboard interaction test or a correction to a setup step is useful on its own.

Search [existing issues](https://github.com/weakow/middo/issues) before filing a report. For a new workflow, describe the decision a reader needs to make and check the [product brief](docs/product.md), [principles](docs/principles.md) and [roadmap](docs/roadmap.md) before starting a large change. Use the [private reporting instructions](SECURITY.md) for vulnerabilities.

## Language

Write issue and pull request titles and descriptions in English. Use English for commit subjects and bodies, release notes, code comments and documentation. Keep commit subjects short and imperative, for example `Fix keyboard focus after switching projects`.

Keep quotations, error messages and test fixtures in their original language when the exact wording matters.

## Branch names

Use `<type>/<short-description>` with a short English description, for example `feat/graphite-theme`, `bug/search-focus`, `docs/setup` or `refactor/reader`. Choose the prefix by purpose, not by author or tool. Use `feat`, `bug`, `fix`, `docs`, `refactor`, `test`, `chore`, `ci`, `build`, `perf`, `style` or `revert`.

CI checks branch pushes and pull request source branches. To catch mistakes before pushing, install the [pre-push hook](.githooks/pre-push) in a clone with the default hooks directory and no existing pre-push hook:

```sh
install -m 755 .githooks/pre-push "$(git rev-parse --git-path hooks/pre-push)"
```

The hook checks destination branch names. It skips `main`, tags and deletions.

## Desktop setup

Use Node.js 26, the pnpm version pinned in [package.json](package.json), stable Rust with Cargo, rustfmt and Clippy, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

- **macOS** — Install the Xcode Command Line Tools.
- **Windows** — Install MSVC build tools and WebView2.
- **Linux** — Install WebKitGTK 4.1 and your distribution's Tauri development packages, D-Bus and OpenSSL development headers, and pkg-config. Credential storage requires an unlocked Secret Service provider.

From the repository root, run `pnpm install --frozen-lockfile` and then `pnpm dev`. The desktop sidebar should show **Samples only**, a version and platform. No project database, provider connection or signing certificate is needed. On macOS the sample commands also look for Cargo in rustup's bin directory without changing your shell configuration.

Tauri runs `pnpm dev:web` internally to serve the frontend on port 1420. To use the browser preview without Rust or native commands, run `pnpm dev:web` on its own. Stop one server before starting the other.

For standalone macOS sync without a development identity, run `pnpm build:mac:local` and open `src-tauri/target/debug/bundle/macos/Middo Local.app`. Check for **Local** next to the platform. This packaged debug build enables `local-workspace` and uses `app.middo.desktop.local` for SQLite. It never uses Middo’s keyring entries. [Connect](docs/guide.md#middo-local) with a session-only token or an existing GitHub or GitLab CLI login that reconnects on launch. Plane uses a session-only API key.

For real sync with hot reload, stop the sample session and run `pnpm dev:live` (macOS setup below). Check for **Dev** next to the platform before connecting a test account. All provider entries and the SQLite database use `app.middo.desktop.dev`, separate from `app.middo.desktop` in release builds. Quit and run `pnpm dev` to return to fixtures. To read existing projects, launch the release app. Do not copy credentials or databases between profiles.

### macOS signing

Use a Mac with the certificate **and its private key** installed. For local development, create an Apple Development certificate in Xcode under Settings → Accounts → Manage Certificates. For distribution, use a Developer ID Application certificate. Run `security find-identity -v -p codesigning` to find each identity's 40-character fingerprint. Set only the one needed in your local shell; never commit certificates, private keys or passwords.

```sh
export MIDDO_DEV_IDENTITY="<Apple Development fingerprint>"
pnpm dev:live
```

The Cargo runner signs the actual executable as `app.middo.desktop.dev` after every Rust rebuild. It checks the Apple trust chain, identifier and pinned certificate before launching. Missing or mismatched identities stop the signed workflow. A new identity may require fresh Keychain approval. To verify continuity, run `codesign -d -r- --verbose=2 src-tauri/target/debug/middo` before and after a Rust change. Expect the same signing identity and designated requirement even if the code hash changes. With a test account, check that a previously authorized credential still works after rebuilding.

```sh
export MIDDO_RELEASE_IDENTITY="<Developer ID Application fingerprint>"
pnpm build:mac
```

This signs and verifies the host release bundle (`src-tauri/target/release/bundle/macos/Middo.app` by default) using the local identity. Leave `APPLE_CERTIFICATE` unset. A signed app alone is not proof of notarization. Follow [Tauri's macOS signing guide](https://v2.tauri.app/distribute/sign/macos/) before distribution.

## Where to make changes

| Change                       | Implementation                                                                                                                                             | Test coverage                                                                                                                                                        |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Navigation, focus or reading | `src/app`, `src/components`                                                                                                                                | `tests/workspace.test.tsx`, `tests/reading.test.tsx`                                                                                                                 |
| Connection or discovery      | `src/components/ProviderConnection.tsx`, `src/components/ProjectPicker.tsx`, `src/lib/native.ts`, `src-tauri/src/connection.rs`, `src-tauri/src/providers` | `tests/github.test.tsx`, `tests/gitlab.test.tsx`, `tests/plane.test.tsx`, `tests/workspace.test.tsx` and Rust tests with scrubbed JSON in `src-tauri/tests/fixtures` |
| Projects, sync or read rules | `src/lib/projects.ts`, `src-tauri/src`, `src-tauri/migrations`                                                                                             | Rust tests alongside each module and interaction tests for visible behavior                                                                                          |

Read the [architecture](docs/architecture.md) and [domain contract](docs/domain.md) before changing command payloads, storage or revision rules. Keep sample data in `src/fixtures`. Use synthetic data in tests so they run without an account.

## Checks

[GitHub Actions](.github/workflows/ci.yml) runs the frontend and Rust checks below in parallel on Ubuntu 24.04 for every push and pull request. The jobs use locked dependencies and need no GitHub account credentials. Native smoke tests and the optional keyring test remain manual.

Run the checks that cover your change. For Markdown, run `pnpm format:check` and follow changed links. Use `pnpm format` to rewrite formatting across the project, or `pnpm exec prettier --write README.md` for a single file.

For the frontend, run from the repository root.

```sh
pnpm format:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
```

For Rust, run the following from the repository root.

```sh
cd src-tauri
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cd ..
```

For credential changes, the optional `cargo test --locked native_round_trip -- --ignored` in `src-tauri` verifies replacement and provider isolation with two disposable OS keyring entries. It requires an unlocked keyring.

For native changes, launch the desktop app, check the version and platform, navigate sample issues by keyboard and exercise the changed path. Use a test repository for live checks. See the [macOS validation notes](docs/phase-1-validation.md) for scenarios and remaining gaps.

For a sample-only macOS development bundle, quit the dev session and run `pnpm build:mac:sample` from the root. Open `src-tauri/target/debug/bundle/macos/Middo.app` in Finder and check that the reader works without Vite. The sample bundle uses `app.middo.desktop.sample`, distinct from the release app. Use `pnpm build:mac` for a signed macOS release or `pnpm tauri build` for host packaging on Windows and Linux.

## Pull requests

1. Work on a focused branch. Include a regression test for a fix when possible. Keep dependency changes and their lockfiles together.
2. Update the relevant guide or contract when behavior changes. Distinguish tested behavior from plans in the roadmap.
3. Explain what changed for readers, how you verified it, and any untested platforms or paths. Use sample data for screenshots. Remove credentials, private repository details and local paths from examples and logs.

Contributions are accepted under the project's [MIT license](LICENSE).
