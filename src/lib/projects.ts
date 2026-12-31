import { invoke } from "@tauri-apps/api/core";
export type RemoteId = number | string;
export type Workflow = {
  kind: "open" | "progress" | "review" | "completed" | "cancelled" | "closed";
  name: string;
  label?: string;
};
export function gitId(id: RemoteId | undefined) {
  if (typeof id !== "number" || id <= 0)
    throw "This action requires a GitHub or GitLab project.";
  return id;
}
export type Issue = {
  id?: RemoteId;
  parent_id?: RemoteId;
  identifier?: string;
  reason?: string | null;
  workflow?: Workflow;
  number: number;
  title: string;
  body: string;
  author: string;
  assignees?: string[];
  labels: { name: string; color?: string }[];
  updated: string;
  created?: string;
  position?: number | null;
  closed: boolean;
  unread?: boolean;
  revision?: string;
  review_revision?: string | null;
  reviewed?: boolean;
  milestone?: string;
  milestone_id?: RemoteId | null;
};
export type IssueDetails = {
  title: string;
  body: string;
  labels: string[];
  assignees: string[];
};
export type Milestone = {
  id?: RemoteId;
  name: string;
  closed?: boolean;
  description?: string | null;
  due?: string | null;
  inherited?: boolean;
};
export type MilestoneDraft = {
  name: string;
  description: string;
  due: string | null;
  closed: boolean;
};
export type Created = Pick<
  Issue,
  "id" | "number" | "milestone_id" | "milestone"
> & { partial: boolean };
export function uncertain(error: unknown) {
  return (
    typeof error !== "string" ||
    /^(Could not confirm|Change accepted)/.test(error)
  );
}
export type Project = {
  name: string;
  repo: string;
  milestones: Milestone[];
  issues: Issue[];
};
export type Saved = {
  id: number;
  host: string;
  remote_id: RemoteId;
  alias?: string | null;
  directory?: string | null;
  remote?: string | null;
  name: string;
  unread: number;
  refreshed: number | null;
};
export const providers = ["GitHub", "GitLab", "Plane"] as const;
export type Provider = (typeof providers)[number];
export function displayHost(host: string) {
  return host.replace(/^plane:/, "");
}
export type InboxRow = Pick<
  Issue,
  "number" | "identifier" | "title" | "updated" | "closed" | "workflow"
> & {
  project: number | string;
  issue: RemoteId;
  reason: "New" | "Changed" | "Changed since review";
};
export type Relation = {
  kind: "parent" | "child" | "blocks" | "blocked_by" | "related" | "duplicate";
  item:
    | (Pick<
        Issue,
        "number" | "identifier" | "title" | "closed" | "workflow"
      > & {
        project: RemoteId;
        id: RemoteId;
        task?: Issue;
      })
    | null;
};
export type Destination = { project: RemoteId } & (
  { issue: RemoteId } | { number: number }
);
export type ReadingPlace = {
  project: RemoteId;
  issue: RemoteId;
  label: string;
  view: {
    query: string;
    filter: string;
    scroll: number;
    list: number;
    activity: boolean;
  };
};
export type Entry = {
  key: string;
  created: string;
  author: string;
  body: string;
  system: boolean;
};
type Displayed = { project: number; issue: number; revision: string };
export function providerOf(host: string): Provider {
  if (host.startsWith("plane:")) return "Plane";
  return host === "github.com" ? "GitHub" : "GitLab";
}
export type Selection = { host: string; remote: RemoteId; name: string };
export type AddFailure = { project: Selection; message: string };
type Snapshot = {
  milestones: (Milestone & { id: RemoteId; closed: boolean })[];
  issues: (Issue & {
    id: RemoteId;
    revision: string;
    unread: boolean;
    milestone_id: RemoteId | null;
  })[];
};
export type Folder = {
  path: string;
  remotes: { name: string; matches: boolean }[];
};
export type ProjectChange =
  | { kind: "up" | "down" | "remove" | "unlink" }
  | { kind: "rename"; alias: string };
export const workspace = {
  relations: (
    target: { project: number; issue: RemoteId; revision: string },
    refresh: boolean,
  ) => invoke<Relation[] | null>("issue_relations", { target, refresh }),
  inbox: () => invoke<InboxRow[]>("inbox"),
  review: (action: {
    project: number;
    issue: RemoteId;
    revision: string;
    review_revision: string;
  }) => invoke<void>("mark_reviewed", { action }),
  cachedActivity: (project: number, issue: number) =>
    invoke<Entry[] | null>("cached_activity", { project, issue }),
  refreshActivity: (target: Displayed) =>
    invoke<Entry[]>("refresh_activity", { target }),
  comment: (target: Displayed, body: string) =>
    invoke<Entry[]>("post_comment", { target, body }),
  saveMilestone: (
    project: number,
    displayed: Milestone | null,
    draft: MilestoneDraft,
  ) => invoke<number>("save_milestone", { project, displayed, draft }),
  create: (project: number, details: IssueDetails, milestone: number | null) =>
    invoke<Created>("create_issue", { project, details, milestone }),
  edit: (
    project: number,
    issue: number,
    revision: string,
    details: IssueDetails,
  ) => invoke<void>("edit_issue", { project, issue, revision, details }),
  order: (
    project: number,
    milestone: RemoteId | null,
    closed: boolean,
    ids: RemoteId[],
  ) => invoke<void>("order_issues", { project, milestone, closed, ids }),
  move: (action: {
    project: number;
    issue: number;
    revision: string;
    destination: { milestone: number } | "unassigned";
  }) => invoke<void>("move_issue", { action }),
  change: (id: number, action: ProjectChange) =>
    invoke<void>("change_project", { id, action }),
  choose: (id: number) => invoke<Folder | null>("choose_directory", { id }),
  link: (id: number, remote: string) =>
    invoke<void>("link_directory", { id, remote }),
  open: (id: number, action: "reveal" | "terminal" | "editor") =>
    invoke<void>("open_directory", { id, action }),
  setRead: (action: {
    project: number;
    issue: RemoteId;
    revision: string;
    read: boolean;
  }) => invoke<void>("set_issue_read", action),
  list: () => invoke<Saved[]>("list_projects"),
  add: (host: string, remote: RemoteId) =>
    invoke<number>("add_project", { host, remote }),
  sync: (id: number, manual: boolean) =>
    invoke<"synced" | "disconnected" | "credentialsUnavailable">(
      "sync_project",
      { id, manual },
    ),
  cached: async (id: number) => {
    const data = await invoke<Snapshot>("cached_project", { id });
    const names = new Map(data.milestones.map((m) => [m.id, m.name]));
    return {
      ...data,
      issues: data.issues.map((i) => ({
        ...i,
        milestone: i.milestone_id ? names.get(i.milestone_id) : undefined,
      })),
    };
  },
};
