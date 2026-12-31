import { useEffect, useState } from "react";
import { GitFork, Link2, RefreshCw } from "lucide-react";
import {
  workspace,
  type Issue,
  type Project,
  type Saved,
  type Destination,
  type Relation,
} from "../lib/projects";
import { IssueStatus } from "./IssueStatus";

const headings = {
  parent: "Parent issue",
  child: "Sub-issues",
  blocked_by: "Blocked by",
  blocks: "Blocks",
  related: "Related issues",
  duplicate: "Duplicate",
};

export function Relationships({
  issue,
  project,
  active,
  saved,
  connected,
  follow,
}: {
  issue: Issue;
  project: Project;
  active?: Saved;
  saved: Saved[];
  connected: boolean;
  follow: (target: Destination) => void;
}) {
  const [links, setLinks] = useState<Relation[] | null>(null);
  const [failed, fail] = useState(false);
  const [attempt, retry] = useState(0);
  const id = active?.id;
  const { id: source, revision, updated } = issue;
  useEffect(() => {
    if (id === undefined || source === undefined || !revision) return;
    let cancelled = false;
    let timer: number | undefined;
    const target = { project: id, issue: source, revision };
    async function load(refresh: boolean) {
      try {
        const result = await workspace.relations(target, refresh);
        if (!cancelled) {
          setLinks(result);
          fail(false);
        }
      } catch {
        if (!cancelled) fail(true);
      }
    }
    void load(false).then(() => {
      // Fast keyboard traversal should only read the local cache.
      if (!cancelled && connected && navigator.onLine)
        timer = window.setTimeout(() => void load(true), 650);
    });
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [id, source, revision, updated, connected, attempt]);

  const local = id ?? project.repo;
  const rows = (links ?? []).map(({ kind, item }) =>
    item && !saved.some((p) => p.id === item.project)
      ? { kind, item: null }
      : { kind, item },
  );
  // Plane supplies hierarchy in the project snapshot, not its relation API.
  // For GitHub even an empty lookup supersedes older same-repo hints.
  if (!active || (active.host === "github.com" && !links) || issue.identifier) {
    for (const i of project.issues) {
      const key = i.id ?? i.number;
      const kind =
        i.parent_id === (source ?? issue.number)
          ? "child"
          : issue.parent_id === key
            ? "parent"
            : null;
      if (kind) rows.push({ kind, item: { ...i, project: local, id: key } });
    }
  }
  if (!rows.length && !failed) return null;
  return (
    <div className="relationships">
      {(Object.keys(headings) as Relation["kind"][]).map((kind) => {
        const group = rows.filter((r) => r.kind === kind);
        if (!group.length) return null;
        const missing = group.filter((r) => !r.item).length;
        const children = kind === "child";
        return (
          <details open key={kind}>
            <summary>
              {children ? <GitFork /> : <Link2 />}
              {headings[kind]}
              <span>
                {children && !missing
                  ? `${group.filter((r) => r.item?.closed).length}/${group.length} closed`
                  : group.length}
              </span>
            </summary>
            {group.map(({ item }) => {
              if (!item) return null;
              const other =
                item.project !== local &&
                saved.find((p) => p.id === item.project);
              return (
                <button
                  role="link"
                  className="relatedIssue"
                  key={`${item.project}/${item.id}`}
                  onClick={() =>
                    follow({ project: item.project, issue: item.id })
                  }
                >
                  <span className="muted">
                    {other && `${other.name} `}
                    {item.identifier ?? `#${item.number}`}
                  </span>{" "}
                  <span className="flex-1">{item.title}</span>{" "}
                  <IssueStatus item={item} />
                </button>
              );
            })}
            {missing > 0 && (
              <p className="muted">{missing} not in this workspace’s cache</p>
            )}
          </details>
        );
      })}
      {failed && (
        <button
          className="muted"
          disabled={!connected}
          onClick={() => retry((n) => n + 1)}
        >
          <RefreshCw />{" "}
          {rows.length ? "Showing cached links" : "Relationships unavailable"}
          {connected && " · Retry"}
        </button>
      )}
    </div>
  );
}
