import { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { workspace, type Issue, type RemoteId } from "../lib/projects";

type Displayed = { project: number; issue: RemoteId; revision: string };
type Action = Displayed & { read: boolean };

export function useReading(
  project: number | undefined,
  selected: Issue | undefined,
) {
  const client = useQueryClient();
  const [visit, setVisit] = useState<Displayed>();
  const { mutate, isPending, error, reset } = useMutation({
    networkMode: "always",
    mutationFn: (action: Action) => workspace.setRead(action),
    onSettled: async (_, __, action) => {
      await Promise.all([
        client.invalidateQueries({ queryKey: ["cached", action.project] }),
        client.invalidateQueries({ queryKey: ["projects"] }),
      ]);
    },
  });
  const issue = selected?.id;
  const revision = selected?.revision;
  const unread = selected?.unread;
  useEffect(() => {
    reset();
  }, [issue, revision, reset]);
  useEffect(() => {
    if (!visit) return;
    if (visit.issue !== issue || visit.revision !== revision || !unread) {
      setVisit(undefined);
      return;
    }
    const target = visit;
    let timer: number | undefined;
    function cancel() {
      window.clearTimeout(timer);
    }
    function schedule() {
      cancel();
      if (document.hidden || !document.hasFocus()) return;
      timer = window.setTimeout(() => {
        if (
          document.hidden ||
          !document.hasFocus() ||
          document.querySelector("dialog[open], [role=menu]")
        )
          return;
        setVisit(undefined);
        mutate({ ...target, read: true });
      }, 1000);
    }
    schedule();
    window.addEventListener("blur", cancel);
    window.addEventListener("focus", schedule);
    document.addEventListener("visibilitychange", schedule);
    return () => {
      cancel();
      window.removeEventListener("blur", cancel);
      window.removeEventListener("focus", schedule);
      document.removeEventListener("visibilitychange", schedule);
    };
  }, [visit, issue, revision, unread, mutate]);
  return {
    open: (i: Issue) =>
      setVisit(
        project && i.id && i.revision && i.unread
          ? { project, issue: i.id, revision: i.revision }
          : undefined,
      ),
    error:
      typeof error === "string"
        ? error
        : error
          ? "Could not save reading state."
          : undefined,
    pending: isPending,
    toggle:
      project && issue && revision
        ? () => {
            setVisit(undefined);
            mutate({ project, issue, revision, read: !!unread });
          }
        : undefined,
  };
}
