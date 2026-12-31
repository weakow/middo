import { ProjectSettings } from "../components/ProjectSettings";
import { ProviderConnection } from "../components/ProviderConnection";
import { useEffect, useState, useRef, useMemo } from "react";
import {
  Group,
  Panel,
  Separator,
  useDefaultLayout,
} from "react-resizable-panels";
import {
  BookOpen,
  FolderGit2,
  Ellipsis,
  RefreshCw,
  Layers,
  Radio,
  Shapes,
  ChevronRight,
  Search,
  ListFilter,
  ArrowDownWideNarrow,
  SunMoon,
  Database,
  PanelLeft,
  Plus,
  X,
  Milestone,
} from "lucide-react";
import { ReviewInbox } from "../components/ReviewInbox";
import {
  providerOf,
  displayHost,
  providers,
  type RemoteId,
  type Project,
  type Issue,
  type Saved,
  type Destination,
  type ReadingPlace,
} from "../lib/projects";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useReading } from "./useReading";
import { useProjects } from "./useProjects";
import { Choice } from "../components/Menu";
import { Reader } from "../components/Reader";
import { IssueLinks, referenceResolver } from "../components/IssueLinks";
import { Relationships } from "../components/Relationships";
import { workflowOf } from "../components/IssueStatus";
import { Activity } from "../components/Activity";
import { IssueEditor } from "../components/IssueEditor";
import { MilestoneManager } from "../components/MilestoneManager";
import {
  DraggableIssue,
  DropGroup,
  MilestoneDrag,
  MoveDialog,
  type MoveChoice,
} from "../components/MilestoneMove";
import { APP_NAME } from "../lib/native";
import { usePreferences } from "./preferences";

type Model = ReturnType<typeof useProjects>;
function sidebarNames(saved: Saved[]) {
  function duplicates(values: string[]) {
    const seen = new Set<string>();
    const repeated = new Set<string>();
    for (const value of values) {
      if (seen.has(value)) repeated.add(value);
      seen.add(value);
    }
    return repeated;
  }
  const short = saved.map(
    (p) =>
      p.alias ??
      (providerOf(p.host) === "Plane" ? p.name : p.name.split("/").at(-1)!),
  );
  const repeated = duplicates(short);
  const qualified = saved.map((p, i) =>
    repeated.has(short[i]) ? p.name : short[i],
  );
  const samePath = duplicates(qualified);
  return saved.map((p, i) =>
    samePath.has(qualified[i])
      ? `${displayHost(p.host).replace("https://", "")} / ${qualified[i]}`
      : qualified[i],
  );
}
function Sidebar({ model }: { model: Model }) {
  const { project: current, select, saved, active, add } = model;
  const { theme, appearance } = usePreferences();
  const [settings, manage] = useState<number>();
  const names = sidebarNames(saved);
  const controls = {
    add,
    sessionOnly: model.sessionOnly,
    projects: saved,
    connectionChanged: model.connectionChanged,
  };
  const index = saved.findIndex((p) => p.id === settings);
  useEffect(() => {
    if (index < 0) manage(undefined);
  }, [index]);
  return (
    <aside>
      <div className="scroll">
        {current && <ReviewInbox model={model} />}
        {saved.length > 0 && <h2>Projects</h2>}
        {saved.map((p, i) => (
          <div className="projectRow" key={p.id}>
            <button
              className="min-w-0 flex-1"
              title={
                p.host === "github.com"
                  ? p.name
                  : `${displayHost(p.host)}/${p.name}`
              }
              aria-pressed={p.id === active?.id}
              onClick={() => select(p.id)}
            >
              {p.directory ? <FolderGit2 /> : <BookOpen />}
              <span className="truncate">{names[i]}</span>
              {p.unread > 0 && <small title="Unread issues">{p.unread}</small>}
            </button>
            <button
              className="projectMore"
              aria-label={"Settings for " + p.name}
              title="Project settings"
              onClick={() => manage(p.id)}
            >
              <Ellipsis />
            </button>
          </div>
        ))}
        {index >= 0 && (
          <ProjectSettings
            key={settings}
            project={saved[index]}
            index={index}
            count={saved.length}
            change={model.change}
            link={model.link}
            close={() => manage(undefined)}
          />
        )}
        {model.canConnect && (
          <ProviderConnection
            {...controls}
            preferred={active && providerOf(active.host)}
          />
        )}
        {model.showSamples && <h2>Sample projects</h2>}
        {model.showSamples &&
          model.samples.map((p, index) => {
            const Icon = [Layers, Radio, Shapes][index];
            const count = p.issues.filter((i) => i.unread).length;
            return (
              <button
                className="w-full"
                key={p.repo}
                aria-pressed={p.repo === current?.repo}
                onClick={() => select(p.repo)}
              >
                <Icon />
                {p.name}
                {count > 0 && <small title="Unread issues">{count}</small>}
              </button>
            );
          })}
      </div>
      <div className="mt-auto" />
      {model.canConnect &&
        providers.map((provider) => (
          <ProviderConnection
            key={provider}
            provider={provider}
            {...controls}
          />
        ))}
      <Choice
        label="Appearance"
        value={theme}
        change={appearance}
        options={["System", "Light", "Dark"]}
      >
        <SunMoon />
        Appearance<small>{theme}</small>
      </Choice>
      <footer>
        <Database />
        {model.samplesOnly
          ? "Samples only"
          : model.showSamples
            ? "Sample data"
            : "Local cache"}
        <span>{model.version}</span>
      </footer>
    </aside>
  );
}

