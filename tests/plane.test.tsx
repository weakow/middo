import { afterEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { ProviderConnection } from "../src/components/ProviderConnection";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => true),
}));
HTMLDialogElement.prototype.showModal = function () {
  this.open = true;
};
HTMLDialogElement.prototype.close = function () {
  this.open = false;
  this.dispatchEvent(new Event("close"));
};
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

const cloud = "https://app.plane.so";
const selfHosted = "http://localhost:8090/tools";
const project = {
  id: "10000000-0000-4000-a000-000000000001",
  full_name: "trails/MAP",
  display_name: "Trail Maps",
  private: true,
  archived: false,
  description: null,
};
function discovery(site: string) {
  return {
    host: `plane:${site}/trails`,
    site,
    workspace: "trails",
    account: { id: "00000000-0000-4000-a000-000000000001", login: "reader" },
    repositories: [project],
  };
}

async function open(sessionOnly = false) {
  const user = userEvent.setup();
  const add = vi.fn().mockResolvedValue([]);
  const changed = vi.fn();
  render(
    <ProviderConnection
      provider="Plane"
      sessionOnly={sessionOnly}
      projects={[]}
      add={add}
      connectionChanged={changed}
    />,
  );
  const trigger = screen.getByRole("button", { name: "Plane" });
  trigger.focus();
  await user.keyboard("{Enter}");
  return { user, trigger, add, changed };
}

it("uses the resolved workspace for selection after entering a mixed-case slug", async () => {
  const data = discovery(cloud);
  vi.mocked(invoke).mockResolvedValueOnce(null).mockResolvedValueOnce(data);
  const { user, trigger, add, changed } = await open();
  expect(invoke).toHaveBeenCalledWith("provider_discover", {
    provider: "plane",
  });
  expect(screen.getByLabelText<HTMLInputElement>("Plane site URL").value).toBe(
    cloud,
  );
  expect(document.activeElement).toBe(screen.getByLabelText("Workspace slug"));
  const key = screen.getByLabelText<HTMLInputElement>("Personal access token");
  expect(key.type).toBe("password");
  await user.keyboard("Trails{Tab} example {Enter}");
  expect(key.value).toBe("");
  expect(invoke).toHaveBeenLastCalledWith("provider_connect", {
    provider: "plane",
    site: cloud,
    workspace: "Trails",
    token: "example",
  });
  expect(changed).toHaveBeenCalledWith("Plane", data.host);
  expect(await screen.findByText(cloud + "/trails")).toBeTruthy();
  expect(document.activeElement).toBe(await screen.findByRole("searchbox"));
  expect(add).not.toHaveBeenCalled();
  await user.keyboard("Trail Maps{ArrowDown}");
  expect(document.activeElement).toBe(screen.getByLabelText("trails/MAP"));
  await user.keyboard(" {Control>}{Enter}{/Control}");
  await waitFor(() =>
    expect(add).toHaveBeenCalledWith([
      { host: data.host, remote: project.id, name: project.full_name },
    ]),
  );
  expect(document.activeElement).toBe(trigger);
});

it("requires a fresh key after switching either the site or workspace and disconnects only Plane", async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce(discovery(cloud))
    .mockResolvedValueOnce(discovery(selfHosted))
    .mockResolvedValueOnce(undefined);
  const { user, changed } = await open();
  await user.click(await screen.findByText("Edit connection"));
  const field = screen.getByLabelText<HTMLInputElement>("Plane site URL");
  const slug = screen.getByLabelText<HTMLInputElement>("Workspace slug");
  const key = screen.getByLabelText<HTMLInputElement>("Personal access token");
  expect(slug.value).toBe("trails");
  await user.type(key, "old");
  await user.clear(field);
  await user.type(field, selfHosted);
  expect(key.value).toBe("");
  await user.type(key, "other");
  await user.clear(slug);
  expect(key.value).toBe("");
  await user.keyboard("trails{Tab}example{Enter}");
  expect(invoke).toHaveBeenLastCalledWith("provider_connect", {
    provider: "plane",
    site: selfHosted,
    workspace: "trails",
    token: "example",
  });
  await screen.findByText(selfHosted + "/trails");
  expect(changed).toHaveBeenCalledWith("Plane", discovery(selfHosted).host);
  await user.click(screen.getByText("Disconnect"));
  await user.click(screen.getByText("Remove token"));
  expect(invoke).toHaveBeenLastCalledWith("provider_disconnect", {
    provider: "plane",
  });
  expect(changed).toHaveBeenLastCalledWith("Plane", null);
});

it("keeps the saved workspace available for recovery without revealing its key", async () => {
  vi.mocked(invoke).mockRejectedValueOnce({
    site: selfHosted,
    workspace: "trails",
    message: "Cannot reach Plane.",
  });
  const { user } = await open();
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Cannot reach Plane.",
  );
  await user.click(screen.getByText("Edit connection"));
  expect(screen.getByLabelText<HTMLInputElement>("Plane site URL").value).toBe(
    selfHosted,
  );
  expect(screen.getByLabelText<HTMLInputElement>("Workspace slug").value).toBe(
    "trails",
  );
  expect(
    screen.getByLabelText<HTMLInputElement>("Personal access token").value,
  ).toBe("");
  expect(invoke).toHaveBeenCalledOnce();
});

it("keeps Plane and its credential fields out of browser IPC", async () => {
  vi.mocked(isTauri).mockReturnValue(false);
  await open();
  expect(
    screen.getByRole("dialog", { name: "Plane connection" }).textContent,
  ).toMatch(/on desktop/);
  expect(screen.queryByLabelText("Personal access token")).toBeNull();
  expect(invoke).not.toHaveBeenCalled();
});

it("does not present Cloud as the saved destination when credential access fails", async () => {
  vi.mocked(invoke).mockRejectedValueOnce({
    credentials: "Cannot access credentials.",
  });
  const { user } = await open();
  await screen.findByText("Cannot access credentials.");
  expect(screen.queryByText(cloud)).toBeNull();
  await user.click(screen.getByText("Edit connection"));
  expect(screen.getByLabelText<HTMLInputElement>("Plane site URL").value).toBe(
    "",
  );
  expect(invoke).toHaveBeenCalledOnce();
});

it("uses only a session key for Plane in Middo Local", async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce(discovery(cloud));
  const { user, changed } = await open(true);
  expect(screen.queryByText(/CLI/)).toBeNull();
  expect(screen.getByText(/only until you quit/)).toBeTruthy();
  await user.keyboard("trails{Tab}example");
  await user.click(screen.getByRole("button", { name: "Connect with token" }));
  expect(changed).toHaveBeenCalledWith("Plane", discovery(cloud).host);
  expect(invoke).toHaveBeenLastCalledWith("provider_connect", {
    provider: "plane",
    token: "example",
    site: cloud,
    workspace: "trails",
  });
  await user.click(await screen.findByText("Disconnect"));
  expect(screen.queryByText(/CLI/)).toBeNull();
  expect(screen.getByText(/discard the key/)).toBeTruthy();
});
