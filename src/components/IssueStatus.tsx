import {
  CircleCheck,
  CircleDot,
  CircleMinus,
  CircleSlash,
  Clock3,
  Eye,
} from "lucide-react";
import type { Issue, Workflow } from "../lib/projects";

const icons = {
  open: CircleDot,
  progress: Clock3,
  review: Eye,
  completed: CircleCheck,
  cancelled: CircleSlash,
  closed: CircleMinus,
};

type Item = Pick<Issue, "closed" | "workflow" | "identifier" | "reason">;

export function workflowOf(item: Item): Workflow {
  if (item.workflow) return item.workflow;
  // Older Plane rows keep the state in reason. Inbox reasons describe review, not work.
  const original = item.identifier && !("project" in item) && item.reason;
  return item.closed
    ? { kind: "closed", name: original || "Closed" }
    : { kind: "open", name: original || "Open" };
}

export function IssueStatus({
  item,
  variant = "badge",
}: {
  item: Item;
  variant?: "icon" | "text" | "badge";
}) {
  const { kind, name, label } = workflowOf(item);
  const Icon = icons[kind];
  const state = item.closed ? "Closed" : "Open";
  const description = [
    state,
    name !== state && name,
    label && `Label: ${label}`,
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <span
      className={`issueStatus ${variant}`}
      data-stage={kind}
      title={description}
      aria-hidden={variant === "icon" || undefined}
    >
      {variant !== "text" && <Icon aria-hidden />}
      {variant !== "icon" && (
        <>
          {name !== state && <span className="sr-only">{state} · </span>}
          <span className="truncate">{name}</span>
        </>
      )}
    </span>
  );
}
