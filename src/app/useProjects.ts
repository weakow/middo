import { useEffect, useRef, useState } from "react";
import {
  useMutation,
  useQueries,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { desktop, connections, isCredentialError } from "../lib/native";
import {
  workspace,
  gitId,
  providerOf,
  type Provider,
  type Project,
  type ProjectChange,
  type Selection,
  type AddFailure,
  type Issue,
  type InboxRow,
  type Destination,
  type ReadingPlace,
  type IssueDetails,
  type Created,
  type Milestone,
  type MilestoneDraft,
} from "../lib/projects";
import {
  projects,
  sampleInbox,
  sampleRevision,
  sampleWorkflow,
} from "../fixtures/projects";

const refreshMs = { active: 60_000, inactive: 300_000 };
const local = {
  networkMode: "always" as const,
  staleTime: Infinity,
  retry: false,
};
function message(e: unknown) {
  return typeof e === "string"
    ? e
    : e
      ? "Could not load workspace."
      : undefined;
}
export function useProjects() {
  const client = useQueryClient();
  const [selected, select] = useState<number | string>();
  const [samples, setSamples] = useState(projects);
  const [reviewed, setReviewed] = useState<Record<string, string>>({});
  const [jump, setJump] = useState<Destination | ReadingPlace>();
  const [trail, setTrail] = useState<ReadingPlace[]>([]);
  const [moving, setMoving] = useState<number>();
  const [paused, setPaused] = useState(new Set<string>());
  const [blocked, setBlocked] = useState(new Set<Provider>());
  const manual = useRef(new Set<number>());
  const native = desktop.available();
  const info = useQuery({
    ...local,
    queryKey: ["app_info"],
    queryFn: desktop.info,
    enabled: native,
  });
  const profile = info.data?.profile;
  const live =
    profile === "local" || profile === "liveDev" || profile === "release";
  const list = useQuery({
    ...local,
    queryKey: ["projects"],
    queryFn: workspace.list,
    enabled: live,
  });
  const saved = list.data ?? [];
  const inbox = useQuery({
    ...local,
    queryKey: ["inbox"],
    queryFn: workspace.inbox,
    enabled: saved.length > 0,
  });
  const active = saved.find((p) => p.id === selected) ?? saved[0];
  const showSamples =
    !native ||
    profile === "sample" ||
    (list.data?.length === 0 && !list.isError);
  const activeProvider = active && providerOf(active.host);
  const needsCredentials = !!activeProvider && blocked.has(activeProvider);
  const disconnected = !!active && paused.has(active.host) && !needsCredentials;
  function connectionChanged(provider: Provider, host: string | null) {
    setBlocked((old) => {
      const next = new Set(old);
      next.delete(provider);
      return next;
    });
    setPaused((old) => {
      const next = new Set(old);
      for (const p of saved) {
        if (providerOf(p.host) === provider && p.host !== host)
          next.add(p.host);
      }
      if (host) next.delete(host);
      return next;
    });
    if (host) void client.invalidateQueries({ queryKey: ["sync", host] });
  }
  const retry = useMutation({
    networkMode: "always",
    retry: false,
    mutationFn: (provider: Provider) =>
      connections[provider].retryCredentials(),
    onSuccess: (host, provider) => connectionChanged(provider, host),
  });
  useEffect(() => {
    if (active && selected === undefined) select(active.id);
  }, [active, selected]);
  async function reload() {
    void client.invalidateQueries({ queryKey: ["inbox"] });
    await client.invalidateQueries(
      { queryKey: ["projects"] },
      { throwOnError: true },
    );
  }
  async function change(id: number, action: ProjectChange) {
    await workspace.change(id, action);
    if (action.kind === "remove") {
      setTrail([]);
      const index = saved.findIndex((p) => p.id === id);
      if (active?.id === id) select((saved[index + 1] ?? saved[index - 1])?.id);
      manual.current.delete(id);
      client.setQueryData(
        ["projects"],
        saved.filter((p) => p.id !== id),
      );
      client.removeQueries({ queryKey: ["sync", saved[index].host, id] });
      client.removeQueries({ queryKey: ["cached", id] });
      client.removeQueries({ queryKey: ["activity", id] });
    }
    await reload();
  }
  async function link(id: number, remote: string) {
    await workspace.link(id, remote);
    await reload();
  }
  const cache = useQuery({
    ...local,
    queryKey: ["cached", active?.id],
    enabled: !!active,
    queryFn: () => workspace.cached(active!.id),
    gcTime: 0,
  });
  const jobs = useQueries({
    queries: saved.map(({ id, host }) => {
      const interval =
        id === active?.id ? refreshMs.active : refreshMs.inactive;
      return {
        queryKey: ["sync", host, id],
        enabled:
          moving !== id && !paused.has(host) && !blocked.has(providerOf(host)),
        retry: false,
        staleTime: interval,
        refetchInterval: interval,
        refetchIntervalInBackground: true,
        queryFn: async () => {
          const outcome = await workspace.sync(id, manual.current.delete(id));
          if (outcome === "credentialsUnavailable") {
            setBlocked((old) => new Set(old).add(providerOf(host)));
            return outcome;
          }
          if (outcome === "disconnected") {
            setPaused((old) => new Set(old).add(host));
            return outcome;
          }
          await Promise.all([
            client.invalidateQueries({ queryKey: ["cached", id] }),
            client.invalidateQueries({ queryKey: ["projects"] }),
            client.invalidateQueries({ queryKey: ["inbox"] }),
          ]);
          return outcome;
        },
      };
    }),
  });
  const job = jobs[saved.findIndex((p) => p.id === active?.id)];
  useEffect(() => {
    const refreshStale = () => {
      void client.refetchQueries(
        { queryKey: ["sync"], type: "active", stale: true },
        { cancelRefetch: false },
      );
    };
    refreshStale();
    window.addEventListener("focus", refreshStale);
    return () => window.removeEventListener("focus", refreshStale);
  }, [active?.id, client]);
  async function add(projects: Selection[]) {
    const results = await Promise.allSettled(
      projects.map(({ host, remote }) => workspace.add(host, remote)),
    );
    const failures: AddFailure[] = [];
    let first: number | undefined;
    results.forEach((result, i) => {
      if (result.status === "fulfilled") first ??= result.value;
      else
        failures.push({
          project: projects[i],
          message: message(result.reason) ?? "Could not add project.",
        });
    });
    if (first !== undefined) {
      await reload();
      setTrail([]);
      select(first);
    }
    return failures;
  }
  const project: Project | undefined = active
    ? {
        repo: active.host + ":" + active.remote_id,
        name: active.name,
        issues: cache.data?.issues ?? [],
        milestones: cache.data?.milestones ?? [],
      }
    : showSamples
      ? (samples.find((p) => p.repo === selected) ?? samples[0])
      : undefined;
  async function review(row: Issue) {
    if (showSamples && project) {
      setReviewed((old) => ({
        ...old,
        [project.repo + "/" + row.number]: sampleRevision(row),
      }));
      return;
    }
    if (!active || !row.id || !row.revision || !row.review_revision)
      throw "Refresh this issue before reviewing.";
    await workspace.review({
      project: active.id,
      issue: row.id,
      revision: row.revision,
      review_revision: row.review_revision,
    });
    await Promise.all([
      client.invalidateQueries(
        { queryKey: ["cached", active.id] },
        { throwOnError: true },
      ),
      client.invalidateQueries({ queryKey: ["inbox"] }, { throwOnError: true }),
    ]);
  }
  async function orderIssues(rows: Issue[]) {
    if (active) {
      await workspace.order(
        active.id,
        rows[0].milestone_id ?? null,
        rows[0].closed,
        rows.map((i) => i.id!),
      );
      await client.invalidateQueries(
        { queryKey: ["cached", active.id] },
        { throwOnError: true },
      );
    } else if (showSamples && project) {
      const positions = new Map(rows.map((i, index) => [i.number, index]));
      setSamples((old) =>
        old.map((p) =>
          p.repo !== project.repo
            ? p
            : {
                ...p,
                issues: p.issues.map((i) =>
                  positions.has(i.number)
                    ? { ...i, position: positions.get(i.number) }
                    : i,
                ),
              },
        ),
      );
    }
  }
  async function move(
    issue: Issue,
    target: Project["milestones"][number] | null,
  ) {
    if (showSamples && project) {
      setSamples((old) =>
        old.map((p) =>
          p.repo !== project.repo
            ? p
            : {
                ...p,
                issues: p.issues.map((i) =>
                  i.number === issue.number
                    ? { ...i, milestone: target?.name, position: undefined }
                    : i,
                ),
              },
        ),
      );
      return;
    }
    if (!active || !issue.id || !issue.revision || (target && !target.id))
      throw "Refresh the project before moving this issue.";
    return write((project) =>
      workspace.move({
        project,
        issue: gitId(issue.id),
        revision: issue.revision!,
        destination: target?.id
          ? { milestone: gitId(target.id) }
          : "unassigned",
      }),
    );
  }
  function sample(update: (p: Project) => Project) {
    if (!showSamples || !project) throw "Sample project not available.";
    setSamples((old) =>
      old.map((p) => (p.repo === project.repo ? update(p) : p)),
    );
  }
  async function create(
    details: IssueDetails,
    target?: Milestone,
  ): Promise<Created> {
    if (showSamples && project) {
      const now = new Date().toISOString();
      const issue: Issue = {
        ...details,
        author: "You",
        closed: false,
        workflow: sampleWorkflow(details.labels),
        updated: now,
        created: now,
        labels: details.labels.map((name) => ({ name })),
        number: project.issues.reduce((n, i) => Math.max(n, i.number), 0) + 1,
        milestone: target?.name,
      };
      sample((p) => ({ ...p, issues: [...p.issues, issue] }));
      return { ...issue, partial: false };
    }
    if (target && !target.id) throw "Refresh before choosing this milestone.";
    return write((project) =>
      workspace.create(project, details, target ? gitId(target.id) : null),
    );
  }
  async function saveMilestone(
    displayed: Milestone | null,
    draft: MilestoneDraft,
  ) {
    if (showSamples && project) {
      if (
        project.milestones.some(
          (m) =>
            m !== displayed &&
            m.name.toLowerCase() === draft.name.toLowerCase(),
        )
      )
        throw "Choose a different milestone title.";
      sample((p) => ({
        ...p,
        milestones: displayed
          ? p.milestones.map((m) => (m === displayed ? draft : m))
          : [...p.milestones, draft],
        issues: displayed
          ? p.issues.map((i) =>
              i.milestone === displayed.name
                ? { ...i, milestone: draft.name }
                : i,
            )
          : p.issues,
      }));
      return draft.name;
    }
    return write((project) =>
      workspace.saveMilestone(project, displayed, draft),
    );
  }
  async function edit(issue: Issue, details: IssueDetails) {
    if (showSamples) {
      sample((p) => ({
        ...p,
        issues: p.issues.map((i) =>
          i.number !== issue.number
            ? i
            : {
                ...i,
                ...details,
                workflow: i.closed
                  ? i.workflow
                  : sampleWorkflow(details.labels),
                labels: details.labels.map((name) => ({ name })),
                updated: new Date().toISOString(),
              },
        ),
      }));
      return;
    }
    if (!issue.id || !issue.revision)
      throw "Refresh before editing this issue.";
    return write((project) =>
      workspace.edit(project, gitId(issue.id), issue.revision!, details),
    );
  }
  async function write<T>(send: (project: number) => Promise<T>): Promise<T> {
    if (activeProvider === "Plane") throw "Plane work items are read-only.";
    if (
      !active ||
      disconnected ||
      needsCredentials ||
      !navigator.onLine ||
      job?.isPaused
    )
      throw "Reconnect this project to make changes.";
    if (moving || job?.isFetching)
      throw "Wait for the current refresh to finish.";
    setMoving(active.id);
    try {
      const result = await send(active.id);
      client.setQueryData(["sync", active.host, active.id], "synced");
      await Promise.all([
        client.invalidateQueries(
          { queryKey: ["cached", active.id] },
          { throwOnError: true },
        ),
        reload(),
      ]).catch(() => {
        throw "Change accepted. Refresh to reload the project.";
      });
      return result;
    } finally {
      setMoving(undefined);
    }
  }
  const syncError = needsCredentials
    ? retry.variables === activeProvider && isCredentialError(retry.error)
      ? retry.error.credentials
      : undefined
    : disconnected
      ? undefined
      : job?.error;
  const error = message(info.error ?? list.error ?? cache.error ?? syncError);
  const checkingCli = profile === "local" && job?.isFetching && !job.data;
  const status = needsCredentials
    ? profile === "local"
      ? `${activeProvider} CLI reconnect failed · Cached data`
      : `${activeProvider} sync paused · Credential access needed`
    : disconnected
      ? profile === "local"
        ? `${activeProvider} disconnected · Connect in sidebar`
        : `${activeProvider} disconnected · Cached data`
      : job?.isPaused
        ? "Offline"
        : checkingCli
          ? `Checking ${activeProvider} connection…`
          : job?.isFetching
            ? "Refreshing…"
            : active?.refreshed
              ? "Updated " + new Date(active.refreshed * 1000).toLocaleString()
              : "Waiting for first sync";
  return {
    samplesOnly: profile === "sample",
    showSamples,
    canConnect: !native || live,
    sessionOnly: profile === "local",
    version: !native
      ? "Browser preview"
      : info.data
        ? `v${info.data.version} · ${info.data.platform}${profile === "liveDev" ? " · Dev" : profile === "local" ? " · Local" : ""}`
        : info.isError
          ? "Desktop info unavailable"
          : "Starting…",
    project,
    active,
    saved,
    samples,
    review,
    isReviewed: (i: Issue) =>
      showSamples
        ? reviewed[project?.repo + "/" + i.number] === sampleRevision(i)
        : !!i.reviewed,
    inbox: showSamples
      ? sampleInbox(samples, reviewed)
      : (inbox.data ?? []).filter((row) =>
          saved.some((p) => p.id === row.project),
        ),
    inboxError: !showSamples && inbox.isError,
    inboxLoading: !showSamples && inbox.isLoading,
    retryInbox: () => inbox.refetch(),
    jump,
    previous: trail.at(-1),
    follow: (target: Destination, from: ReadingPlace) => {
      setTrail((old) => [...old.slice(-29), from]);
      setJump(target);
      select(target.project);
    },
    back: () => {
      const last = trail.at(-1);
      if (!last) return;
      setTrail((old) => old.slice(0, -1));
      setJump(last);
      select(last.project);
    },
    finishJump: () => setJump(undefined),
    cacheReady: !active || cache.isFetched,
    openInboxRow: (row: InboxRow) => {
      setTrail([]);
      setJump(row);
      select(row.project);
    },
    select: (id: number | string) => {
      setTrail([]);
      setJump(undefined);
      select(id);
    },
    add,
    move,
    create,
    saveMilestone,
    edit,
    orderIssues,
    change,
    link,
    error,
    status,
    disconnected,
    needsCredentials,
    checkingCli,
    connectionChanged,
    busy: needsCredentials ? retry.isPending : job?.isFetching,
    retryOpen: () => (info.isError ? info.refetch() : list.refetch()),
    refresh: () => {
      if (needsCredentials && activeProvider) {
        if (!retry.isPending) retry.mutate(activeProvider);
        return;
      }
      if (!disconnected && active && job && !job.isFetching) {
        manual.current.add(active.id);
        void job.refetch();
      }
    },
  };
}
