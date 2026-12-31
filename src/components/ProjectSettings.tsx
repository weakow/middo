import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  ArrowUp,
  ArrowDown,
  FolderOpen,
  Terminal,
  Copy,
  CodeXml,
  X,
  FolderGit2,
} from "lucide-react";
import { APP_NAME } from "../lib/native";
import {
  workspace,
  displayHost,
  type Folder,
  type ProjectChange,
  type Saved,
} from "../lib/projects";

type Props = {
  project: Saved;
  index: number;
  count: number;
  change: (id: number, action: ProjectChange) => Promise<void>;
  link: (id: number, remote: string) => Promise<void>;
  close: () => void;
};
export function ProjectSettings({
  project: p,
  index,
  count,
  change,
  link,
  close,
}: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [alias, rename] = useState(p.alias ?? "");
  const [folder, preview] = useState<Folder | null>(null);
  const [remote, choose] = useState("");
  const [confirm, ask] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, fail] = useState("");
  const [notice, report] = useState("");
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  async function run(task: () => Promise<void>, message = "") {
    setBusy(true);
    fail("");
    report("");
    try {
      await task();
      report(message);
    } catch (e) {
      fail(
        typeof e === "string"
          ? e
          : "Could not complete this action. Try again.",
      );
    } finally {
      setBusy(false);
    }
  }
  function update(action: ProjectChange, message: string) {
    void run(() => change(p.id, action), message);
  }
  function pick() {
    void run(async () => {
      const result = await workspace.choose(p.id);
      preview(result);
      choose(
        result?.remotes.length === 1 && result.remotes[0].matches
          ? result.remotes[0].name
          : "",
      );
    });
  }
  return createPortal(
    <dialog
      className="connection projectSettings"
      ref={dialog}
      aria-labelledby="settingsTitle"
      onCancel={(e) => {
        if (busy) e.preventDefault();
      }}
      onClose={close}
    >
      <header>
        <FolderGit2 />
        <h2 id="settingsTitle">
          {confirm ? "Remove project?" : "Project settings"}
        </h2>
        <button
          type="button"
          className="ml-auto"
          aria-label="Close settings"
          disabled={busy}
          onClick={() => dialog.current?.close()}
        >
          <X />
        </button>
      </header>
      <p>
        {p.name}
        <br />
        {displayHost(p.host)}
      </p>
      <fieldset disabled={busy}>
        {confirm ? (
          <>
            <p>
              Remove this project from {APP_NAME} and clear its cached issues,
              milestones, display name and folder link? Read history is kept for
              re-adding. Your files and remote project stay untouched.
            </p>
            <div className="actions">
              <button
                onClick={() => {
                  ask(false);
                  fail("");
                }}
              >
                Cancel
              </button>
              <button
                className="danger"
                onClick={() => update({ kind: "remove" }, "")}
              >
                Remove from {APP_NAME}
              </button>
            </div>
          </>
        ) : (
          <>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                rename(alias.trim());
                update({ kind: "rename", alias }, "Display name saved.");
              }}
            >
              <label>
                Display name
                <input
                  maxLength={80}
                  placeholder={p.name}
                  value={alias}
                  onChange={(e) => rename(e.target.value)}
                />
              </label>
              <button className="primary" disabled={alias === (p.alias ?? "")}>
                Save
              </button>
            </form>
            <div className="settingRow">
              <small>
                Position {index + 1} of {count}
              </small>
              <button
                className="ml-auto"
                disabled={index === 0}
                onClick={() => update({ kind: "up" }, "Moved up.")}
              >
                <ArrowUp />
                Move up
              </button>
              <button
                disabled={index === count - 1}
                onClick={() => update({ kind: "down" }, "Moved down.")}
              >
                <ArrowDown />
                Move down
              </button>
            </div>
            {p.host === "github.com" && (
              <div className="localFolder">
                <strong>Local repository</strong>
                {folder ? (
                  <>
                    <p>{folder.path}</p>
                    {folder.remotes.some((r) => r.matches) ? (
                      <label>
                        Git remote
                        <select
                          value={remote}
                          onChange={(e) => choose(e.target.value)}
                        >
                          <option value="">Choose a matching remote</option>
                          {folder.remotes.map((r) => (
                            <option
                              key={r.name}
                              value={r.name}
                              disabled={!r.matches}
                            >
                              {r.name}
                              {!r.matches && " · Different repository"}
                            </option>
                          ))}
                        </select>
                      </label>
                    ) : (
                      <p role="alert">
                        No GitHub remote matches {p.name}. Choose another
                        checkout.
                      </p>
                    )}
                    <div className="actions">
                      <button onClick={() => preview(null)}>Cancel</button>
                      <button onClick={pick}>Choose another</button>
                      <button
                        className="primary"
                        disabled={!remote}
                        onClick={() =>
                          run(async () => {
                            preview(null);
                            await link(p.id, remote);
                          }, "Folder linked.")
                        }
                      >
                        Link folder
                      </button>
                    </div>
                  </>
                ) : p.directory ? (
                  <>
                    <p>
                      {p.directory}
                      <br />
                      Remote · {p.remote}
                    </p>
                    <div className="settingRow">
                      <button
                        onClick={() =>
                          run(() => workspace.open(p.id, "reveal"))
                        }
                      >
                        <FolderOpen />
                        Reveal
                      </button>
                      <button
                        onClick={() =>
                          run(() => workspace.open(p.id, "terminal"))
                        }
                      >
                        <Terminal />
                        Terminal
                      </button>
                      <button
                        onClick={() =>
                          run(() => workspace.open(p.id, "editor"))
                        }
                      >
                        <CodeXml />
                        VS Code
                      </button>
                      <button
                        onClick={() =>
                          run(
                            () => navigator.clipboard.writeText(p.directory!),
                            "Path copied.",
                          )
                        }
                      >
                        <Copy />
                        Copy path
                      </button>
                    </div>
                    <div className="settingRow">
                      <button onClick={pick}>Change folder</button>
                      <button
                        onClick={() =>
                          update(
                            { kind: "unlink" },
                            "Folder unlinked. Local files are unchanged.",
                          )
                        }
                      >
                        Unlink folder
                      </button>
                    </div>
                  </>
                ) : (
                  <>
                    <p>
                      Optionally link a checkout on this device to open it from
                      {APP_NAME}. Choose the repository root.
                    </p>
                    <button className="primary" onClick={pick}>
                      Choose folder…
                    </button>
                  </>
                )}
              </div>
            )}
            <div className="settingRow">
              <button
                className="danger"
                onClick={() => {
                  ask(true);
                  fail("");
                  report("");
                }}
              >
                Remove project…
              </button>
              <button
                className="ml-auto"
                onClick={() => dialog.current?.close()}
              >
                Done
              </button>
            </div>
          </>
        )}
      </fieldset>
      {error && <p role="alert">{error}</p>}
      <small role="status">{busy ? "Working…" : notice}</small>
    </dialog>,
    document.body,
  );
}
