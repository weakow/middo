import Markdown from "react-markdown";
import gfm from "remark-gfm";
import sanitize from "rehype-sanitize";
import highlight from "rehype-highlight";
import { Milestone, Copy, Check, Pencil, ArrowLeft } from "lucide-react";
import { useState, type ReactNode, type Ref } from "react";
import type { Issue } from "../lib/projects";
import { IssueStatus } from "./IssueStatus";
import { IssueReference, linkReferences } from "./IssueLinks";
function Code({ children }: { children?: ReactNode }) {
  const [state, set] = useState("Copy code");
  return (
    <div className="relative">
      <pre>{children}</pre>
      <button
        className="copy"
        title={state}
        aria-label={state}
        onClick={async (e) => {
          const code = e.currentTarget.previousElementSibling!.textContent;
          try {
            await navigator.clipboard.writeText(code ?? "");
            set("Copied");
          } catch {
            set("Copy failed");
          }
          setTimeout(() => set("Copy code"), 1800);
        }}
      >
        {state === "Copied" ? (
          <Check />
        ) : state === "Copy failed" ? (
          state
        ) : (
          <Copy />
        )}
      </button>
    </div>
  );
}
export function RichText({ body }: { body: string }) {
  return (
    <div className="markdown">
      <Markdown
        remarkPlugins={[gfm]}
        rehypePlugins={[sanitize, linkReferences, highlight]}
        skipHtml
        components={{
          pre: Code,
          img: ({ alt }) => <span>{alt}</span>,
          a: IssueReference,
        }}
      >
        {body}
      </Markdown>
    </div>
  );
}
export function Reader({
  issue: i,
  children,
  reading,
  review,
  move,
  edit,
  back,
  relations,
  scrollRef,
  task = false,
}: {
  issue: Issue;
  children?: ReactNode;
  reading?: { toggle?: () => void; pending: boolean; error?: string };
  review?: { current: boolean; mark: () => Promise<void> };
  move?: () => void;
  edit?: () => void;
  back?: { label: string; go: () => void };
  relations?: ReactNode;
  scrollRef?: Ref<HTMLDivElement>;
  task?: boolean;
}) {
  const [reviewing, setReviewing] = useState(false);
  const [error, setError] = useState("");
  async function mark() {
    if (!review || reviewing || review.current) return;
    setReviewing(true);
    setError("");
    try {
      await review.mark();
    } catch (e) {
      setError(
        typeof e === "string"
          ? e
          : "Could not reload review status. Reopen the issue.",
      );
    } finally {
      setReviewing(false);
    }
  }
  return (
    <article>
      <div className="bar">
        {back && (
          <button
            title={`Back to ${back.label}`}
            aria-label={`Back to ${back.label}`}
            onClick={back.go}
          >
            <ArrowLeft />
          </button>
        )}
        <IssueStatus item={i} />
        <span className="truncate">
          {i.identifier ?? `${task ? "Task" : "Issue"} #${i.number}`}
        </span>
        {task && <span className="ml-auto">Read-only</span>}
        {edit && (
          <button title="Edit issue" aria-label="Edit issue" onClick={edit}>
            <Pencil />
          </button>
        )}
        {reading?.toggle && (
          <button
            className="ml-auto"
            disabled={reading.pending}
            onClick={reading.toggle}
          >
            {i.unread ? "Mark as read" : "Mark as unread"}
          </button>
        )}
      </div>
      {reading?.error && (
        <p role="alert" className="syncError">
          {reading.error}
        </p>
      )}
      <div className="scroll" ref={scrollRef}>
        <div className="document">
          <h1>{i.title}</h1>
          <div className="author">
            <b>
              {i.author
                .split(" ")
                .map((x) => x[0])
                .join("")}
            </b>
            {i.author}
            <span>
              Updated{" "}
              {new Date(i.updated).toLocaleDateString("en-US", {
                month: "short",
                day: "numeric",
                year: "numeric",
                timeZone: "UTC",
              })}
            </span>
          </div>
          <div className="meta">
            {move ? (
              <button
                onClick={move}
                aria-label="Move to milestone"
                title="Move to milestone (M)"
                aria-keyshortcuts="m"
              >
                <Milestone />
                {i.milestone ?? (i.identifier ? "Ungrouped" : "No Milestone")}
              </button>
            ) : task ? null : (
              <>
                <Milestone />
                {i.milestone ?? (i.identifier ? "Ungrouped" : "No Milestone")}
              </>
            )}
            {i.identifier && !!i.assignees?.length && (
              <span className="muted ml-2">
                Assigned to {i.assignees.join(", ")}
              </span>
            )}
            {i.labels.map((l) => (
              <span key={l.name} className="tag">
                {l.name}
              </span>
            ))}
            {!i.identifier &&
              i.assignees?.map((a) => (
                <span className="tag" key={"@" + a}>
                  @{a}
                </span>
              ))}
            {review && (
              <button
                className="ml-auto"
                title="Local to this device"
                aria-disabled={review.current || reviewing}
                onClick={mark}
              >
                <Check />
                {reviewing
                  ? "Saving…"
                  : review.current
                    ? "Reviewed"
                    : "Mark reviewed"}
              </button>
            )}
          </div>
          {error && <p role="alert">{error}</p>}
          {relations}
          {task && !i.body.trim() ? (
            <p className="muted mt-4">No description.</p>
          ) : (
            <RichText body={i.body} />
          )}
          {children}
        </div>
      </div>
    </article>
  );
}
