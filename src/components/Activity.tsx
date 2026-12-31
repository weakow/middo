import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { MessageSquare, RefreshCw } from "lucide-react";
import { sampleActivity } from "../fixtures/activity";
import {
  workspace,
  gitId,
  uncertain,
  type Entry,
  type Issue,
  type Saved,
} from "../lib/projects";
import { RichText } from "./Reader";
import { SystemNote } from "./IssueLinks";

function Composer({
  destination,
  initial,
  cancel,
  send,
}: {
  destination: string;
  initial: string;
  cancel: () => void;
  send: (body: string) => Promise<void>;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const [body, setBody] = useState(initial);
  const [error, setError] = useState("");
  const [check, setCheck] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    dialog.current?.showModal();
    input.current?.focus();
    input.current?.setSelectionRange(initial.length, initial.length);
  }, [initial]);
  const disabled =
    busy || check || !body.trim() || body.trim() === initial.trim();
  async function submit() {
    if (disabled) return;
    setBusy(true);
    try {
      await send(body);
    } catch (e) {
      setCheck(uncertain(e));
      setError(
        typeof e === "string"
          ? e
          : "Could not confirm the comment. Check activity before posting again.",
      );
      setBusy(false);
    }
  }
  return createPortal(
    <dialog
      ref={dialog}
      className="connection editor"
      aria-labelledby="comment-title"
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) cancel();
      }}
    >
      <header id="comment-title">
        {initial ? "Reply with quote" : "Add comment"}
      </header>
      <p className="wrap-anywhere">{destination}</p>
      <label>
        Comment
        <textarea
          rows={9}
          ref={input}
          value={body}
          disabled={busy}
          onChange={(e) => setBody(e.target.value)}
          placeholder="Write Markdown…"
        />
      </label>
      {error && <p role="alert">{error}</p>}
      <div className="actions">
        <button disabled={busy} onClick={cancel}>
          Cancel
        </button>
        <button className="primary" disabled={disabled} onClick={submit}>
          {busy ? "Posting…" : "Post comment"}
        </button>
      </div>
    </dialog>,
    document.body,
  );
}

export function Activity({
  project,
  issue,
  repo,
  connected,
  initiallyOpen = false,
}: {
  project?: Saved;
  issue: Issue;
  repo: string;
  connected: boolean;
  initiallyOpen?: boolean;
}) {
  const client = useQueryClient();
  const [open, setOpen] = useState(initiallyOpen);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [draft, compose] = useState<{ issue: Issue; initial: string }>();
  const trigger = useRef<HTMLButtonElement | null>(null);
  const key = ["activity", project?.id ?? repo, issue.id ?? issue.number];
  const cache = useQuery({
    queryKey: key,
    enabled: initiallyOpen && !!project,
    networkMode: "always",
    retry: false,
    gcTime: project ? 0 : Infinity,
    initialData: project ? undefined : () => sampleActivity(repo, issue.number),
    queryFn: () => workspace.cachedActivity(project!.id, gitId(issue.id)),
  });
  function displayed(i: Issue) {
    if (!project || !i.id || !i.revision) throw "Refresh the project first.";
    if (!connected || !navigator.onLine)
      throw "Offline. Reconnect to refresh activity or comment.";
    return { project: project.id, issue: gitId(i.id), revision: i.revision };
  }
  async function refresh(first: boolean) {
    if (!project || busy) return;
    setBusy(true);
    setError("");
    try {
      if (first) await cache.refetch();
      const entries = await workspace.refreshActivity(displayed(issue));
      client.setQueryData(key, entries);
    } catch (e) {
      setError(typeof e === "string" ? e : "Could not load activity.");
    } finally {
      setBusy(false);
    }
  }
  function start(button: HTMLButtonElement, entry?: Entry) {
    trigger.current = button;
    const initial = entry
      ? `> ${entry.author}:\n${entry.body
          .replace(/\r\n?/g, "\n")
          .split("\n")
          .map((line) => "> " + line)
          .join("\n")}\n\n`
      : "";
    compose({ issue, initial });
  }
  function close() {
    compose(undefined);
    requestAnimationFrame(() => trigger.current?.focus());
  }
  async function send(body: string) {
    if (!draft) return;
    const entries: Entry[] = project
      ? await workspace.comment(displayed(draft.issue), body)
      : [
          ...(cache.data ?? []),
          {
            key: `sample:${cache.data?.length ?? 0}`,
            created: new Date().toISOString(),
            author: "You",
            body,
            system: false,
          },
        ];
    client.setQueryData(key, entries);
    setError("");
    close();
  }
  return (
    <div className="activity">
      <div className="flex items-center gap-2">
        <button
          aria-expanded={open}
          onClick={() => {
            if (!open) void refresh(true);
            setOpen(!open);
          }}
        >
          <MessageSquare /> Comments and activity
        </button>
        {open && project && (
          <button
            className="ml-auto"
            title="Refresh activity"
            aria-label="Refresh activity"
            disabled={busy || !connected}
            onClick={() => void refresh(false)}
          >
            <RefreshCw className={busy ? "animate-spin" : ""} />
          </button>
        )}
      </div>
      {open && (
        <>
          {busy && <p role="status">Loading activity…</p>}
          {error && (
            <p role="alert">
              {error}{" "}
              {cache.data ? "Showing cached activity." : "No cached activity."}
            </p>
          )}
          {!busy && cache.data?.length === 0 && (
            <p className="muted">No activity yet.</p>
          )}
          {cache.data?.map((item) => (
            <div key={item.key} className="entry">
              <div className="flex items-center gap-2 flex-wrap">
                <strong>{item.author}</strong>
                <time className="muted" dateTime={item.created}>
                  {new Date(item.created).toLocaleString()}
                </time>
                {!item.system && connected && (
                  <button
                    disabled={busy}
                    onClick={(e) => start(e.currentTarget, item)}
                  >
                    Reply
                  </button>
                )}
              </div>
              {item.system ? (
                <SystemNote text={item.body} />
              ) : (
                <RichText body={item.body} />
              )}
            </div>
          ))}
          {connected && (
            <button disabled={busy} onClick={(e) => start(e.currentTarget)}>
              Add comment
            </button>
          )}
        </>
      )}
      {draft && (
        <Composer
          initial={draft.initial}
          destination={`${project ? `${project.host}/${project.name}` : "Sample session"} · Issue #${draft.issue.number}`}
          cancel={close}
          send={send}
        />
      )}
    </div>
  );
}
