# Middo

Middo is a keyboard-friendly desktop reader for GitHub and GitLab issues and Plane work items. Switch projects, scan open and closed work by milestone or cycle, and read descriptions alongside the list. After the first sync, you can keep reading offline and see which issues changed when you reconnect.

**Early development.** Middo reads from GitHub.com, GitLab.com, self-managed GitLab, Plane Cloud and self-hosted Plane. Read and review status stay on your device. It excludes pull and merge requests. GitHub and GitLab support issue creation, edits and milestone moves. Plane access is read-only. [Native testing](docs/phase-1-validation.md) has focused on macOS. Windows and Linux still need validation.

## Open Middo on macOS

To run from source, install Node.js 26, pnpm 12, stable Rust with Cargo and the Xcode Command Line Tools. See [desktop setup](CONTRIBUTING.md#desktop-setup) for other platforms. From the repository root:

```sh
pnpm install --frozen-lockfile
pnpm dev
```

`pnpm dev` opens a Middo desktop window. The sidebar shows **Samples only**, the version and `macos`. No browser, account or signing certificate is needed.

To open Middo from Finder without a development server, build one of these apps, then double-click it in `src-tauri/target/debug/bundle/macos/`. Rebuild after changing the source.

- `pnpm build:mac:local` → **Middo Local.app** for real GitHub, GitLab and Plane projects. No Apple development identity required.
- `pnpm build:mac:sample` → **Middo.app** for samples only.

**Browser preview (optional):** With just Node.js and pnpm, run `pnpm install --frozen-lockfile` and `pnpm dev:web`, then open [localhost:1420](http://localhost:1420). Stop `pnpm dev` first because both commands use the same port.

## Try the reader without a GitHub account

Select **Atlas**, press `/` and type `#248`. You should see “Resume uploads after a network interruption”. Press `Esc` to clear the search and browse the surrounding issues. All three sample projects work offline and have fixed unread indicators.

| Action                            | Keyboard                             |
| --------------------------------- | ------------------------------------ |
| Select the previous or next issue | `↑` / `↓`                            |
| Go back after following an issue  | `Cmd+[` or `Ctrl+[`                  |
| Choose a different milestone      | `M`                                  |
| Focus search                      | `/`, `Cmd+F` or `Ctrl+F`             |
| Clear search                      | `Esc`                                |
| Resize a pane                     | `Tab` to its divider, then `←` / `→` |

Projects default to **Open**. Choose **All** to include closed issues or **Closed** to see only those issues. Search matches titles, bodies, labels and workflow stages within the current filter. A standalone issue number such as `#248` selects an exact match.

In **Atlas #248**, expand **Sub-issues** to see which of the two children is closed. Select **#239**, then use the back arrow to return. Follow **#243** or the **alert routing** link in the description to try [issue navigation](docs/guide.md#sub-issues-and-related-work) within Atlas or across projects.

In **Atlas**, choose **In Review** from **Filter issues** to see #243. The same stage appears in the list, reader and Review Inbox. **Open** includes work in progress and in review. Milestone counts show how many issues are closed, even when a filter hides some of them. See [workflow stages](docs/guide.md#workflow-stages) for how Middo reads provider states and labels.

Drag an issue to another milestone or **No Milestone**. In **Manual** mode, drag within a group or use **Option/Alt + ↑/↓** to set a personal order. **Sort issues** also offers Updated, Created and Number. Open issues always come first. Sample changes last only for this session.

## Read your own projects

Use the release app for your existing projects. If building from source, see [desktop setup and signing](CONTRIBUTING.md#desktop-setup). `pnpm dev` opens only sample projects, without connecting to providers or reading saved credentials.

In **Middo Local**, [connect Plane](docs/guide.md#discover-plane-projects) with a session-only API key. For GitHub or GitLab, open the corresponding sidebar button. Enter the GitLab site address if needed. Choose **Use GitHub CLI** or **Use GitLab CLI** once to reconnect automatically on launch with the same CLI account. If upgrading from a version without automatic reconnection, do this once per provider. **Disconnect** turns it off. Pasted tokens work only for the current session.

For live development with persistent credentials, stop any desktop or browser development server, [configure Apple Development signing on macOS](CONTRIBUTING.md#macos-signing), then run:

```sh
pnpm dev:live
```

The development workspace starts empty. It never imports release credentials or projects. Choose a provider in the sidebar. You can keep one connection per provider.

- **GitHub.com** — Use a fine-grained personal access token granting read-only **Issues** and **Metadata** access to selected repositories.
- **GitLab** — Keep `https://gitlab.com` or enter the HTTPS address of your organization’s GitLab installation, then paste a personal access token from that site with `read_api`.
- **Plane** — Keep `https://app.plane.so` for Cloud or enter your self-hosted site. Use HTTPS for remote hosts. Local installations can use `http://localhost:8080` or another loopback port. Enter the [workspace slug and personal access token](docs/guide.md#discover-plane-projects). Search for work items by identifier such as `MAP-42` or by number such as `#42`.

Search by name or path, or paste a repository’s HTTPS URL. Check the projects you want to follow, then confirm the count with **Add**. Only those projects sync. Sample data disappears when you add the first project and returns when you remove the last. Use **+ Add project** to choose more later. No local checkout is required.

The first complete sync marks existing issues read. After that, new or changed issues get a dot. Select one and keep the window focused for a second to mark it read, or use the reader toolbar.

Open **Review Inbox** to find new or changed issue content across saved projects. **Mark reviewed** clears the displayed revision locally, even offline. Reading alone doesn't dismiss it. See the [guide](docs/guide.md#review-inbox) for details.

### GitHub and GitLab actions

Use **+** to create an issue or the pencil beside an issue number to edit its title, Markdown, labels and assignees. Provider writes require explicit submission and permission. Use **Issues — Read and write** on GitHub or `api` on GitLab only if you need these features. Read-only tokens still work for browsing.

Use **Manage milestones** to create, edit, close or reopen a release. GitLab group milestones stay read-only.

Expand **Comments and activity** below an issue to read the discussion, add a comment or reply with a quote. Previously loaded discussions are available offline.

## Local privacy

Release and live development builds store each provider’s token separately in the OS keyring. Middo Local uses memory only for credentials. All three keep separate SQLite caches with plaintext issue content, including private issues. Disconnecting leaves cached projects readable.

See the [desktop guide](docs/guide.md) for token setup, refresh, project removal and optional links to local checkouts.

## Contribute

Start with the [contributing guide](CONTRIBUTING.md) for setup, tests and pull requests. The [product brief](docs/product.md) explains the scope and the [architecture](docs/architecture.md) maps the React and Rust code. For sensitive reports, follow the [security policy](SECURITY.md).

## License

[MIT](LICENSE)