function order(a: Issue, b: Issue, mode: string) {
  return (
    Number(a.closed) - Number(b.closed) ||
    (mode === "Manual" &&
      (a.position ?? Infinity) - (b.position ?? Infinity)) ||
    (mode === "Created" &&
      (b.created ?? b.updated).localeCompare(a.created ?? a.updated)) ||
    (mode !== "Number" &&
      mode !== "Created" &&
      b.updated.localeCompare(a.updated)) ||
    b.number - a.number
  );
}
export function App() {
  const [client] = useState(() => new QueryClient());
  return (
    <QueryClientProvider client={client}>
      <title>{APP_NAME}</title>
      <Shell />
    </QueryClientProvider>
  );
}
function Shell() {
  const model = useProjects();
  const { project } = model;
  const [hidden, hide] = useState(false);
  const { theme } = usePreferences();
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);
  const { defaultLayout, onLayoutChanged } = useDefaultLayout({
    id: "workspace",
    panelIds: hidden ? ["issues", "reader"] : ["projects", "issues", "reader"],
  });
  return (
    <Group
      orientation="horizontal"
      defaultLayout={defaultLayout}
      onLayoutChanged={onLayoutChanged}
    >
      {!hidden && (
        <Panel
          id="projects"
          defaultSize="202px"
          minSize="158px"
          maxSize="300px"
        >
          <Sidebar model={model} />
        </Panel>
      )}
      {!hidden && <Separator />}
      {!project ? (
        <Panel id="issues">
          {model.error ? (
            <div className="blank">
              <p role="alert">{model.error}</p>
              <button onClick={model.retryOpen}>Retry</button>
            </div>
          ) : (
            <p className="empty">Opening workspace…</p>
          )}
        </Panel>
      ) : (
        <Workspace
          model={model}
          key={project.repo}
          project={project}
          toggle={() => hide(!hidden)}
        />
      )}
    </Group>
  );
}
const stateFilters = ["All", "Open", "Closed"];

