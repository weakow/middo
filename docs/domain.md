# Domain contract

Rust normalizes provider issues and milestones. SQLite separates project membership, cache rows and sync metadata. Read and review state are local to each project and stable issue ID.

- A workspace belongs to one launch profile. The sample build has no persistent project or credential access. Local, live development and release have independent project databases. Only live development and release use Middo keyring services, one per profile. There is no import, lookup fallback or shared read history between profiles.
- In a persistent workspace, display samples only after confirming there are no saved projects. Membership, not account connection, network availability or issue count, determines whether samples are visible.
- Middo Local accepts a session-only API key for Plane. For GitHub and GitLab it may restore an explicit CLI connection only for its original provider, canonical site and stable account ID. Never infer a connection from project membership. Do not persist CLI or manually entered secrets. Disconnect or successful replacement with a manual token removes the stored CLI binding without changing CLI configuration or cached projects.
- A connection identifies provider, host, account, credential reference and capabilities. Only the device keyring persists the secret. Rust shares a credential in memory for the lifetime of the connection or process, whichever ends first. A failed credential read pauses that provider until explicit retry, reconnection or restart. One connection each for GitHub.com, GitLab and Plane can coexist. The GitLab connection binds its token to the complete HTTPS site URL, including port and installation path. Plane binds its token to a site and workspace slug. Changing the site or workspace requires a new token. All providers support discovery, explicit project addition and sync. Only GitHub supports linking a checkout.
- Discovering a repository never creates membership. Each confirmed selection is independently validated and added. A disconnected project keeps its cache and local reading state; sync requires a matching site. GitLab uses the global issue `id` within the project for storage and the project-local `iid` for display and search. Inherited milestone counts reflect issues in this project only.
- Identify projects by provider, host and immutable remote ID across renames. A personal project points to one repository or Plane project and adds order and preferences. A local alias can override the displayed name without changing repository identity. An optional directory link associates the project with a canonical path and Git remote name on this device. Removing membership preserves identity and personal reading history for re-addition.
- Plane project, work item, label and group identities use UUIDs. The workspace slug is part of the host identity. The project identifier and work item sequence number form a display key such as `MAP-42`. Completed and cancelled states are closed. The state name is the reason. A milestone or, in its absence at project level, a cycle occupies the grouping slot. Each work item appears once. Plane supports local ordering, read history and review. Provider writes, activity and checkout links are unavailable.
- Cache remote issues by stable identity. Retain display number, title, body, execution state and reason, milestone, labels, assignees, author, timestamps and URL. Exclude pull requests. Labels retain provider identity, name and color. Milestones carry identity, title, description, state, due date and completion counts. No Milestone represents a missing association.
- Device SyncState tracks progress, freshness, baseline completion and incremental cursors. Clearing cache must preserve projects and personal ReadState and ReviewState.

## Issue relationships

A relationship belongs to one source project and stable issue ID. It records a kind (`parent`, `child`, `blocks`, `blocked_by`, `related` or `duplicate`) and a target ID on the same provider site or Plane workspace. Resolve targets against active project snapshots, never by matching a bare issue number across repositories. Exclude self-references and duplicate edges. An ambiguous or unresolved target contributes to the group size but has no navigable summary. Only show a closed fraction if every child resolves.

A child edge may also contain a read-only GitLab Task from the same project when the hierarchy identifies its canonical project path and number. Prefer an ordinary issue matching the stable ID when available. Task previews belong to the parent lookup only and never create standalone issues, review entries, ordering positions or read history.

The project snapshot may contain a parent ID. A separate lookup distinguishes unknown relationships from a verified empty list. Neither hierarchy metadata nor relationship changes enter read or review revisions. Removing the source issue or its project clears the lookup. Removing a target project makes its issues unavailable to other projects.

## Issue activity

An activity snapshot belongs to one project and stable issue ID. Each entry has a kind, provider key, timestamp, author and text. System entries are not reply targets. Comments and events are independent of content revisions and review. Keep the previous complete conversation on partial fetches. Removing an issue or project clears its cached activity.

## Milestone assignment

Milestone management covers project-owned milestones only. Preserve identity and assignments on renames. Due dates use calendar days; compare GitHub days in UTC. Closed milestones may be reopened. Never infer issue state from milestone state or mutate inherited GitLab milestones.

A move identifies one saved project, a stable issue ID, the displayed read revision and either a different milestone ID from that project or an explicit unassignment. A move never transfers an issue between repositories or sets a row position. Within a group, open always precedes closed. Manual positions are personal, scoped to project, milestone and state, and never affect reading revisions. Unranked rows follow ranked rows in descending update and issue number order.

Require confirmation before a provider write. Reject stale revisions, missing targets, mismatched site credentials and unchanged assignments. Check the current remote issue against its cached identity, milestone and update timestamp before sending only the milestone change. A successful refresh publishes a new complete snapshot with the normal revision rules; it does not overwrite personal read history.

## Revisions

Creation requires a nonblank single-line title and a saved project or a sample session. Optional milestone IDs must belong to the target catalog. The provider assigns identity; missing optional assignments are a partial success, not a reason to post again.

Issue edits are bound to the project, stable issue ID and displayed revision. Compare title, body, label names and assignee usernames against the original; only changed fields are writable. Revalidate the provider issue identity, update timestamp and assignment before submitting. Failed writes never enter an offline queue.

Execution is open or closed. Reading compares the last read revision to current content. Review is absent, current or changed since review.

Workflow is a display projection of execution, not a separate editable state. It carries a kind (`open`, `progress`, `review`, `completed`, `cancelled` or `closed`), a display name and an optional source label. Plane retains its state name and optional state group. Older snapshots without the group still display the name. For GitHub and GitLab, only unambiguous, whole-label matches refine open issues. Scope prefixes such as `status::` are allowed. Closure reasons take precedence over labels. Filtering by stage never changes the open/closed partition used for ordering or counts.

Neither workflow nor the optional Plane group enters the reading or review fingerprints. A label change can still affect reading without triggering a new review.

Rust hashes a fixed JSON tuple with SHA-256 and prefixes the result with `read:v1:`. In order, the fields are title, body, closed flag, state reason, milestone ID, sorted label ID/name pairs and sorted lowercased assignee logins or Plane display names. The current GitHub adapter stores logins, so an account rename may appear as an assignment change. Label colors, timestamps, reactions and collection order have no effect. The `review:v1:` fingerprint uses the same encoding for just the title, body, closed flag and state reason.

Only a successful complete baseline marks historical issues read. Leave them unreviewed. New issues and read-relevant changes are unread. Allow explicit read/unread and delayed read on dwell so quick traversal has no side effects. Explicit review records both displayed fingerprints even if a newer revision arrived. It does not change the read flag or replace a newer current review.

The cross-project inbox derives from post-baseline arrivals, unreviewed content changes and changed reviews. Exclude untouched history. Reading alone never clears an entry. Reviewing current content clears it without accepting code or closing the issue. Upgrades baseline the last complete cache. Removing membership hides rows but keeps review history for re-addition.
