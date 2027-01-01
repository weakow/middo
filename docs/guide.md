# Using Middo on desktop

## Which workspace is open?

The release app uses your original projects, cached issues, reading history and credentials. If you used an older development build, open the release app to see that workspace again. Nothing is copied or deleted when switching modes.

**Samples only** means this build cannot connect to providers or open saved projects. A **Dev** suffix next to the platform identifies a separate development workspace; removing a token or project there does not remove it from the release app. See [desktop setup](../CONTRIBUTING.md#desktop-setup) for the launch commands.

## Middo Local

The **Local** suffix identifies a standalone Mac workspace with its own cache. For [Plane](#discover-plane-projects), use a session-only API key. Reconnect after quitting to resume refreshes.

For GitHub and GitLab, open the provider in the sidebar. For GitLab, check the HTTPS site address first. Choose **Use GitHub CLI** or **Use GitLab CLI** to read the existing login for that host, or enter a personal access token as described below and choose **Connect with token**.

CLI connections require `gh` with `auth token --no-refresh` support or `glab` with a personal access token for that host. Middo looks in `/opt/homebrew/bin`, `/usr/local/bin` and `~/.local/bin`. For a GitLab installation path or a custom port, enter a token instead.

After a successful CLI connection, Middo Local remembers the provider, site and numeric account ID, never the token. On restart, cached issues appear immediately while Middo checks the matching CLI login in the background and refreshes saved projects. If you used an older build, choose **Use GitHub CLI** or **Use GitLab CLI** once per provider to enable this.

If reconnection fails, check the network and CLI login, then choose **Retry** above the list. Middo will not switch accounts automatically. To approve a new account, open the provider in the sidebar, choose **Edit connection** and connect again.

**Disconnect** stops automatic reconnection for that provider without changing its CLI login or removing cached issues. Successfully connecting with a pasted token also turns off automatic reconnection. That token lasts only until disconnect or quit. The keyring instructions below apply only to release and live development builds.

## Appearance

Choose **Appearance** near the bottom of the sidebar to follow your system or use **Light** or **Dark**. Middo remembers your choice on this device. The gray highlight marks the selected project or issue. A blue outline shows keyboard focus, and a blue dot marks an unread issue.

## Discover GitHub repositories

1. Create a [fine-grained PAT](https://github.com/settings/personal-access-tokens/new) with an expiration date. Select a resource owner and the repositories to browse. Grant **Issues — Read-only** and **Metadata — Read-only** for reading and local review. A metadata-only token supports discovery but may fail to sync. To publish issues, milestone changes or comments, change **Issues** to **Read and write**.
2. Open GitHub in the desktop sidebar and paste the PAT into the password field. Connect verifies the account and loads accessible repository metadata before saving the credential.
3. Search by owner or name. If a repository is missing, check the selected owner, repository access and any organization approval requirements. Reopen GitHub or choose Refresh to fetch again.
4. Check the repositories you want, then confirm the selection as described below.
5. Use the refresh icon above search for a full refresh. Middo also checks for updates automatically while running. A failed refresh leaves the last complete snapshot available.

One GitHub.com account is supported. Replace token changes the saved credential after validation. Disconnect removes it locally. Revoke it separately in GitHub settings if needed. Disconnecting or changing accounts leaves cached projects readable on this device. Disconnect pauses scheduled refreshes until you reconnect. The SQLite file contains private repository content in plaintext, so use a trusted OS account. It lives in the application data directory (on macOS, `~/Library/Application Support/app.middo.desktop/middo.sqlite3`).

## Discover GitLab projects

1. Open **GitLab** in the desktop sidebar. In **GitLab site URL**, keep `https://gitlab.com` or enter your organization’s GitLab base URL. Include any custom port and installation path, for example `https://git.example.com:8443/tools/gitlab`. Leave off project paths and `/api/v4`.
2. On that same site, open your avatar → **Edit profile → Access → Personal access tokens**. Choose **Legacy token** if prompted. Set an expiration date and select [`read_api`](https://docs.gitlab.com/security/tokens/access_token_scopes/) for reading and local review. Use the broader `api` scope only if you want to publish issues, milestone changes or comments.
3. Check the site address before pasting the personal access token and pressing **Enter**. Middo verifies the token, account and project list before saving the address and token together in the OS keyring.
4. Check the site and username and search by display name or path, including nested namespaces such as `studio/mobile`. The list includes projects you’re a member of, not every public project on the site. Choose **Refresh** to reload it.

Choose **Edit connection** to change sites or renew a token. Changing the URL clears the token field. Enter a token from the new site and choose **Save connection**. A failed validation leaves the previous site and token in place. **Disconnect** removes only the local GitLab connection. To revoke the token, use [GitLab’s token settings](https://docs.gitlab.com/user/profile/personal_access_tokens/) on the issuing site.

Middo requires HTTPS with a certificate trusted by your system. It does not follow redirects. If the site is unreachable, check the final HTTPS address, your company network or VPN, and the certificate. The site must support the GitLab v4 API, including `personal_access_tokens/self`.

One GitLab site and account can stay connected alongside GitHub. Changing sites pauses refresh for the previous site. Its saved projects and cached issues remain available. Reconnect to the original site to resume.

## Discover Plane projects

1. Open **Plane** in the desktop sidebar. For Plane Cloud, keep `https://app.plane.so`. Middo sends API requests to `https://api.plane.so`. For self-hosted Plane, enter the installation URL, for example `https://work.example.org:8443/plane`. Leave off the workspace and `/api/v1`.
2. Copy the **Workspace slug** from the URL. For `https://app.plane.so/trails/projects/`, enter `trails`. Use the spelling from the URL even if the workspace name looks different. When connecting with a new token, Middo tries the exact slug first. If Plane denies access or cannot find that workspace, Middo tries the lowercase spelling once on the same site. Check the resolved workspace above the project list.
3. On the same site, go to **Profile Settings → Personal Access Tokens** and create a [personal access token](https://developers.plane.so/api-reference/introduction). Check the destination and paste the token. Choose **Connect** or, in Middo Local, **Connect with token**. Middo checks your identity and loads the workspace project list before replacing a connection.
4. Search by name or identifier, select projects and confirm **Add**. Use `/` to search a project by title, description, label, identifier (`MAP-42`) or exact number (`#42`). Use the arrow keys to read adjacent items. **Closed** includes completed and cancelled work. The reader shows the original state name and assignees.

Use a system-trusted HTTPS certificate. A Plane instance on this computer can also use HTTP with `localhost`, `127.0.0.1` or `[::1]`, including a custom port. For a separate machine on your network, use HTTPS. The server must expose the Plane v1 API at the entered address without redirects.

Middo reads the project's work item list and groups items by milestone. If the project has no milestones or the edition lacks the milestone endpoint, Middo uses cycles when enabled. Items outside the active grouping appear under **Ungrouped**. Rich text is converted to Markdown. Work item references can open in Middo. External links and images stay inert. Middo does not request separate archives, comments or attachments.

Plane access is read-only. Personal order, read status and [Review Inbox](#review-inbox) work offline. Create, edit, move and comment in Plane itself. Each refresh loads the complete project. If a refresh fails, the previous snapshot stays available.

If you can sign in but cannot list projects, check that the key was created on the same site and belongs to a workspace member. Copy the slug from the browser address bar. If the server redirects to a login page, ask the administrator to check that the reverse proxy exposes `/api/v1/` and forwards the `X-API-Key` header.

One Plane workspace can sync at a time alongside GitHub and GitLab. **Edit connection** lets you replace the site, workspace or token. Changing either destination field clears the token input. Previously added projects stay readable offline. Reconnect to their original site and workspace to resume sync. **Disconnect** removes the saved Plane credential from this device. Revoke the token separately in Plane.

## Credential prompts

Release and live development builds save tokens only in the OS credential store. The first time it needs a saved connection after launch, your system may ask for permission. Middo reuses that token in memory for all projects on the same connection until you replace it, disconnect or quit. If you edit or remove a credential outside Middo, quit and reopen the app to pick up the change.

If you decline or the credential store is unavailable, Middo pauses sync for that provider. You can still read cached issues. Choose **Retry** above the issue list or in the connection dialog when you’re ready to grant access. You do not need to paste the token again.

On macOS, a new signing identity can cause Keychain to ask again, including the first time you switch from an ad hoc build to a signed one. Only grant access if you recognize the build and expected the request. The login keychain password belongs in the system dialog, never in Middo's token field.

## Add projects

After connecting, the project picker opens with nothing selected. You can also use **+ Add project** in the sidebar and choose **GitHub**, **GitLab** or **Plane**. The available list is not your workspace.

1. Search by name, owner, group or project path, or for GitHub and GitLab paste the full HTTPS repository URL, optionally ending in `.git`. The URL must match a discovered repository on the connected site. Check a row or press **Enter** in search to toggle the first available result. Use **↓** to enter the list, **↑** and **↓** to move, and **Space** to toggle.
2. Selections survive changes to the search and provider. **Selected** shows your pending choices for the current site. **Added** lists already saved projects from the results. These cannot be added twice.
3. Check the total, then click **Add 2 projects** (the label reflects the count) or press **Cmd+Enter** / **Ctrl+Enter**. **Esc** clears the search first, then closes the picker. **Cancel** discards pending selections without disconnecting. If only some additions succeed, the others stay selected for retry.

Middo opens the first successfully added project and syncs only saved projects. The first sync fetches open and closed issues or work items and their groups. Middo excludes pull and merge requests. Manual refresh runs a full sync. Failed refreshes leave the previous complete cache available. The cache is local and unencrypted, including private issue content.

## Organize projects

All providers share one sidebar. Samples appear only when the workspace has no saved projects. Adding the first project hides all samples, even when offline or disconnected. Removing the last project brings them back.

Short names expand to paths when needed to distinguish projects. Hover for the full path. Use **…** beside a saved project to open Project settings. Save a local display name or clear it to use the repository name. Move up and Move down change the sidebar order. The selected issue stays open.

**Remove project** requires confirmation. Middo drops the cached issues, relationships, activity, milestones, sync progress, display name and directory link. It keeps the project identity, read and review history and milestone expansion preferences so you can add it again. Removal leaves the remote project, local files and account connection untouched.

### Optional local checkout (GitHub only)

Choose **Choose folder…** and select an existing Git working tree root. If several remotes exist, select one matching the project and confirm **Link folder**. Middo recognizes standard GitHub.com HTTPS and SSH fetch URLs, including `git@github.com:owner/repo.git`. Custom SSH host aliases and bare repositories are unsupported. Matching uses the last known owner and repository name. After a rename, refresh Middo and check the checkout's remote.

Use the linked project's settings to reveal the folder, open a terminal or VS Code, copy the path, replace the folder or unlink it. Missing or changed checkouts can be relinked without affecting issue browsing. The local path and remote name are device-specific. Middo never writes to the checkout.

The macOS shortcuts use Finder, Terminal and Visual Studio Code. Windows targets Explorer, Windows Terminal and Code.exe. Linux targets xdg-open, x-terminal-emulator and code. Install the relevant apps and ensure the command-line launchers are available.

## Reading issues

Each project starts with **Open**, including work in progress and in review. Milestones without matching issues are hidden. Choose **All** to include closed issues and empty milestones, or **Closed** to browse closed issues only. Search respects the current filter.

Within each milestone, including **No Milestone**, open issues precede closed ones. **Sort issues** switches between **Manual** (default), **Updated**, **Created** and **Number**. Automatic modes show newest or highest first. Ties use the higher issue number. Read status does not affect the order.

Manual starts in update order. Drag onto the upper or lower half of a row in the same group and state, or focus a row and press **Option/Alt + ↑/↓**. The line shows where it will land. Saved projects remember positions locally, even offline or after switching sort modes. New arrivals follow ranked rows. Sample positions last for the session.

The first complete sync starts with existing issues read. Upgraded projects use the last successfully cached snapshot as their baseline. New issues and changed revisions show a dot and contribute to the sidebar count, even when closed.

Select an issue by clicking or using the arrow keys and keep it visible in the focused window for one second to mark it read. Automatic previews and refreshes leave it alone. Use **Mark as read** or **Mark as unread** in the reader toolbar for immediate control. Both work offline and affect only this local workspace. Marking an issue unread keeps it unread until the next deliberate visit or manual action.

### Workflow stages

The icon and text beside an issue show the same stage as the reader and Review Inbox. Hover over the stage to see the underlying open or closed state and any label used to identify the stage.

- **GitHub and GitLab:** On open issues, labels such as `In Progress`, `WIP`, `status::in review`, `Ready for review` or `状态:进行中` indicate work in progress or in review. If the labels disagree or none match, Middo shows **Open** or **Reopened**. The reader still lists the original labels.
- **Closed issues:** The provider state takes precedence over labels. GitHub can distinguish **Completed**, **Not planned** and **Duplicate**. Without a recognized reason, Middo shows **Closed**.
- **Plane:** Middo shows the project's own state name, including custom names. Completed and cancelled work both count as closed.

Search by stage name or choose a stage in the filter menu. **Open** and **Closed** always include all stages in that state. A Plane stage with the same name has a separate option such as **Stage: Open**. The milestone count and percentage include all issues in the group, even during search or filtering. **2/5 closed** means two issues are closed, not necessarily completed.

Stages work offline from the last successful sync. **In Review** describes the work, not your personal review. Marking something read or reviewed never changes its stage.

### Sub-issues and related work

Look above the description for **Parent issue**, **Sub-issues** and related work. Each row shows the issue number or identifier, title and stage. The child count includes closed issues even when the list is filtered. Select a row or focus it and press **Enter** to open it. Collapse a group by selecting its heading.

Descriptions and comments recognize references such as `#243`, `owner/repo#91`, `group/team/project#7` and canonical issue links to saved projects. Plane also recognizes local identifiers such as `MAP-42`. Use the back arrow, **Cmd+[** or **Ctrl+[** to return to the previous issue, search and filter. Following a reference never opens a browser or changes the provider.

Relationship data depends on your access and provider version. GitHub supplies sub-issues and dependencies. GitLab supplies issue links and, where supported, work item hierarchy. Plane supplies parents and work item relations. Open the issue while connected to load its relationships. Previously loaded relationships remain available offline. If an item is missing from the cache, add and sync its project. Middo shows a missing count instead of guessing a title or closed state.

Some GitLab sites omit **Tasks** from the project issue list. Open the parent while connected once to cache its same-project tasks. Select a task under **Sub-issues** to read its description, labels and assignees in a read-only window. Follow a sibling task reference, use the back arrow to retrace your steps or press **Esc** to return to the parent. These previews do not add issues to the list, unread counts or Review Inbox.

## Review Inbox

Open **Review Inbox** in the sidebar to see items across saved projects, most recently updated first. Search by project, number, Plane identifier, title, stage or review reason. Use the arrow keys and Enter to open an issue, or Escape to go back. Middo switches projects, clears the list search and expands the destination. Inbox results and issue links use **Open** for active issues and **All** for closed ones.

The first complete sync (or the last cached snapshot on upgrade) establishes a starting point. **New** means first seen afterward. **Changed** and **Changed since review** track title, description, open/closed state and state reason. Comments, labels and assignments do not trigger review.

Reading does not clear an item. **Mark reviewed** records the displayed content on this device and removes it from the inbox if it is current. It does not mark the issue read, close it or send anything. Both actions work offline. Sample reviews last only for this session.

## Comments and activity

Expand **Comments and activity** below an issue for GitHub comments and events or GitLab comments and system notes. Use **Refresh activity** for a fresh copy. Loaded discussions remain in the unencrypted project cache, separate from read status. Internal and confidential GitLab notes are excluded.

Choose **Add comment** or **Reply**. A reply is an editable Markdown quote in a new issue comment, not a nested thread. Check the project and issue number, then choose **Post comment**. GitLab lines starting with `/` are blocked to avoid quick actions. If delivery is uncertain, copy the draft and check activity before posting again. There is no offline send queue.

## Manage milestones

Use **Manage milestones** above the list. Keep **New milestone** selected or choose an existing one. Enter a title, optional description and due date. For an existing milestone, check or clear **Closed**, then confirm with **Close milestone** or **Reopen milestone**. Neither action changes issue state. GitLab group milestones are visible but not editable here. Use a project account with milestone management rights. Changes to saved projects require a live connection and write access.

## Move an issue

Drag an issue onto another group in the same project. Empty and collapsed milestones accept drops, including groups hidden by a search or filter. **No Milestone** removes the assignment. Press **Esc** to stop dragging. Alternatively, focus an issue and press **M**, or click its milestone in the reader, then choose a destination.

For a saved project, check the repository, issue and destination, then choose **Move issue** to update GitHub or GitLab. **Cancel** leaves the issue unchanged. Your account and token must allow the change. Sample moves stay in memory and never contact a provider.

After a successful move, Middo expands the destination and focuses the issue in its normal sort order. A cross-group drop does not set a manual position. If the issue changed, refresh before retrying. If Middo cannot confirm the result or reports that the provider accepted the change but refresh failed, refresh and check the assignment first. Middo keeps the previous complete snapshot and never queues offline edits.

## Create an issue

Choose **+** above the issue list, enter a title and optionally add Markdown, labels, assignees and a milestone. Check the target before choosing **Create issue**. Middo clears the search, selects **Open** and focuses the new row. If the result is uncertain, copy your draft, cancel and refresh before starting another issue. Nothing is queued offline. Samples are session-only.

## Edit an issue

Choose the pencil beside the issue number. Edit the title, Markdown description, labels or assignees. Use one label or username per line. Clearing a list removes those assignments. Check the repository and choose **Save changes** to submit; **Cancel** or **Esc** discards the draft. Sample edits last only until quit. Saved projects require the same write access as milestone moves. If the provider reports a conflict or partial result, copy the draft before closing, refresh and check which fields changed.
