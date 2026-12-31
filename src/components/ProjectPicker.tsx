import { useRef, useState } from "react";
import { Lock } from "lucide-react";
import { discoveryHost, type Discovery } from "../lib/native";
import {
  displayHost,
  providerOf,
  type RemoteId,
  type Saved,
  type Selection,
} from "../lib/projects";

type Props = {
  data: Discovery;
  projects: Saved[];
  selected: Selection[];
  select: (next: Selection[]) => void;
  add: () => void;
  cancel: () => void;
  busy: boolean;
  error: string;
};

// A pasted URL is a local filter, never a destination for credentials.
function repositoryFilter(term: string, site: string) {
  if (!term.includes("://")) {
    const text = term.toLowerCase();
    return (r: Discovery["repositories"][number]) =>
      r.full_name.toLowerCase().includes(text) ||
      r.display_name?.toLowerCase().includes(text);
  }
  if (
    !/^https:\/\/[^/]/i.test(term) ||
    /[\\@?#%\s]/.test(term) ||
    term.split("/").some((part) => part === "." || part === "..") ||
    !URL.canParse(term)
  )
    return () => false;
  const url = new URL(term);
  const prefix = site + "/";
  if (!url.href.startsWith(prefix)) return () => false;
  const path = url.href
    .slice(prefix.length)
    .replace(/\/$/, "")
    .replace(/\.git$/i, "")
    .toLowerCase();
  return (r: Discovery["repositories"][number]) =>
    r.full_name.toLowerCase() === path;
}

export function ProjectPicker({
  data,
  projects,
  selected,
  select,
  add,
  cancel,
  busy,
  error,
}: Props) {
  const [query, search] = useState("");
  const [filter, show] = useState<"All" | "Selected" | "Added">("All");
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const host = discoveryHost(data);
  const isPlane = providerOf(host) === "Plane";
  const other = selected.filter((p) => p.host !== host);
  const otherProviders = [...new Set(other.map((p) => providerOf(p.host)))];
  const added = new Set(
    projects.filter((p) => p.host === host).map((p) => p.remote_id),
  );
  const checked = new Set(
    selected.filter((p) => p.host === host).map((p) => p.remote),
  );
  const term = query.trim();
  const matches = repositoryFilter(term, data.site ?? "https://github.com");
  const rows = data.repositories.filter(
    (r) =>
      (filter === "All" ||
        (filter === "Selected" ? checked.has(r.id) : added.has(r.id))) &&
      matches(r),
  );
  const first = rows.find((r) => !added.has(r.id));
  const count = data.repositories.length;
  const singular = data.site ? "project" : "repository";
  const plural = data.site ? "projects" : "repositories";
  function toggle(remote: RemoteId, name: string) {
    if (busy || added.has(remote)) return;
    select(
      checked.has(remote)
        ? selected.filter((p) => p.host !== host || p.remote !== remote)
        : [...selected, { host, remote, name }],
    );
  }
  return (
    <div
      className="projectPicker"
      onKeyDown={(e) => {
        if (e.nativeEvent.isComposing) return;
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          if (busy) return;
          if (!query) cancel();
          else {
            search("");
            input.current?.focus();
          }
        }
        if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
          e.preventDefault();
          add();
        }
      }}
    >
      <div className="pickerAccount">
        <strong>@{data.account.login}</strong>
        <span className="truncate" title={displayHost(host)}>
          {displayHost(host)}
        </span>
        <span className="ml-auto shrink-0">
          {count} {count === 1 ? singular : plural}
        </span>
      </div>
      <input
        type="search"
        autoFocus
        ref={input}
        aria-label={`Find ${singular}`}
        placeholder={
          isPlane
            ? "Search by project name or identifier"
            : data.site
              ? "Search projects or paste a GitLab URL"
              : "Search repositories or paste a GitHub URL"
        }
        value={query}
        onChange={(e) => {
          search(e.target.value);
          if (list.current) list.current.scrollTop = 0;
        }}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing || e.metaKey || e.ctrlKey) return;
          if (e.key === "ArrowDown") {
            e.preventDefault();
            list.current
              ?.querySelector<HTMLInputElement>("input:enabled")
              ?.focus();
          } else if (e.key === "Enter" && first) {
            e.preventDefault();
            toggle(first.id, first.full_name);
            input.current?.select();
          }
        }}
      />
      <div className="pickerTabs" role="group" aria-label="Project filter">
        {(["All", "Selected", "Added"] as const).map((tab) => (
          <button
            key={tab}
            aria-pressed={filter === tab}
            onClick={() => {
              show(tab);
              search("");
              input.current?.focus();
            }}
          >
            {tab}
          </button>
        ))}
        <small className="ml-auto">{rows.length} shown</small>
      </div>
      <ul
        ref={list}
        aria-label="Available projects"
        onKeyDown={(e) => {
          if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
          e.preventDefault();
          const boxes = [
            ...e.currentTarget.querySelectorAll<HTMLInputElement>(
              "input:enabled",
            ),
          ];
          const i = boxes.findIndex((box) => box === e.target);
          if (i === 0 && e.key === "ArrowUp") input.current?.focus();
          else boxes[i + (e.key === "ArrowDown" ? 1 : -1)]?.focus();
        }}
      >
        {rows.map((r) => (
          <li key={r.id}>
            <label>
              <input
                type="checkbox"
                aria-label={r.full_name}
                tabIndex={r === first ? 0 : -1}
                checked={added.has(r.id) || checked.has(r.id)}
                disabled={busy || added.has(r.id)}
                onChange={() => {
                  toggle(r.id, r.full_name);
                  if (filter === "Selected") input.current?.focus();
                }}
              />
              <div className="min-w-0 flex-1">
                <span>{r.full_name}</span>
                {r.archived && <small className="ml-2 inline!">Archived</small>}
                {r.display_name && <small>{r.display_name}</small>}
                {r.description && (
                  <small className="truncate" title={r.description}>
                    {r.description}
                  </small>
                )}
              </div>
              {r.private && (
                <Lock aria-label={data.site ? "Not public" : "Private"} />
              )}
              {added.has(r.id) && <small>Added</small>}
            </label>
          </li>
        ))}
        {!rows.length && (
          <li className="muted">
            {!count
              ? isPlane
                ? "No projects visible. Check your Plane workspace and project access."
                : data.site
                  ? "No projects visible. Check your GitLab project memberships."
                  : "No repositories visible. Check token access."
              : !term && filter !== "All"
                ? `No ${plural} ${filter.toLowerCase()} on this site.`
                : `No matching ${plural}.`}
          </li>
        )}
      </ul>
      {error && <p role="alert">{error}</p>}
      <small>
        {other.length
          ? `${other.length} also selected on ${otherProviders.join(" and ")}.`
          : isPlane
            ? "Only projects you add will sync work items to this device."
            : "Only projects you add will sync issues and milestones to this device."}
      </small>
      <div className="actions">
        <span className="mr-auto" role="status">
          {busy ? "Adding projects…" : `${selected.length} selected`}
        </span>
        <button onClick={cancel} disabled={busy}>
          Cancel
        </button>
        <button
          className="primary"
          disabled={busy || !selected.length}
          onClick={add}
        >
          {selected.length === 1
            ? "Add 1 project"
            : selected.length
              ? `Add ${selected.length} projects`
              : "Add projects"}
        </button>
      </div>
    </div>
  );
}
