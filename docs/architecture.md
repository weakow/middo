# Architecture

## Running today

One Tauri 2 executable embeds a Vite React app. Strict TypeScript in src/app owns navigation and presentation. Zustand saves theme and milestone expansion in webview storage. react-resizable-panels saves dimensions. src/fixtures supplies only sample projects. Real projects use typed commands in src/lib/projects.ts. Search and ordering operate on display data.

`pnpm dev` starts Tauri, whose development hook runs `pnpm dev:web` to serve the frontend. The same frontend command works alone for browser previews. `pnpm build:mac:sample` embeds the built frontend in a debug bundle with the macOS identifier `app.middo.desktop.sample` so Finder can distinguish it from the release app.

Tailwind and semantic CSS variables style native controls, Radix menus and Lucide icons. React Markdown uses unified with remark-gfm, rehype-sanitize and rehype-highlight. Raw HTML is skipped. The reader matches sanitized text and links against known project paths for internal navigation. Code, external links and images remain inert. The packaged CSP limits connections to IPC and restricts image sources.

`src/lib/native.ts` invokes `app_info` and expects `version`, `platform` and `profile` strings serialized by Rust. The webview waits for `local`, `liveDev` or `release` before requesting projects. These profiles show samples only after a successful empty project list. Initial lookup failures offer retry instead of showing fixtures. Browser preview bypasses IPC. No filesystem, shell or provider permissions are granted to the webview.

Rust selects the profile once at launch. Tauri development (including `dev --release`) and debug bundles default to `sample`, which registers only `app_info` and never initializes a workspace. Only a development server build accepts `--live-dev`. Its `liveDev` namespace is `app.middo.desktop.dev`. A non-debug build with Tauri's custom protocol selects `release` (`app.middo.desktop`) regardless of the flag. The namespace determines both Tauri's data directory and the keyring service. A webview cannot select or change it.

`pnpm build:mac:local` opts a packaged macOS debug build into the `local` profile via the `local-workspace` feature. It embeds the frontend, uses `app.middo.desktop.local` for SQLite and skips all Middo keyring operations. Disconnect and quit discard the in-memory session. The feature does not change dev server or release behavior.

The GitHub, GitLab and Plane dialogs share a desktop connection component. An uncontrolled password input is cleared on submission and when the site or Plane workspace changes. The PAT crosses typed IPC once and is never returned or put in React state. `provider_connect`, `provider_discover` and `provider_disconnect` accept a closed provider enum (`github`, `gitlab` or `plane`). Only `provider_connect` accepts a destination together with a new token. GitLab takes a site URL and Plane takes a site URL and workspace slug. Discovery and disconnect never accept a destination for a saved credential.

Only `local` accepts `provider_connect_cli`, and only for GitHub and GitLab. A Plane key in Local lasts until disconnect, replacement or quit. An explicit button requests a login from a fixed native command on a blocking thread. Rust selects the executable from known installation directories, clears ambient credentials and checks the exit status and token shape without logging output. `gh` targets GitHub.com; `glab` receives only the canonical root hostname of the validated HTTPS site. A custom port or installation path requires manual entry. The same site object is used for discovery and session binding. The webview receives discovery data, never the CLI token.

After successful CLI discovery, Local upserts one `cli_connections` row per provider (migration 0004). This stores only the provider, canonical host and numeric account ID. Existing projects do not create bindings. The first sync or discovery in a new process shares a lazy lookup via the provider's `OnceCell`. Rust validates the saved destination, reads a fresh CLI token and checks the account ID without enumerating repositories. The GitLab check also validates the PAT owner, activity and scopes. Failed lookups pause that provider until explicit retry, replacement or restart. Disconnect and successful manual-token replacement clear the binding under the same provider lock before updating the in-memory session.

`connection.rs` serializes operations with a separate Tokio read/write lock per provider and runs blocking keyring calls off the async executor. The `github.com`, `gitlab.com` and `plane.so` entries under the active service use Keychain, Windows Credential Manager or Linux Secret Service. The GitLab entry stores a single validated site and token together, so changing either replaces the pair in one write. A legacy bare token is bound only to `https://gitlab.com`. The Plane entry stores the validated site, workspace slug and token in one write. No plaintext fallback exists.

