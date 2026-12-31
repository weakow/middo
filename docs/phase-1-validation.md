# Phase 1 validation · macOS

The isolated desktop build used the existing GitHub CLI account in memory, a separate SQLite database and read-only GitHub requests. The normal app retains PAT authentication and OS credential storage. Account names, credentials and repository payloads are excluded from these notes.

## Live checks

- Compared three GitHub response pages with Middo. Of 245 entries, 110 were issues (11 open, 99 closed) and 135 were pull requests. The reader showed the expected issue counts and all four milestones.
- Checked manual full refresh and automatic incremental refresh. Verified native keyboard navigation, Markdown with CJK text, filtering, manual unread and delayed read behavior.
- Added a second, empty repository, switched projects, saved a display name, changed order and removed the temporary project. The active reader fell back to the populated project.
- Used the macOS picker to link a matching checkout. Checked path copying, requested Finder, Terminal and VS Code launches, and verified link persistence and unlinking. Launch checks cover command dispatch, not interaction inside external apps.
- Disconnected, attempted refresh and restarted without credentials. Verified the cached issues, unread marker, local name and directory link survived. Marking read worked offline.
- Verified macOS Keychain create, retrieve and delete independently using a disposable test entry.

## Middo Local · macOS 27.0.1 on Apple silicon

- Opened the standalone bundle without a development server. Navigated samples by keyboard, explicitly used each provider's CLI login and filtered by HTTPS URL. Added one GitHub repository and one private project in a nested group on self-managed GitLab.
- Verified the sample section disappeared on first add. Switched projects, checked issue and milestone counts against the cache and manually refreshed both providers.
- Before CLI restoration was added, both projects opened from cache after relaunch with no samples and required manual reconnection. Last-project removal and lookup failures are covered by automated interaction tests.
- Upgraded that workspace and confirmed no CLI login was inferred from the saved projects. Connected each provider once via its CLI, quit the process and reopened the standalone bundle. Both projects had fresh sync timestamps without manual reconnection. GitLab exposed drag controls and **M** opened the milestone picker. **Esc** dismissed it without submitting a change. The connection table held only `provider`, `host` and `account_id`.

## Plane

- A read-only API check against one live self-hosted instance verified workspace discovery and retrieval of work items and groups in two projects. The mixed-case workspace name returned HTTP 403. The lowercase slug from the workspace URL succeeded.
- An isolated macOS desktop build with a simulated credential store and a local fixture server covered keyboard navigation, project selection, rich text, cycle grouping, refresh, disconnect and unread persistence across restart. Reopening the connection used the resolved slug.
- These checks covered the initial reader. Automated tests cover the integration with Middo Local and Review Inbox. A live Plane Cloud account, real Plane key restoration and native Windows and Linux behavior still need verification.

## Regression checks

1. Search for `#3` in a repository with other issues mentioning that number. Previously the reader opened issue 16 among 12 results. After the fix only issue 3 appears. Searching a phrase that includes a reference still finds mentions.
2. Disconnect while a populated project is open. The workspace must indicate disconnection immediately, keep its cache readable and stop scheduling refreshes. Reconnect to resume refreshes. Automated interaction tests cover both transitions. The disconnected state was also checked on native restart.

## Remaining checks

Use a dedicated fine-grained PAT in the regular app to verify token entry, permission boundaries, replacement and credential restoration across restart. The live account used an existing CLI session with broader scopes. Test network loss and remote revisions on a controlled repository. Failed transactions, changed revisions and stale read actions were tested with fixtures without editing GitHub. Repeat native checks on Windows and Linux.
