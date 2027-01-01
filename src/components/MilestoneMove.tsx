import {
  DndContext,
  DragOverlay,
  PointerSensor,
  pointerWithin,
  useDraggable,
  useDroppable,
  useSensor,
  useSensors,
} from "@dnd-kit/core";
import {
  useEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { providerOf, type Issue, type Saved } from "../lib/projects";
import { IssueStatus } from "./IssueStatus";

export type MoveChoice = { issue: Issue; destination?: string };
type Insertion = { number: number; after: boolean };

export function MilestoneDrag({
  list,
  dragging,
  setDragging,
  drop,
  manual,
  reorder,
  children,
}: {
  list: RefObject<HTMLDivElement | null>;
  dragging?: Issue;
  setDragging: (issue?: Issue) => void;
  drop: (issue: Issue, destination: string) => void;
  manual: boolean;
  reorder: (issue: Issue, insertion: Insertion) => void;
  children: ReactNode;
}) {
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
  );
  const source = useRef<Issue | undefined>(undefined);
  const released = useRef<string | Insertion | undefined>(undefined);
  const marker = useRef<HTMLElement | null>(null);
  function clearMarker() {
    if (marker.current) delete marker.current.dataset.insert;
    marker.current = null;
  }
  useEffect(() => {
    // WebKit can deliver pointerup before the last drag-over render. Hit-test
    // the release itself, including clipping after the list auto-scrolls.
    function hit(e: PointerEvent) {
      const container = list.current;
      const issue = source.current;
      if (!issue || !container || !e.isPrimary) return;
      clearMarker();
      const contains = (node: Element) => {
        const { left, right, top, bottom } = node.getBoundingClientRect();
        return (
          e.clientX >= left &&
          e.clientX < right &&
          e.clientY >= top &&
          e.clientY < bottom
        );
      };
      if (contains(container)) {
        const group = [
          ...container.querySelectorAll<HTMLElement>("[data-group]"),
        ].find(contains);
        if (!group || group.dataset.destination)
          return group?.dataset.destination;
        if (!manual || !group.querySelector(`[data-number="${issue.number}"]`))
          return;
        const row = [
          ...group.querySelectorAll<HTMLElement>(
            `[data-closed="${issue.closed}"]`,
          ),
        ].find(contains);
        if (!row || Number(row.dataset.number) === issue.number) return;
        const bounds = row.getBoundingClientRect();
        const after = e.clientY >= bounds.top + bounds.height / 2;
        marker.current = row;
        row.dataset.insert = after ? "after" : "before";
        return { number: Number(row.dataset.number), after };
      }
    }
    function release(e: PointerEvent) {
      released.current = hit(e);
    }
    window.addEventListener("pointermove", hit, true);
    window.addEventListener("pointerup", release, true);
    return () => {
      clearMarker();
      window.removeEventListener("pointermove", hit, true);
      window.removeEventListener("pointerup", release, true);
    };
  }, [list, manual]);
  return (
    <DndContext
      sensors={sensors}
      collisionDetection={(args) => {
        const rect = list.current?.getBoundingClientRect();
        const point = args.pointerCoordinates;
        if (!rect || !point || point.y < rect.top || point.y > rect.bottom)
          return [];
        return pointerWithin(args);
      }}
      onDragStart={({ active }) => {
        source.current = active.data.current?.issue;
        released.current = undefined;
        setDragging(source.current);
      }}
      onDragCancel={() => {
        clearMarker();
        source.current = undefined;
        setDragging();
      }}
      onDragEnd={() => {
        clearMarker();
        const issue = source.current;
        source.current = undefined;
        setDragging();
        if (!issue || !released.current) return;
        if (typeof released.current === "string") drop(issue, released.current);
        else reorder(issue, released.current);
      }}
    >
      <div className="scroll" ref={list}>
        {children}
      </div>
      {createPortal(
        <DragOverlay dropAnimation={null}>
          {dragging && (
            <div className="issueGhost truncate">
              {dragging.identifier ?? `#${dragging.number}`} · {dragging.title}
            </div>
          )}
        </DragOverlay>,
        document.body,
      )}
    </DndContext>
  );
}