Each provider’s Rust session shares one lazy keyring read across discovery, project addition and sync. A Tokio `OnceCell` retains the result, including missing entries and failures, so queued requests cannot repeat a prompt. Successful writes and removals replace the session result under the provider’s write lock. Quitting discards the session. A failed read returns `credentialsUnavailable` to sync and a safe `{ credentials: string }` error to discovery. Only an explicit **Retry** calls `retry_credentials` with the provider enum. It retries a failed read and returns the saved host or `null`, never the token.

The adapters share an HTTP client configuration with redirects disabled. HTTPS is required except for Plane on localhost or loopback IPs. Only complete discovery permits saving or replacing a token. Reopening the dialog or refreshing rechecks the account with the session credential. Closing dismisses the view while submitted operations finish. Errors omit provider response bodies. Discovery lists stay in memory.

`providers/github.rs` validates identity with `GET /user` and enumerates repository metadata with `GET /user/repos` in pages of 100, capped at 100 pages. Adding a project resolves the repository by immutable GitHub ID and records its current full name. Discovery establishes metadata visibility only and makes no inference about issue or write permissions.

`providers/gitlab.rs` validates an HTTPS base URL for GitLab.com or a self-managed site. It preserves ports and installation paths, rejects userinfo, query strings and fragments, and appends `/api/v4`. TLS uses the system trust store. `GET /personal_access_tokens/self` checks activity, API read access and token owner against `GET /user`. `GET /projects?membership=true` loads up to 100 pages of 100 projects. The adapter constructs page requests itself; credentials never follow provider-supplied links. The normalized `site` is returned with discovery and, on a failed refresh of a saved GitLab site, with a safe `message` for recovery.