function Workspace({
  model,
  project,
  toggle,
}: {
  model: Model;
  project: Project;
  toggle: () => void;
}) {
  const [query, search] = useState("");
  const [filter, filterBy] = useState("All");
  const filters = new Set(stateFilters);
  const filterButton = useRef<HTMLButtonElement>(null);
  const [selection, pick] = useState<RemoteId>();
  const isPlane = model.active && providerOf(model.active.host) === "Plane";
  const noun = isPlane ? "work items" : "issues";
  const [dragging, setDragging] = useState<Issue>();
  const [choice, setChoice] = useState<MoveChoice>();
  const [editing, setEditing] = useState<Issue | "new">();
  const newIssue = useRef<HTMLButtonElement>(null);
  const manage = useRef<HTMLButtonElement>(null);
  const [managing, setManaging] = useState(false);
  function closeManager() {
    setManaging(false);
    requestAnimationFrame(() => manage.current?.focus());
  }
  const [focusNumber, setFocusNumber] = useState<number>();
  const prefs = usePreferences();
  const mode = prefs.sorts[project.repo] ?? "Manual";
  const [orderError, setOrderError] = useState("");
  const ordering = useRef(false);
  const [filtered, setFiltered] = useState<Record<string, boolean>>({});
  const { collapsed, fold } =
    query || filter !== "All"
      ? {
          collapsed: filtered,
          fold: (id: string, v: boolean) =>
            setFiltered({ ...filtered, [id]: v }),
        }
      : prefs;
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const reader = useRef<HTMLDivElement>(null);
  const returning = useRef<ReadingPlace["view"] | undefined>(undefined);
  const [activityFor, restoreActivity] = useState<RemoteId>();
  const resolve = useMemo(
    () => referenceResolver(project, model.saved, model.active, model.samples),
    [project, model.saved, model.active, model.samples],
  );
  const term = query.trim().toLowerCase();
  const exactNumber = /^#(\d+)$/.exec(term)?.[1];
  const exactIdentifier =
    isPlane &&
    term &&
    project.issues.some((i) => i.identifier?.toLowerCase() === term);
  const groups = [
    ...project.milestones,
    { name: isPlane ? "Ungrouped" : "No Milestone", closed: false },
  ].map((m, index) => {
    const key = index === project.milestones.length ? "none" : (m.id ?? m.name);
    const id = project.repo + "/" + key;
    return {
      ...m,
      id,
      target: project.milestones[index] ?? null,
      items: [] as Issue[],
      all: [] as Issue[],
      total: 0,
      closedCount: 0,
      shut: collapsed[id] ?? (!term && filter === "All" && !!m.closed),
    };
  });
  const byMilestone = new Map(groups.slice(0, -1).map((g) => [g.id, g]));
  const unassigned = groups[groups.length - 1];
  let count = 0;
  for (const issue of project.issues) {
    const key = model.active ? issue.milestone_id : issue.milestone;
    const group =
      key == null
        ? unassigned
        : (byMilestone.get(project.repo + "/" + key) ?? unassigned);
    group.total++;
    group.all.push(issue);
    if (issue.closed) group.closedCount++;
    const stage = workflowOf(issue).name;
    // A custom Plane stage can have the same name as an aggregate filter.
    const option =
      isPlane && (stateFilters.includes(stage) || stage.startsWith("Stage: "))
        ? `Stage: ${stage}`
        : stage;
    filters.add(option);
    if (filter === "Open" || filter === "Closed") {
      if (issue.closed !== (filter === "Closed")) continue;
    } else if (filter !== "All" && option !== filter) continue;
    if (exactNumber !== undefined) {
      if (issue.number !== Number(exactNumber)) continue;
    } else if (exactIdentifier) {
      if (issue.identifier?.toLowerCase() !== term) continue;
    } else if (
      term &&
      ![
        issue.title,
        issue.body,
        stage,
        ...issue.labels.map((l) => l.name),
        "#" + issue.number,
        issue.identifier ?? "",
      ].some((s) => s.toLowerCase().includes(term))
    )
      continue;
    group.items.push(issue);
    count++;
  }
  // Keep the selected stage available even if the last matching issue changes.
  filters.add(filter);
  const displayed = groups.filter(
    (g) => dragging || g.items.length || (!term && filter === "All"),
  );
  for (const group of displayed) group.items.sort((a, b) => order(a, b, mode));
  const visible = groups.flatMap((g) => (g.shut ? [] : g.items));
  const selected =
    visible.find((i) => (i.id ?? i.number) === selection) ?? visible[0];
  useEffect(() => {
    if (selected && selection === undefined)
      pick(selected.id ?? selected.number);
  }, [selected, selection]);
  const reading = useReading(model.active?.id, selected);
  function follow(target: Destination) {
    if (!selected) return;
    const source = model.active?.id ?? project.repo;
    const issue = selected.id ?? selected.number;
    if (
      source === target.project &&
      "issue" in target &&
      target.issue === issue
    )
      return;
    model.follow(target, {
      project: source,
      issue,
      label: selected.identifier ?? `#${selected.number}`,
      view: {
        query,
        filter,
        scroll: reader.current?.scrollTop ?? 0,
        list: list.current?.scrollTop ?? 0,
        activity: !!reader.current?.querySelector(
          '.activity button[aria-expanded="true"]',
        ),
      },
    });
  }
  useEffect(() => {
    const target = model.jump;
    if (
      !target ||
      !model.cacheReady ||
      target.project !== (model.active?.id ?? project.repo)
    )
      return;
    model.finishJump();
    const issue = project.issues.find((i) =>
      "issue" in target
        ? (i.id ?? i.number) === target.issue
        : i.number === target.number,
    );
    if (!issue) {
      setOrderError("This issue is no longer cached. Refresh the project.");
      return;
    }
    setOrderError("");
    const view = "view" in target ? target.view : undefined;
    returning.current = view;
    restoreActivity(view?.activity ? (issue.id ?? issue.number) : undefined);
    search(view?.query ?? "");
    filterBy(view?.filter ?? "All");
    const group =
      project.repo +
      "/" +
      (model.active
        ? (issue.milestone_id ?? "none")
        : (issue.milestone ?? "none"));
    if (view && (view.query || view.filter !== "All")) {
      setFiltered((old) => ({ ...old, [group]: false }));
    } else prefs.fold(group, false);
    pick(issue.id ?? issue.number);
    setFocusNumber(issue.number);
    reading.open(issue);
  }, [model, project, prefs, reading]);
  async function reorder(
    issue: Issue,
    { number, after }: { number: number; after: boolean },
  ) {
    if (mode !== "Manual" || ordering.current) return;
    const group = groups.find((g) =>
      g.items.some((i) => i.number === issue.number),
    );
    if (!group) return;
    const rows = group.all
      .filter((i) => i.closed === issue.closed)
      .sort((a, b) => order(a, b, mode));
    const from = rows.findIndex((i) => i.number === issue.number);
    if (from < 0 || rows[from].revision !== issue.revision) return;
    const [row] = rows.splice(from, 1);
    const target = rows.findIndex((i) => i.number === number);
    const insertion = target + Number(after);
    if (target < 0 || insertion === from) return;
    rows.splice(insertion, 0, row);
    setOrderError("");
    ordering.current = true;
    try {
      await model.orderIssues(rows);
      pick(issue.id ?? issue.number);
      setFocusNumber(issue.number);
    } catch (e) {
      setOrderError(
        typeof e === "string" ? e : "Could not save the local order.",
      );
    } finally {
      ordering.current = false;
    }
  }
  const connected =
    !model.checkingCli && !model.disconnected && !model.needsCredentials;
  const canWrite = !isPlane && connected;
  const canMove = project.milestones.length > 0 && canWrite;
  async function move(issue: Issue, destination: string) {
    const group = groups.find((g) => g.id === destination);
    if (!group) throw "Milestone no longer available. Refresh the project.";
    await model.move(issue, group.target);
    fold(group.id, false);
    pick(issue.id ?? issue.number);
    setChoice(undefined);
    setFocusNumber(issue.number);
  }
  useEffect(() => {
    if (focusNumber === undefined) return;
    const row = list.current?.querySelector<HTMLButtonElement>(
      `[data-number="${focusNumber}"]`,
    );
    const view = returning.current;
    returning.current = undefined;
    if (view && row) {
      if (list.current) list.current.scrollTop = view.list;
      if (reader.current) reader.current.scrollTop = view.scroll;
    }
    // Editing a workflow label can remove the edited issue from the filter.
    (row ?? filterButton.current)?.focus({ preventScroll: true });
    if (!view) row?.scrollIntoView({ block: "nearest" });
    setFocusNumber(undefined);
  }, [focusNumber]);
  function openIssue(i: Issue) {
    pick(i.id ?? i.number);
    reading.open(i);
  }
  function navigate(delta: number) {
    const next = visible[Math.max(0, visible.indexOf(selected) + delta)];
    if (next) {
      openIssue(next);
      list.current
        ?.querySelector<HTMLButtonElement>(
          '[data-number="' + next.number + '"]',
        )
        ?.focus();
    }
  }
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (dragging || document.querySelector("[role=menu],dialog[open]"))
        return;
      if (
        model.previous &&
        (e.metaKey || e.ctrlKey) &&
        e.key === "[" &&
        e.target !== input.current
      ) {
        e.preventDefault();
        model.back();
        return;
      }
      if (
        mode === "Manual" &&
        e.altKey &&
        (e.key === "ArrowUp" || e.key === "ArrowDown") &&
        e.target instanceof HTMLElement &&
        e.target.dataset.number
      ) {
        e.preventDefault();
        const number = Number(e.target.dataset.number);
        const items =
          groups.find((g) => g.items.some((i) => i.number === number))?.items ??
          [];
        const index = items.findIndex((i) => i.number === number);
        const after = e.key === "ArrowDown";
        const neighbor = items[index + (after ? 1 : -1)];
        if (neighbor)
          void reorder(items[index], { number: neighbor.number, after });
        return;
      }
      if (
        canMove &&
        selected &&
        e.key === "m" &&
        !e.metaKey &&
        !e.ctrlKey &&
        !e.altKey &&
        e.target !== input.current
      ) {
        e.preventDefault();
        const row = visible.find(
          (i) =>
            e.target instanceof HTMLElement &&
            e.target.dataset.number === String(i.number),
        );
        setChoice({ issue: row ?? selected });
        return;
      }
      if (
        ((e.metaKey || e.ctrlKey) && e.key === "f") ||
        (e.key === "/" && e.target !== input.current)
      ) {
        e.preventDefault();
        input.current?.focus();
        input.current?.select();
      } else if (e.key === "Escape") {
        search("");
        input.current?.blur();
      } else if (
        e.target !== input.current &&
        !(
          e.target instanceof Element && e.target.closest("[role=separator]")
        ) &&
        ["ArrowUp", "ArrowDown"].includes(e.key)
      ) {
        e.preventDefault();
        navigate(e.key === "ArrowDown" ? 1 : -1);
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  return (
    <>
      <Panel id="issues" defaultSize="360px" minSize="275px" maxSize="540px">
        <section>
          <div className="bar">
            <button
              title="Toggle sidebar"
              aria-label="Toggle sidebar"
              onClick={toggle}
            >
              <PanelLeft />
            </button>
            <strong>{isPlane ? "Work items" : "Issues"}</strong>
            <span className="muted">{count}</span>
            <div className="ml-auto flex min-w-0">
              {!isPlane && (
                <>
                  <button
                    ref={manage}
                    aria-label="Manage milestones"
                    title="Manage milestones"
                    onClick={() => setManaging(true)}
                  >
                    <Milestone />
                  </button>
                  <button
                    ref={newIssue}
                    title="New issue"
                    aria-label="New issue"
                    disabled={!connected}
                    onClick={() => setEditing("new")}
                  >
                    <Plus />
                  </button>
                </>
              )}
              <Choice
                label={isPlane ? "Sort work items" : "Sort issues"}
                value={mode}
                change={(v) => prefs.sort(project.repo, v)}
                options={["Manual", "Updated", "Created", "Number"]}
              >
                <ArrowDownWideNarrow />
              </Choice>
              <Choice
                ref={filterButton}
                label={`Filter ${noun}`}
                value={filter}
                change={filterBy}
                options={[...filters]}
              >
                <ListFilter />
                <span className="filterValue truncate" title={filter}>
                  {filter}
                </span>
              </Choice>
            </div>
          </div>
          {model.active && (
            <div className="freshness">
              <span role="status">{model.status}</span>
              <button
                className="ml-auto"
                aria-label={
                  model.needsCredentials
                    ? "Retry credential access"
                    : "Refresh project"
                }
                title={
                  model.needsCredentials
                    ? "Retry credential access"
                    : model.disconnected
                      ? `Connect ${providerOf(model.active.host)} in the sidebar to refresh`
                      : "Refresh project"
                }
                disabled={model.busy || model.disconnected}
                onClick={model.refresh}
              >
                {model.needsCredentials ? (
                  "Retry"
                ) : (
                  <RefreshCw className={model.busy ? "animate-spin" : ""} />
                )}
              </button>
            </div>
          )}
          {orderError && (
            <p role="alert" className="syncError">
              {orderError}
            </p>
          )}
          {model.error && (
            <p role="alert" className="syncError">
              {model.error}
            </p>
          )}
          <label className="search">
            <Search />
            <input
              aria-label={`Search ${noun}`}
              ref={input}
              placeholder={`Search ${noun}`}
              value={query}
              onChange={(e) => search(e.target.value)}
            />
            {query ? (
              <button aria-label="Clear search" onClick={() => search("")}>
                <X />
              </button>
            ) : (
              <kbd>/</kbd>
            )}
          </label>
          <MilestoneDrag
            manual={mode === "Manual"}
            reorder={reorder}
            list={list}
            dragging={dragging}
            setDragging={setDragging}
            drop={(issue, destination) => {
              if (
                !canMove ||
                groups
                  .find((g) => g.id === destination)
                  ?.items.some((i) => i.number === issue.number)
              )
                return;
              if (model.active) setChoice({ issue, destination });
              else void move(issue, destination);
            }}
          >
            {displayed.map((g) => (
              <DropGroup
                key={g.id}
                id={g.id}
                disabled={
                  !canMove ||
                  (!!dragging &&
                    g.items.some((i) => i.number === dragging.number))
                }
              >
                <button
                  className="groupTitle"
                  aria-expanded={!g.shut}
                  onClick={() => fold(g.id, !g.shut)}
                >
                  <ChevronRight className={g.shut ? "" : "rotate-90"} />
                  {g.name}
                  <span
                    className="groupProgress"
                    title={`${g.closedCount} of ${g.total} closed`}
                  >
                    {g.closedCount}/{g.total} closed{" "}
                    <progress
                      aria-hidden="true"
                      value={g.closedCount}
                      max={g.total || 1}
                    />
                    {g.total > 0 && (
                      <span>
                        {Math.round((100 * g.closedCount) / g.total)}%
                      </span>
                    )}
                  </span>
                </button>
                {!g.shut &&
                  g.items.map((i) => (
                    <DraggableIssue
                      issue={i}
                      manual={mode === "Manual"}
                      enabled={canMove}
                      key={i.number}
                      selected={selected === i}
                      onClick={() => openIssue(i)}
                    />
                  ))}
                {!g.shut && !g.items.length && (
                  <p className="empty">No {noun}</p>
                )}
              </DropGroup>
            ))}
            {!displayed.length && <p className="empty">No matching {noun}</p>}
          </MilestoneDrag>
          {choice && (
            <MoveDialog
              choice={choice}
              groups={groups}
              project={model.active}
              cancel={() => {
                setChoice(undefined);
                setFocusNumber(choice.issue.number);
              }}
              move={move}
            />
          )}
          {managing && (
            <MilestoneManager
              project={model.active}
              milestones={project.milestones}
              connected={connected}
              close={closeManager}
              save={async (old, draft) => {
                const key = await model.saveMilestone(old, draft);
                if (!old || !draft.closed || old.name !== draft.name)
                  prefs.fold(project.repo + "/" + key, false);
                closeManager();
              }}
            />
          )}
          {editing && (
            <IssueEditor
              issue={editing === "new" ? undefined : editing}
              milestones={project.milestones}
              project={model.active}
              cancel={() => {
                setEditing(undefined);
                if (editing === "new") newIssue.current?.focus();
                else setFocusNumber(editing.number);
              }}
              save={async (details, target) => {
                if (editing === "new") {
                  const row = await model.create(details, target);
                  search("");
                  filterBy("All");
                  prefs.fold(
                    project.repo +
                      "/" +
                      (row.milestone_id ?? row.milestone ?? "none"),
                    false,
                  );
                  pick(row.id ?? row.number);
                  setFocusNumber(row.number);
                  setOrderError(
                    row.partial
                      ? `Created #${row.number}. Check the fields and your write permissions.`
                      : "",
                  );
                } else {
                  await model.edit(editing, details);
                  setFocusNumber(editing.number);
                }
                setEditing(undefined);
              }}
            />
          )}
        </section>
      </Panel>
      <Separator />
      <Panel id="reader" minSize="360px">
        {selected ? (
          <IssueLinks.Provider value={{ resolve, follow }}>
            <Reader
              key={selected.id ?? selected.number}
              issue={selected}
              scrollRef={reader}
              back={
                model.previous
                  ? { label: model.previous.label, go: model.back }
                  : undefined
              }
              relations={
                <Relationships
                  issue={selected}
                  project={project}
                  active={model.active}
                  saved={model.saved}
                  connected={connected && !model.busy}
                  follow={follow}
                />
              }
              edit={canWrite ? () => setEditing(selected) : undefined}
              reading={reading}
              review={
                model.showSamples || selected.review_revision
                  ? {
                      current: model.isReviewed(selected),
                      mark: () => model.review(selected),
                    }
                  : undefined
              }
              move={canMove ? () => setChoice({ issue: selected }) : undefined}
            >
              {!isPlane && (
                <Activity
                  key={activityFor}
                  issue={selected}
                  repo={project.repo}
                  project={model.active}
                  connected={connected}
                  initiallyOpen={
                    activityFor === (selected.id ?? selected.number)
                  }
                />
              )}
            </Reader>
          </IssueLinks.Provider>
        ) : (
          <div className="blank">
            {model.previous && (
              <button onClick={model.back}>
                Back to {model.previous.label}
              </button>
            )}
            <Milestone />
            {count
              ? isPlane
                ? "Expand a group"
                : "Expand a milestone"
              : model.active && !model.active.refreshed
                ? `No cached ${noun}`
                : !project.issues.length
                  ? isPlane
                    ? "No work items in this project"
                    : "No issues in this repository"
                  : `No matching ${noun}`}
          </div>
        )}
      </Panel>
    </>
  );
}
