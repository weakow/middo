import type { InboxRow, Issue, Project, Workflow } from "../lib/projects";

// The browser preview has no native cache. Simulate workflow labels for sample edits.
export function sampleWorkflow(labels: string[]): Workflow | undefined {
  let result: Workflow | undefined;
  for (const label of labels) {
    const value = label
      .trim()
      .replace(/^(status|workflow|state|状态)\s*::?\s*/i, "")
      .replace(/[-_]/g, " ")
      .toLowerCase();
    const stage = ["in progress", "wip", "进行中", "开发中"].includes(value)
      ? ({ kind: "progress", name: "In Progress" } as const)
      : [
            "in review",
            "ready for review",
            "待审核",
            "审核中",
            "待审查",
          ].includes(value)
        ? ({ kind: "review", name: "In Review" } as const)
        : undefined;
    if (!stage) continue;
    if (result && result.kind !== stage.kind) return;
    result ??= { ...stage, label };
  }
  return result;
}

export function sampleRevision(issue: Issue) {
  return JSON.stringify([issue.title, issue.body, issue.closed]);
}

export function sampleInbox(
  samples: Project[],
  reviewed: Record<string, string>,
) {
  const rows: InboxRow[] = [];
  for (const project of samples) {
    const original = projects.find((p) => p.repo === project.repo);
    for (const i of project.issues) {
      const first = original?.issues.find((row) => row.number === i.number);
      const last = reviewed[project.repo + "/" + i.number];
      const baseline =
        first && !first.unread ? sampleRevision(first) : undefined;
      if (sampleRevision(i) === (last ?? baseline)) continue;
      rows.push({
        project: project.repo,
        issue: i.number,
        number: i.number,
        title: i.title,
        updated: i.updated,
        closed: i.closed,
        workflow: i.workflow,
        reason: last ? "Changed since review" : baseline ? "Changed" : "New",
      });
    }
  }
  return rows.sort(
    (a, b) => b.updated.localeCompare(a.updated) || b.number - a.number,
  );
}
function ticket(
  number: number,
  title: string,
  label: string | string[],
  day: number,
  body: string,
  milestone?: string,
  closed: boolean | "completed" | "not_planned" = false,
  unread = false,
  parent_id?: number,
): Issue {
  const labels = Array.isArray(label) ? label : [label];
  return {
    number,
    parent_id,
    title,
    labels: labels.map((name) => ({ name })),
    body,
    milestone,
    closed: !!closed,
    workflow:
      closed === "completed"
        ? { kind: "completed", name: "Completed" }
        : closed === "not_planned"
          ? { kind: "cancelled", name: "Not planned" }
          : closed
            ? undefined
            : sampleWorkflow(labels),
    unread,
    updated: "2026-06-" + String(day).padStart(2, "0"),
    created: new Date(Date.UTC(2026, 4, 1, number)).toISOString(),
    author: ["Maya Chen", "Eli Brooks", "Ana Costa"][number % 3],
  };
}
const sync = "v1.4 · Offline mode",
  polish = "v1.5 · Editor polish",
  shipped = "v1.3 · Sharing";