`providers/plane.rs` uses the [Plane v1 API](https://developers.plane.so/api-reference/introduction) with an `X-API-Key` header. Cloud uses `https://app.plane.so` for display and `https://api.plane.so/api/v1` for requests. Self-hosted installations retain their port and base path. Rust verifies `users/me/` and enumerates `workspaces/{slug}/projects/` with validated forward cursors. During `provider_connect`, only a 403 or 404 on the first project page after successful authentication permits one lowercase slug retry on the same site. The validated slug determines the credential binding and project identity. Saved credentials never trigger this fallback. Discovery returns the normalized `site`, `workspace` and provider-specific `host` key. A saved-site error returns `site`, `workspace` and a safe `message`.

`ProjectPicker` filters paths and display names locally. An HTTPS repository URL must match the connected origin, installation path and complete discovered repository path. No requests target the pasted URL. Pending selections survive searches and provider switches only while the dialog is open. Confirmation invokes `add_project` for each selected `(host, remote)` pair. Rust resolves the current name by immutable ID before adding membership. Successful additions survive partial failures; only failed rows remain selected for retry. Discovery alone never schedules issue sync.

## Project storage and refresh

The Rust sync module opens one SQLx SQLite pool in the app data directory and runs embedded migrations on first use. Project membership is unique by host and remote ID. The `host` column uses `github.com` for GitHub, the normalized HTTPS site for GitLab and `plane:<site>/<slug>` for Plane. Remote IDs are untagged numbers or UUID strings in IPC and JSON. SQLite integer affinity preserves numeric keys as integers and hyphenated UUIDs as text, so existing rows and fingerprints remain intact. Local project IDs stay numeric. Rust compares the host to the connected site and uses only the destination bound to the credential for network access. Issues and milestones store normalized JSON per stable ID. A separate sync row holds last success, last full refresh and incremental cursor. A missing sync row requires a full fetch. Local cache survives credential removal. There is no database encryption or token column.

TanStack Query schedules typed IPC requests on startup, addition, stale selection, focus and reconnect. The default intervals in useProjects.ts are 60 seconds active and five minutes inactive. The selected project reads SQLite independently of network availability. Successful sync invalidates its snapshot and the project list. A missing or mismatched credential returns `disconnected` and pauses that site. A credential read failure pauses the entire provider. SQLite reads and read-state writes remain available in both cases. Successful connection, credential retry or token replacement invalidates only the matching site's sync queries. Selection keys use remote identity.

GitLab project requests use numeric IDs. Project issues include both states and use `updated_after` for incremental refresh. The adapter fetches project and inherited milestones and resolves issue label names to IDs and colors using the project labels endpoint when needed. SQLite derives milestone counts after merging the issue delta, so group totals reflect only the current project.

Plane refreshes the complete work item list on every sync. It uses `work-items/` and retries the older `issues/` route only on a missing first page. Expanded state, user and label data are resolved from project collections when only IDs are returned. Rust converts HTML descriptions to Markdown with `dom_query`, keeps only canonical work item links in the same workspace and substitutes image alt text before the existing sanitized renderer. A nonempty milestone list takes precedence over cycles. The adapter reads membership for each nonempty group and SQLite derives project counts. On HTTP 429 with a short retry interval or reset time, Middo retries the same page once. Persistent rate limits and incomplete pages abort the refresh.

Rust excludes concurrent sync for the same project and caps network jobs at two. Credential changes wait for active requests. Each run resolves the current repository name by ID, fetches all milestone pages and requests issues in both states. The adapter excludes pull requests and observes GitHub rate-limit headers. After the first full fetch, GitHub and GitLab issue deltas use the previous start time minus two minutes. Manual refresh and daily reconciliation fetch all issues. Each collection is limited to 1,000 pages of 100. Failed requests and malformed pages abort before writing. A single transaction publishes both collections, project name and cursor. Only full issue fetches remove missing issues. Future cache clearing must invalidate sync metadata as well.

## Moving issues between milestones

`cached_project` and `inbox` derive the same workflow from the cached issue in `domain/workflow.rs`. The inbox query removes the description before decoding issue metadata and keeps the personal review reason separate. The optional Plane state group travels in the existing JSON payload. No migration, additional provider request or workflow write is needed. React shares `IssueStatus` across views and filters locally. Only samples simulate label changes in the frontend.

Same-group sorting is independent of remote moves. React retains each project's sort mode as a layout preference. `order_issues` validates the complete permutation of one milestone and state under a SQLite write lock, including rows hidden by filters. Migration 0005 stores stable IDs and positions outside the replaceable cache. Sync drops positions for removed or regrouped issues. No provider access is needed.

React uses dnd-kit for pointer dragging and a shared destination dialog for keyboard and reader actions. Sample moves change session state only. For real projects, confirmation invokes `move_issue` with the saved project ID, stable issue ID, displayed revision and destination. Refresh, removal and moves share a per-project lock. Rust validates the cached assignment and destination, resolves the repository by ID and checks the current provider issue before writing. The remote read and write are separate requests, not an atomic compare-and-swap.

`providers/moves.rs` resolves a GitHub milestone ID to its repository-local number and sends `milestone` (or `null`) via PATCH. GitLab requires an active token with `api` scope and uses the issue `iid` for PUT with `milestone_id` (or `0`). Both paths verify the returned assignment and check it again in a full snapshot before publishing. If the result is uncertain or the follow-up sync fails, keep the previous snapshot and ask the user to refresh. Never enqueue or automatically retry a mutation.

## Issue writes

Remote moves, edits, creation and activity require a GitHub or GitLab connection and numeric IDs. The reader omits those actions for Plane. Local ordering, read state and review accept both numeric and UUID identities.

`edit_issue` uses the project lock and connection checks used for milestone moves. `providers/issues.rs` builds a partial GitHub PATCH or GitLab PUT. GitLab assignees resolve by exact username, and description edits include the provider lock version when supplied. A successful response must identify the same issue. The full refresh verifies all requested fields and publishes actual provider state, even when a field was ignored.

`create_issue` shares the locked repository operation and full refresh. Rust validates the target, translates GitHub milestone numbers and posts once. The reported ID and number must match a refreshed issue before React reveals its actual group.

`save_milestone` compares the displayed milestone fields to both cache and provider before sending a partial update. GitHub uses the current milestone number and UTC dates, GitLab the project milestone ID and calendar dates. Only project-scoped GitLab responses qualify for writes. Both paths require a matching refresh.

## Issue relationships

`issue_relations` reads migration 0008's per-issue relationship list first. After a short dwell, connected readers request a refresh through the shared network semaphore. Rust checks the displayed revision and project membership, then verifies the generation, revision and update timestamp again before replacing the list. A failed lookup leaves the previous list and the project snapshot intact. SQLite resolves ordinary issue summaries without descriptions against current memberships on the same host.

GitLab Tasks may be absent from REST issue lists. The hierarchy query requests task fields alongside child IDs and falls back to IDs on older schemas. Rust validates the exact site, project path and IID, discards the optional `?iid_path=true` suffix and stores same-project task details in the parent's relationship JSON. Older ID-only rows still decode. If the target has no ordinary issue row, the webview opens a read-only task dialog with sanitized Markdown over the existing parent reader.

GitHub issue summaries select fixed parent, sub-issue and dependency routes. Same-repository parent numbers resolve against the merged snapshot. GitLab uses REST issue links and a read-only GraphQL query for the hierarchy widget, checking project and work item IDs on each page. Plane parent UUIDs come from the project snapshot; other relations use the work item endpoint. Provider credentials never follow URLs found in content or relationship metadata.

React resolves inline references within a project or by matching a saved repository path. A bounded session history stores the previous issue, filters, scroll offsets and conversation expansion, not issue bodies. Following a link uses the same milestone reveal and focus path as the Review Inbox.

## Issue activity

`cached_activity` reads migration 0006's per-issue JSON. `refresh_activity` and `post_comment` share the project lock, displayed revision and provider identity checks. Rust combines paginated GitHub issue comments and events or reads GitLab notes, including system notes. It validates timestamps and unique keys, sorts chronologically and replaces the cache only after a complete load. Posting requires the returned comment ID to appear in the refreshed conversation. React renders comments through the reader's sanitized Markdown path and treats system text as plain text.

## Project settings and local checkouts

Migration 0003 initializes sidebar positions from existing IDs. The projects module swaps adjacent positions in a SQLite write transaction. A nullable alias survives provider renames. Removal clears cache rows, sync metadata, alias, name and directory link and sets position to NULL. Retaining the stable identity keeps personal reading history available. Re-adding appends the repository and triggers a full refresh. A generation counter changes at removal, so a refresh or folder selection from an earlier membership cannot repopulate the project.

The platform module opens a native rfd picker and inspects the working tree with git2 on a blocking worker. The GitHub adapter compares fetch URLs with the cached repository name offline. This checks consistency with the last synchronized name. Raw remote URLs stay out of IPC and SQLite. Rust keeps the picked path until confirmation or replacement, accepts only a remote name for that project and validates the checkout again before persisting. directory_links stores one canonical path and remote name per project.

Opening uses a project ID and a fixed action enum. Rust resolves the path from SQLite, rechecks the selected remote and passes arguments directly to the platform launcher. Copy path uses the displayed path and webview clipboard. No shell scripts, Git writes or webview filesystem permissions are needed.

## Local reading state

Migration 0002 adds a revision to each cached issue. Rust backfills existing rows before returning the pool. Only projects with a committed sync record receive an upgrade baseline. The backfill transaction can be retried after interruption. For new projects the first complete fetch seeds read_state and read_baselines in the same transaction as the cache and cursor, even for an empty issue list.

Both personal tables reference projects directly and survive cache replacement. The issue_read_status view compares the last read fingerprint to the cached revision for both list dots and sidebar totals. An explicit unread removes the read record. The set_issue_read command checks project, issue ID and displayed revision under a SQLite write lock. A mismatch rejects the write and the UI reloads local data. No provider request is involved.

## Review Inbox

Migration 0007 separates first-snapshot baselines from explicit reviews. The `review` module seeds upgraded projects with a committed sync row. Every issue upsert stores the current review fingerprint in the sync transaction. The `review_inbox` view joins current issues to active memberships and compares content to the last explicit review or the initial baseline. `inbox` returns summary rows without descriptions. `mark_reviewed` stores the displayed fingerprints locally. React opens a result by project and stable issue ID, clears the search, selects Open for active issues or All for closed ones, expands the actual cached milestone and focuses the issue.

The useReading hook schedules local actions only on deliberate selection. It cancels the timer on selection or revision changes, window blur, hidden documents and explicit actions. Returning focus starts a fresh one-second interval. Read changes invalidate the selected cache and project summaries.

## Planned seams

Keep a modular monolith. Typed commands will call Rust services and return normalized DTOs or actionable errors. Typed events can invalidate affected views while preserving selection and scroll.

Gate future remote writes by capabilities.

For explicit writes check for conflicts, send only changed fields and expose pending, success and error states. Preserve drafts and roll back optimistic failures. No offline write queue.
