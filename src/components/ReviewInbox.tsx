import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Inbox, X } from "lucide-react";
import type { useProjects } from "../app/useProjects";
import { displayHost } from "../lib/projects";
import { IssueStatus, workflowOf } from "./IssueStatus";

type Model = ReturnType<typeof useProjects>;

export function ReviewInbox({ model }: { model: Model }) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  function dismiss() {
    setOpen(false);
    requestAnimationFrame(() => trigger.current?.focus());
  }
  return (
    <>
      <button
        className="w-full"
        ref={trigger}
        aria-label="Review Inbox"
        aria-haspopup="dialog"
        onClick={() => setOpen(true)}
      >
        <Inbox />
        Review Inbox
        {model.inbox.length > 0 && (
          <small title="Needs review">{model.inbox.length}</small>
        )}
      </button>
      {open && (
        <Queue model={model} dismiss={dismiss} close={() => setOpen(false)} />
      )}
    </>
  );
}

function Queue({
  model,
  dismiss,
  close,
}: {
  model: Model;
  dismiss: () => void;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [query, search] = useState("");
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    dialog.current?.showModal();
    input.current?.focus();
  }, []);
  const sources = new Map<number | string, string>(
    model.showSamples
      ? model.samples.map((p) => [p.repo, p.name] as const)
      : model.saved.map(
          (p) =>
            [
              p.id,
              `${p.alias ? p.alias + " · " : ""}${displayHost(p.host)}/${p.name}`,
            ] as const,
        ),
  );
  const rows = model.inbox.filter((row) =>
    `${sources.get(row.project)} #${row.number} ${row.identifier ?? ""} ${row.title} ${row.reason} ${workflowOf(row).name}`
      .toLowerCase()
      .includes(query.trim().toLowerCase()),
  );
  return createPortal(
    <dialog
      className="connection editor reviewQueue"
      ref={dialog}
      aria-labelledby="inbox-title"
      onCancel={(e) => {
        e.preventDefault();
        dismiss();
      }}
      onKeyDown={(e) => {
        const buttons = Array.from(
          dialog.current!.querySelectorAll<HTMLButtonElement>(".inboxItem"),
        );
        if (!buttons.length) return;
        const index = buttons.indexOf(e.target as HTMLButtonElement);
        if (e.key === "Enter" && e.target === input.current) {
          e.preventDefault();
          buttons[0].click();
        }
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          const next = index + (e.key === "ArrowDown" ? 1 : -1);
          if (next < 0) input.current?.focus();
          else buttons[Math.min(next, buttons.length - 1)].focus();
        }
      }}
    >
      <header id="inbox-title">
        Review Inbox · {model.inbox.length}
        <button className="ml-auto" aria-label="Close inbox" onClick={dismiss}>
          <X />
        </button>
      </header>
      <p>Open an issue to review it. Reading alone keeps it here.</p>
      <input
        ref={input}
        aria-label="Search inbox"
        placeholder="Filter by project, issue, stage or reason"
        value={query}
        onChange={(e) => search(e.target.value)}
      />
      {model.inboxError && (
        <div role="alert">
          Could not refresh the inbox.{" "}
          <button onClick={model.retryInbox}>Retry</button>
        </div>
      )}
      {model.inboxLoading ? (
        <p>Loading inbox…</p>
      ) : (
        !rows.length &&
        !model.inboxError && (
          <p>{query ? "No matching items." : "Nothing needs review."}</p>
        )
      )}
      <div className="scroll mt-3">
        {rows.map((row) => (
          <button
            className="inboxItem"
            key={`${row.project}/${row.issue}`}
            onClick={() => {
              model.openInboxRow(row);
              close();
            }}
          >
            <span className="min-w-0 flex-1">
              <span className="block truncate">{row.title}</span>
              <small className="block wrap-anywhere">
                {sources.get(row.project)} ·{" "}
                {row.identifier ?? `#${row.number}`} · {row.reason}
              </small>
            </span>
            <IssueStatus item={row} />
          </button>
        ))}
      </div>
    </dialog>,
    document.body,
  );
}