export function DropGroup({
  id,
  disabled,
  children,
}: {
  id: string;
  disabled: boolean;
  children: ReactNode;
}) {
  const { setNodeRef, isOver } = useDroppable({ id, disabled });
  return (
    <div
      ref={setNodeRef}
      data-group={id}
      data-destination={disabled ? undefined : id}
      className={isOver && !disabled ? "dropTarget" : undefined}
    >
      {children}
    </div>
  );
}

export function DraggableIssue({
  issue: i,
  selected,
  enabled,
  manual,
  onClick,
}: {
  issue: Issue;
  selected: boolean;
  enabled: boolean;
  manual: boolean;
  onClick: () => void;
}) {
  const { setNodeRef, listeners, isDragging } = useDraggable({
    id: i.id ?? i.number,
    data: { issue: i },
    disabled: !enabled && !manual,
  });
  const labels = i.labels.filter((l) => l.name !== i.workflow?.label);
  return (
    <button
      className="issue"
      ref={setNodeRef}
      {...listeners}
      title={
        manual
          ? `Drag to reorder or use Option/Alt + ↑/↓${enabled ? " · M to move" : ""}`
          : enabled
            ? "Drag to a milestone or press M"
            : undefined
      }
      data-closed={String(i.closed)}
      data-number={i.number}
      data-dragging={isDragging || undefined}
      aria-current={selected}
      onClick={onClick}
    >
      <IssueStatus item={i} variant="icon" />
      <span className="min-w-0 flex-1">
        <span className="line-clamp-2">{i.title}</span>
        <small>
          <span className="issueNumber truncate">
            {i.identifier ?? `#${i.number}`}
          </span>
          <IssueStatus item={i} variant="text" />
          {labels.length > 0 && (
            <span className="issueLabels truncate">
              {labels.map((l) => l.name).join(", ")}
            </span>
          )}
          <time className="ml-auto">
            {new Date(i.updated).toLocaleDateString("en-US", {
              month: "short",
              day: "numeric",
              timeZone: "UTC",
            })}
          </time>
        </small>
      </span>
      {i.unread && <em aria-label="Unread" />}
    </button>
  );
}

export function MoveDialog({
  choice,
  groups,
  project,
  cancel,
  move,
}: {
  choice: MoveChoice;
  groups: { id: string; name: string; items: Issue[] }[];
  project?: Saved;
  cancel: () => void;
  move: (issue: Issue, destination: string) => Promise<void>;
}) {
  const { issue } = choice;
  const [destination, choose] = useState(choice.destination ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  const targets = groups.filter(
    (g) => !g.items.some((i) => i.number === issue.number),
  );
  const valid = targets.some((g) => g.id === destination);
  async function submit() {
    if (!valid || busy || error) return;
    setBusy(true);
    try {
      await move(issue, destination);
    } catch (e) {
      setError(
        typeof e === "string"
          ? e
          : "Move could not be confirmed. Refresh the project.",
      );
      setBusy(false);
    }
  }
  return createPortal(
    <dialog
      ref={dialog}
      className="connection moveDialog"
      aria-labelledby="move-title"
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) cancel();
      }}
    >
      <header id="move-title">Move issue #{issue.number}</header>
      <p className="wrap-anywhere">
        <strong>{issue.title}</strong>
        <br />
        From {issue.milestone ?? "No Milestone"}
      </p>
      <label>
        Destination milestone
        <select
          value={destination}
          disabled={busy || !!error}
          onChange={(e) => choose(e.target.value)}
        >
          <option value="" disabled>
            Choose a milestone
          </option>
          {targets.map((g) => (
            <option value={g.id} key={g.id}>
              {g.name}
            </option>
          ))}
        </select>
      </label>
      <p className="wrap-anywhere">
        {project
          ? `This updates ${project.name} on ${providerOf(project.host)} (${project.host}).`
          : "This changes the sample only for this session."}
      </p>
      {error && <p role="alert">{error}</p>}
      <div className="actions">
        <button disabled={busy} onClick={cancel}>
          {error ? "Close" : "Cancel"}
        </button>
        {!error && (
          <button
            className="primary"
            disabled={!valid || busy}
            onClick={submit}
          >
            {busy ? "Moving…" : "Move issue"}
          </button>
        )}
      </div>
    </dialog>,
    document.body,
  );
}
