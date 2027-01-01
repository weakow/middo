# Roadmap

**Initialization complete.** The desktop sample includes project switching, milestone grouping, issue selection, search, state filtering, keyboard navigation, resizable panes, appearance controls, a sanitized Markdown reader and a native metadata command.

**Local launch.** `pnpm dev` opens the desktop sample by default. `pnpm build:mac:sample` builds a standalone sample app for Finder. The browser preview remains available through `pnpm dev:web`.

**Standalone Mac workspace.** `pnpm build:mac:local` builds Middo Local with its own offline cache. Explicit CLI connections reconnect on launch after a site and account check. Manually entered tokens remain session-only. Users can filter discovered projects by repository URL. Samples disappear on first add and return on last removal.

**Phase 1 in progress.** GitHub.com PAT setup, OS credential storage, account validation and searchable repository discovery are implemented for one connection. Users can add discovered repositories as durable projects. SQLite caches issues and milestones with manual and scheduled refresh. Local revision-aware read state includes initial baselines, delayed reading, explicit controls and per-project unread totals.

Project settings support local display names, persistent ordering and confirmed removal. GitHub projects also support optional checkout links with remote selection and desktop actions.

**GitLab and project selection.** A separate PAT connection supports GitLab.com or one self-managed HTTPS site. GitHub and GitLab share the searchable multi-select picker. Only confirmed projects appear in the shared sidebar and sync issues and milestones. Both support offline reading and revision-aware unread counts.

**Plane.** Plane Cloud and self-hosted Plane support one workspace connection, project selection, work item search, milestone or cycle grouping and offline reading. Ordering, read status and review are local. See the [Plane checks](phase-1-validation.md#plane) for live and simulated coverage.

**Credential access.** Projects share one in-memory credential per provider during an app session. A failed read pauses that provider until the user retries. A macOS desktop smoke test with simulated keyring and GitLab responses verified that two projects share the initial read, denial stops further reads and explicit retry restores sync.

**Development isolation.** Desktop development defaults to samples. Explicit live development has separate credentials and storage. macOS smoke checks verified sample navigation without an open project database, a separate empty live development database, and refusal to launch the signed workflow without an identity. The signing commands have automated coverage with simulated identities. Signing with actual Apple certificates and checking Keychain authorization across rebuilds still require validation.

**Phase 1 validation.** [macOS live-account checks](phase-1-validation.md) covered GitHub and self-managed GitLab discovery, synchronization, manual refresh, cached reading after restart and reconnection. GitHub checks also covered project management and local checkout actions. Remaining checks include keyring restoration with a GitHub fine-grained PAT and a self-managed GitLab PAT, and native validation on Windows and Linux.

**Milestone moves.** Drag an issue to another group in the same repository or use **M**. Saved projects require confirmation before updating GitHub or GitLab. macOS sample checks covered dragging into a collapsed group and keyboard cancellation. Automated tests cover provider requests and conflict handling. Live provider writes still need validation.

**Personal ordering.** Drag within a group or use Option/Alt and arrow keys to set local priority. Updated, Created and Number modes keep manual positions intact.

**Issue editing.** The reader supports explicit edits to title, Markdown, labels and assignees. Provider writes have synthetic coverage; live editing remains unverified.

**Issue creation.** New issues open after reconciliation, including in empty projects. Both provider adapters have synthetic tests. Live creation remains unverified.

**Milestone management.** Create, edit, close and reopen project milestones. Inherited GitLab milestones remain read-only. Provider writes have synthetic coverage only.

**Comments and activity.** Read cached timelines and post comments or quoted replies. Provider behavior has synthetic coverage; live posting remains unverified.

**Review Inbox.** Local revision-aware review and cross-project navigation work from the cache. Synthetic tests cover same-number issues across providers, baseline upgrades and changes during review.

**Workflow stages.** Projects default to **Open**, including work in progress and in review. The list, reader and Review Inbox show provider states, closure reasons and unambiguous workflow labels. Stage search and filters leave milestone closed counts and personal reviews independent. Synthetic tests cover all three providers and older offline snapshots. A packaged macOS sample check covered light and dark appearances, narrow panes and keyboard navigation from the inbox. No live provider writes were used.

**Issue relationships.** The reader shows parent and child issues, closed counts and provider relationships. Descriptions, comments and system notes can link to saved issues. Synthetic tests cover provider normalization, stale updates, offline links and navigation. A packaged macOS sample check covered opening a closed child, inline and cross-project links, and returning by button and keyboard. A read-only macOS check on self-managed GitLab verified five same-project tasks missing from the REST issue list, opening each task and returning to the parent. Live GitHub dependencies and Plane relations remain unverified.

**macOS sample validation.** Packaged desktop sessions covered keyboard reordering, editing and creating issues, creating a milestone without losing issue selection, quoting a comment and returning to it, and opening and reviewing a result in another project. The inbox count changed independently of the unread count. No provider writes were used for these checks.

**Local upgrade validation.** The rebuilt Mac workspace reopened with two saved projects, cached issues, no sample projects and the new controls visible. The frontend suite passed 61 tests. Rust passed 40 tests in both default and local-workspace configurations, with the optional OS keyring round trip skipped. This checks local behavior, not live write permissions or provider acceptance.

**Phase 2 remaining.** Copy issue context as Markdown.

**Later.** Consider starred project discovery, sidebar groups and pinning, more authentication methods, threaded discussions, pull and merge requests, diffs, mobile and optional personal data sync.
