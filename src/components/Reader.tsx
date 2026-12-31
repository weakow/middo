import Markdown from "react-markdown";
import gfm from "remark-gfm";
import sanitize from "rehype-sanitize";
import highlight from "rehype-highlight";
import {
  CircleCheck,
  CircleDot,
  Milestone,
  Copy,
  Check,
  Pencil,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import type { Issue } from "../lib/projects";
export function Status({ closed }: { closed: boolean }) {
  const Icon = closed ? CircleCheck : CircleDot;
  return (
    <Icon
      aria-label={closed ? "Closed" : "Open"}
      className={closed ? "closed" : "open"}
    />
  );
}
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
        rehypePlugins={[sanitize, highlight]}
        skipHtml
        components={{
          pre: Code,
          img: ({ alt }) => <span>{alt}</span>,
          a: ({ children }) => <span>{children}</span>,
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
}: {
  issue: Issue;
  children?: ReactNode;
  reading?: { toggle?: () => void; pending: boolean; error?: string };
  review?: { current: boolean; mark: () => Promise<void> };
  move?: () => void;
  edit?: () => void;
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
        <span className="flex items-center gap-2">
          <Status closed={i.closed} />
          {i.closed ? "Closed" : "Open"}
        </span>
        <span className="muted">/</span> {i.identifier ?? `Issue #${i.number}`}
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
      <div className="scroll">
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
            ) : (
              <>
                <Milestone />
                {i.milestone ?? (i.identifier ? "Ungrouped" : "No Milestone")}
              </>
            )}
            {i.identifier && i.reason && (
              <span className="tag">{i.reason}</span>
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
          <RichText body={i.body} />
          {children}
        </div>
      </div>
    </article>
  );
}
