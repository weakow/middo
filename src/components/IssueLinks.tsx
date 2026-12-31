import { createContext, useContext, type ReactNode } from "react";
import type { ExtraProps } from "react-markdown";
import {
  providerOf,
  type Destination,
  type Issue,
  type Project,
  type Saved,
} from "../lib/projects";

type Navigation = {
  resolve: (ref: string) => Destination | undefined;
  follow: (target: Destination) => void;
};

export const IssueLinks = createContext<Navigation | null>(null);

// Navigation only: match a known workspace path. Never open, fetch, or send
// credentials to a URL from a description or a comment.
export function referenceResolver(
  project: Project,
  saved: Saved[],
  active?: Saved,
  samples: Project[] = [],
  tasks: Issue[] = [],
) {
  const current = active?.id ?? project.repo;
  const local = new Map(
    project.issues.map((i) => [i.number, i.id ?? i.number]),
  );
  for (const task of tasks) {
    if (task.id && !local.has(task.number)) local.set(task.number, task.id);
  }
  const identifiers = new Map(
    project.issues
      .filter((i) => i.identifier)
      .map((i) => [i.identifier!.toLowerCase(), i.id!]),
  );
  const repos = active
    ? saved
    : samples.map((p) => ({
        id: p.repo,
        name: p.repo,
        host: "github.com",
        remote_id: p.repo,
      }));
  const target = (id: string | number, n: string): Destination | undefined => {
    const number = Number(n);
    if (!Number.isSafeInteger(number) || number <= 0) return;
    if (id !== current) return { project: id, number };
    const issue = local.get(number);
    if (issue !== undefined) return { project: id, issue };
  };
  return (ref: string): Destination | undefined => {
    const short = /^#(\d+)$/.exec(ref);
    if (short) return target(current, short[1]);
    const identifier = identifiers.get(ref.toLowerCase());
    if (identifier) return { project: current, issue: identifier };
    const qualified = /^([\w.-]+(?:\/[\w.-]+)+)#(\d+)$/.exec(ref);
    if (qualified) {
      const repo = repos.find(
        (r) =>
          r.host === (active?.host ?? "github.com") &&
          !r.host.startsWith("plane:") &&
          r.name.toLowerCase() === qualified[1].toLowerCase(),
      );
      return repo && target(repo.id, qualified[2]);
    }
    const url = ref.replace(/(\/-\/work_items\/\d+)\?iid_path=true$/, "$1");
    if (
      !/^https?:\/\//i.test(ref) ||
      /[\\@?%\s]/.test(url) ||
      /\/\.{1,2}\//.test(ref)
    )
      return;
    const path = url.split("#", 1)[0].replace(/\/$/, "");
    for (const r of repos) {
      const provider = providerOf(r.host);
      if (provider === "Plane") {
        const base = `${r.host.slice(6)}/projects/${r.remote_id}/`;
        if (!path.startsWith(base)) continue;
        const id = /^(?:issues|work-items)\/([0-9a-f-]{36})$/i.exec(
          path.slice(base.length),
        )?.[1];
        if (id) return { project: r.id, issue: id.toLowerCase() };
        continue;
      }
      const base =
        provider === "GitHub"
          ? `https://github.com/${r.name}/`
          : `${r.host}/${r.name}/-/`;
      if (
        provider === "GitHub"
          ? !path.toLowerCase().startsWith(base.toLowerCase())
          : !path.startsWith(base)
      )
        continue;
      const match = /^(issues|work_items)\/(\d+)$/.exec(
        path.slice(base.length),
      );
      if (match && (provider !== "GitHub" || match[1] === "issues"))
        return target(r.id, match[2]);
    }
  };
}

type Element = NonNullable<ExtraProps["node"]>;

// Splitting with one capture leaves references at odd indices.
const reference =
  /(?<![\w./@#-])((?:[\w.-]+(?:\/[\w.-]+)+)?#\d+|[A-Za-z][\w-]*-\d+)(?![\w-])/g;

export function SystemNote({ text }: { text: string }) {
  return (
    <p className="muted">
      {text.split(reference).map((part, index) =>
        index % 2 ? (
          <IssueReference key={index} href={part}>
            {part}
          </IssueReference>
        ) : (
          part
        ),
      )}
    </p>
  );
}

// Work on sanitized text nodes, not the Markdown source. In particular, never
// turn code, link labels, or URL fragments into nested interactive controls.
export function linkReferences() {
  function visit(node: Pick<Element, "children">) {
    const next: Element["children"] = [];
    for (const child of node.children) {
      if (
        child.type === "element" &&
        !["a", "code", "pre", "kbd"].includes(child.tagName)
      )
        visit(child);
      if (child.type !== "text") {
        next.push(child);
        continue;
      }
      for (const [index, value] of child.value.split(reference).entries()) {
        if (!value) continue;
        const text = { type: "text" as const, value };
        if (index % 2 === 0) next.push(text);
        else
          next.push({
            type: "element",
            tagName: "a",
            properties: { href: value },
            children: [text],
          });
      }
    }
    node.children = next;
  }
  return visit;
}

export function IssueReference({
  href,
  children,
}: {
  href?: string;
  children?: ReactNode;
}) {
  const navigation = useContext(IssueLinks);
  const target = href && navigation?.resolve(href);
  if (!target || !navigation) return <span>{children}</span>;
  return (
    <button
      role="link"
      className="issueReference"
      onClick={() => navigation.follow(target)}
    >
      {children}
    </button>
  );
}
