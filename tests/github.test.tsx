import { afterEach, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ProviderConnection } from "../src/components/ProviderConnection";
import { github } from "../src/lib/native";

vi.mock(import("../src/lib/native"), async (importOriginal) => {
  const native = await importOriginal();
  const github = {
    discover: vi.fn(),
    retryCredentials: vi.fn(),
    connect: vi.fn(),
    connectCli: vi.fn(),
    disconnect: vi.fn(),
  };
  return {
    ...native,
    desktop: { available: () => true, info: vi.fn() },
    github,
    connections: { ...native.connections, GitHub: github },
  };
});
HTMLDialogElement.prototype.showModal = function () {
  this.open = true;
};
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});
const result = {
  account: { id: 1, login: "sample-dev" },
  repositories: [
    {
      id: 817,
      full_name: "sample-dev/tools",
      private: true,
      archived: false,
      description: null,
    },
  ],
};
async function open(sessionOnly = false) {
  const user = userEvent.setup();
  render(
    <ProviderConnection
      provider="GitHub"
      sessionOnly={sessionOnly}
      projects={[]}
      add={vi.fn()}
      connectionChanged={vi.fn()}
    />,
  );
  await user.click(screen.getByText("GitHub"));
  return user;
}
it("uses the GitHub CLI only on request and matches exact GitHub URLs", async () => {
  vi.mocked(github.discover).mockResolvedValue(null);
  vi.mocked(github.connectCli)
    .mockRejectedValueOnce("CLI unavailable")
    .mockResolvedValue(result);
  const user = await open(true);
  const cli = await screen.findByText("Use GitHub CLI");
  expect(screen.getByText(/reconnect automatically on launch/)).toBeTruthy();
  expect(
    screen.getByText(/pasted token works only until you quit/),
  ).toBeTruthy();
  expect(github.connectCli).not.toHaveBeenCalled();
  await user.click(cli);
  await screen.findByText("CLI unavailable");
  await user.click(screen.getByText("Use GitHub CLI"));
  const search = await screen.findByRole("searchbox");
  expect(document.activeElement).toBe(search);
  await user.paste("https://github.com/sample-dev/tool");
  expect(screen.getByText("No matching repositories.")).toBeTruthy();
  await user.clear(search);
  await user.paste("https://GitHub.com/sample-dev/tools.git/");
  await user.keyboard("{Enter}");
  expect(screen.getByText("1 selected")).toBeTruthy();
  expect(github.connect).not.toHaveBeenCalled();
  await user.click(screen.getByText("Disconnect"));
  expect(screen.getByText(/CLI login will not change/)).toBeTruthy();
  expect(screen.getByText(/stop automatic reconnection/)).toBeTruthy();
  await user.click(screen.getByText("Disconnect"));
  expect(github.disconnect).toHaveBeenCalledOnce();
});

it("clears rejected input, retries and searches discovered repositories", async () => {
  vi.mocked(github.discover).mockResolvedValue(null);
  vi.mocked(github.connect)
    .mockRejectedValueOnce("Token rejected")
    .mockResolvedValue(result);
  const user = await open();
  await user.type(
    await screen.findByLabelText("Personal access token"),
    "example",
  );
  expect(screen.queryByText("Use GitHub CLI")).toBeNull();
  await user.click(screen.getByText("Connect"));
  expect(await screen.findByRole("alert")).toBeTruthy();
  expect(
    (screen.getByLabelText("Personal access token") as HTMLInputElement).value,
  ).toBe("");
  await user.type(screen.getByLabelText("Personal access token"), "retry");
  await user.click(screen.getByText("Connect"));
  expect(await screen.findByText("@sample-dev")).toBeTruthy();
  expect(screen.getByText("sample-dev/tools")).toBeTruthy();
  await user.type(screen.getByRole("searchbox"), "other");
  expect(screen.getByText("No matching repositories.")).toBeTruthy();
});
it("restores a saved connection and confirms local removal", async () => {
  vi.mocked(github.discover).mockResolvedValue(result);
  const user = await open();
  await user.click(await screen.findByText("Disconnect"));
  expect(github.disconnect).not.toHaveBeenCalled();
  await user.click(screen.getByText("Remove token"));
  expect(github.disconnect).toHaveBeenCalledOnce();
  expect(await screen.findByText("Connect")).toBeTruthy();
});
it("allows recovery when a stored credential fails", async () => {
  vi.mocked(github.discover)
    .mockRejectedValueOnce("Expired")
    .mockResolvedValue(result);
  const user = await open();
  await user.click(await screen.findByText("Retry"));
  expect(await screen.findByText("@sample-dev")).toBeTruthy();
  expect(github.retryCredentials).not.toHaveBeenCalled();
});