export const projects: Project[] = [
  {
    name: "Atlas",
    repo: "northstar/atlas",
    milestones: [
      { name: sync },
      { name: polish },
      { name: shipped, closed: true },
    ],
    issues: [
      ticket(
        248,
        "Resume uploads after a network interruption",
        "Enhancement",
        18,
        `When a connection drops halfway through a large upload, the desktop client starts over from the first byte. On slower connections this can cost several minutes and sometimes creates a duplicate attachment.

See also #243 and [alert routing](https://github.com/northstar/beacon/issues/91).

## Expected behavior

Keep the upload session alive across short disconnects. Once the device is back online, ask the server for the **last confirmed offset** and continue from there.

> The server owns the offset. A local progress indicator may include bytes that never reached storage.

## Recovery rules

| Server response | Client action |
| --- | --- |
| Session active | Resume at the confirmed offset |
| Session expired | Request a fresh session |
| File changed | Ask the user to restart |

## Implementation notes

Reuse the session identifier stored with the draft. The existing \`UploadClient\` already supports ranged writes.

~~~ts
const offset = await client.offset(session.id)
await client.append(session.id, file.slice(offset))
~~~

## Acceptance criteria

- [x] Persist the upload session alongside the draft
- [ ] Resume after switching between Wi-Fi networks
- [ ] Cover expired sessions in the integration suite
- [ ] Verify that only one attachment appears after retrying`,
        sync,
      ),
      ticket(
        246,
        "Show pending changes while offline",
        ["Design", "In Progress"],
        17,
        "Display a small cloud icon beside unsent documents.\n\n## States\n\n- Waiting for connection\n- Sending changes\n- Retry required",
        sync,
        false,
        true,
        248,
      ),
      ticket(
        243,
        "Draft disappears on window restore",
        ["Bug", "status::in review"],
        16,
        "## Reproduction\n\n1. Disconnect the network.\n2. Create a draft and close the window.\n3. Reopen Atlas.\n\nThe draft appears only after a second launch.",
        sync,
        false,
        true,
      ),
      ticket(
        239,
        "Cache recent documents locally",
        "Infrastructure",
        14,
        "Keep the last 20 documents available offline. Clear cached files on sign-out.",
        sync,
        "completed",
        false,
        248,
      ),
      ticket(
        237,
        "Retry failed attachment downloads",
        "Bug",
        12,
        "Retry transient network failures twice before offering a manual retry.",
        sync,
        "not_planned",
      ),
      ticket(
        251,
        "Keyboard shortcuts for block actions",
        "Enhancement",
        18,
        "Add keyboard access to the block menu.\n\n- [ ] Open with Shift + Enter\n- [ ] Return focus on Escape",
        polish,
        false,
        true,
      ),
      ticket(
        241,
        "Align nested list markers",
        "Design",
        15,
        "Second-level bullets sit below the baseline in compact mode. Check both system font sizes.",
        polish,
      ),
      ticket(
        232,
        "Keep selection when toggling preview",
        "Bug",
        11,
        "Save the anchor and focus offsets before rendering the preview.",
        polish,
        true,
      ),
      ticket(
        252,
        "Document workspace export format",
        "Docs",
        18,
        "Describe the manifest keys and include a sample archive tree.",
      ),
      ticket(
        227,
        "Expire shared links automatically",
        "Enhancement",
        9,
        "Allow the owner to set a seven-day expiration when sharing a document.",
        shipped,
        true,
      ),
    ],
  },
  {
    name: "Beacon",
    repo: "northstar/beacon",
    milestones: [{ name: "Alert routing" }, { name: "Event archive" }],
    issues: [
      ticket(
        91,
        "Group alerts by service",
        "Enhancement",
        17,
        "Repeated failures currently page the same team for every instance.\n\n## Grouping window\n\nCollect failures for **90 seconds** per service. Send one alert with the affected regions.\n\n- [x] Add service identifiers\n- [ ] Keep production and staging separate",
        "Alert routing",
        false,
        true,
      ),
      ticket(
        87,
        "Handle missing on-call schedules",
        "Bug",
        14,
        "Fall back to the team contact when the schedule is empty.",
        "Alert routing",
        true,
      ),
      ticket(
        86,
        "Add incident report examples",
        "Docs",
        12,
        "Include a regional outage and a delayed job.",
      ),
    ],
  },
  {
    name: "Forma UI",
    repo: "northstar/forma-ui",
    milestones: [{ name: "Components 2.0" }],
    issues: [
      ticket(
        65,
        "Restore focus after closing a dialog",
        "Bug",
        16,
        "## Keyboard flow\n\n1. Open a dialog with Enter.\n2. Press Escape.\n\nFocus should return to the trigger even when the dialog is rendered in a portal.",
        "Components 2.0",
      ),
      ticket(
        62,
        "Publish compact spacing tokens",
        "Design",
        13,
        "| Token | Size |\n|---|---|\n| Small | 4px |\n| Medium | 8px |",
        "Components 2.0",
        true,
      ),
      ticket(
        60,
        "Add high contrast examples",
        "Docs",
        10,
        "Show focus rings against light and dark surfaces.",
      ),
    ],
  },
];
