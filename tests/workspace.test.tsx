import { afterEach, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { App } from "../src/app/App";
import { usePreferences } from "../src/app/preferences";
vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    unobserve() {}
    disconnect() {}
  },
);
Element.prototype.hasPointerCapture = () => false;
Element.prototype.scrollIntoView = () => {};
HTMLDialogElement.prototype.showModal = function () {
  this.open = true;
};
HTMLDialogElement.prototype.close = function () {
  this.open = false;
  this.dispatchEvent(new Event("close"));
};
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  usePreferences.setState({ collapsed: {}, theme: "System", sorts: {} });
});
async function showAllIssues(user = userEvent.setup()) {
  screen.getByLabelText("Filter issues").focus();
  await user.keyboard("{Enter}");
  await user.click(await screen.findByRole("menuitemradio", { name: "All" }));
}
it("defaults to non-closed issues each time a project opens", async () => {
  const user = userEvent.setup();
  render(<App />);
  const expectOpen = () => {
    expect(screen.getByLabelText("Filter issues").textContent).toBe("Open");
    expect(document.querySelector('.issue[data-closed="true"]')).toBeNull();
  };
  expectOpen();
  expect(screen.queryByRole("button", { name: /Sharing/ })).toBeNull();
  expect(screen.getByRole("button", { name: /In Progress/ })).toBeTruthy();
  expect(screen.getByRole("button", { name: /In Review/ })).toBeTruthy();
  expect(screen.getByRole("button", { name: /2\/5 closed 40%/ })).toBeTruthy();
  await user.click(screen.getByRole("button", { name: /Editor polish/ }));
  await showAllIssues(user);
  expect(screen.getByRole("button", { name: /Cache recent/ })).toBeTruthy();
  await user.click(screen.getByText("Beacon"));
  expectOpen();
  await user.click(screen.getByText("Atlas"));
  expectOpen();
  expect(
    screen.getByRole("button", { name: /Editor polish/, expanded: false }),
  ).toBeTruthy();
});
it("renders GFM and navigates issues and projects", async () => {
  const user = userEvent.setup();
  render(<App />);
  expect(screen.getByRole("table")).toBeTruthy();
  expect(screen.getAllByRole("checkbox")).toHaveLength(4);
  await user.keyboard("{ArrowDown}");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(
    /pending changes/,
  );
  await user.click(screen.getByText("Beacon"));
  expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(
    /Group alerts/,
  );
  await showAllIssues(user);
  expect(screen.getByText("No issues")).toBeTruthy();
});
it("keeps branding out of the sidebar but retains the title and dialog name", async () => {
  const user = userEvent.setup();
  render(<App />);
  expect(document.title).toBe("Middo");
  const sidebar = screen.getByRole("complementary");
  expect(sidebar.textContent).not.toContain(document.title);
  expect(sidebar.querySelector("img")).toBeNull();
  expect(within(sidebar).getByText("Sample projects")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "GitHub" }));
  expect(screen.getByRole("dialog").textContent).toContain(
    `Open ${document.title} on desktop`,
  );
});
it("searches collapsed groups without changing saved expansion", async () => {
  const user = userEvent.setup();
  render(<App />);
  await showAllIssues(user);
  const group = () => screen.getByText(/Sharing/);
  expect(group().getAttribute("aria-expanded")).toBe("false");
  await user.keyboard("/#227");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(
    /Expire/,
  );
  await user.keyboard("{Escape}");
  expect(group().getAttribute("aria-expanded")).toBe("false");
  await user.click(group());
  expect(group().getAttribute("aria-expanded")).toBe("true");
});
it("filters by state and changes appearance", async () => {
  const user = userEvent.setup();
  render(<App />);
  screen.getByLabelText("Filter issues").focus();
  await user.keyboard("{Enter}");
  await user.click(
    await screen.findByRole("menuitemradio", { name: "Closed" }),
  );
  const rows = document.querySelectorAll("button.issue");
  expect(rows.length).toBeGreaterThan(0);
  for (const row of rows) expect(row.getAttribute("data-closed")).toBe("true");
  expect(screen.getByText("Not planned")).toBeTruthy();
  const appearance = screen.getByLabelText("Appearance");
  const selected = screen.getByRole("heading", { level: 1 });
  appearance.focus();
  for (const name of ["Dark", "Light", "System"]) {
    await user.keyboard("{Enter}");
    const choice = await screen.findByRole("menuitemradio", { name });
    await user.click(choice);
    expect(document.documentElement.dataset.theme).toBe(name);
    expect(screen.getByRole("heading", { level: 1 })).toBe(selected);
    await waitFor(() => expect(document.activeElement).toBe(appearance));
  }
});

import { Reader } from "../src/components/Reader";
import { projects } from "../src/fixtures/projects";
it("keeps embedded HTML, links and remote images inert", () => {
  const { container } = render(
    <Reader
      issue={{
        ...projects[0].issues[0],
        body: "<script>alert(1)</script>\n\n![private](https://example.org/pixel) [click](javascript:alert(1))",
      }}
    />,
  );
  expect(container.querySelector("img,script,a")).toBeNull();
  expect(screen.getByText("private")).toBeTruthy();
});

import { desktop, github, gitlab, plane } from "../src/lib/native";
import { workspace, type Saved } from "../src/lib/projects";
import { waitFor } from "@testing-library/react";

it("shows stages independently from unread, local review and the closed count", async () => {
  const user = userEvent.setup();
  render(<App />);
  await showAllIssues(user);
  const reader = () => within(screen.getByRole("article"));
  const stage = (number: number) =>
    within(
      document.querySelector<HTMLElement>(`.issue[data-number="${number}"]`)!,
    );
  expect(stage(248).getByText("Open")).toBeTruthy();
  expect(stage(246).getByText("In Progress")).toBeTruthy();
  expect(stage(243).getByText("In Review")).toBeTruthy();
  expect(stage(239).getByText("Completed")).toBeTruthy();
  expect(stage(237).getByText("Not planned")).toBeTruthy();
  expect(
    screen.getByText(/Offline mode/, { selector: ".groupTitle" }).textContent,
  ).toContain("2/5 closed");
  screen.getByRole("button", { name: /Resume uploads/ }).focus();
  await user.keyboard("{ArrowDown}{ArrowDown}");
  expect(reader().getByText("In Review")).toBeTruthy();
  expect(
    reader().getByTitle("Open · In Review · Label: status::in review"),
  ).toBeTruthy();
  await user.click(screen.getByText("Mark reviewed"));
  expect(reader().getByText("Reviewed")).toBeTruthy();
  expect(stage(243).getByLabelText("Unread")).toBeTruthy();
  expect(stage(243).getByText("In Review")).toBeTruthy();
  await user.keyboard("/not planned");
  expect(reader().getByTitle("Closed · Not planned")).toBeTruthy();
  expect(stage(237).getByText("Not planned")).toBeTruthy();
  await user.keyboard("{Escape}");
  await user.click(screen.getByLabelText("Review Inbox"));
  await user.keyboard("in progress");
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByText("In Progress")).toBeTruthy();
  expect(dialog.getByText(/#246 · New/)).toBeTruthy();
  await user.keyboard("{Enter}");
  await waitFor(() =>
    expect(document.activeElement?.getAttribute("data-number")).toBe("246"),
  );
  expect(
    reader().getByTitle("Open · In Progress · Label: In Progress"),
  ).toBeTruthy();
});

it("recomputes sample workflow hints on edits without changing local review", async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.click(screen.getByText("Mark reviewed"));
  const edit = async (label: string) => {
    await user.click(screen.getByLabelText("Edit issue"));
    await user.type(screen.getByLabelText("Labels"), `{Enter}${label}`);
    await user.click(screen.getByText("Save changes"));
  };
  await edit("状态::进行中");
  expect(
    within(document.querySelector<HTMLElement>("article .bar")!).getByText(
      "In Progress",
    ),
  ).toBeTruthy();
  await edit("status:in-review");
  expect(within(screen.getByRole("article")).getByText("Open")).toBeTruthy();
  expect(screen.getByText("Reviewed")).toBeTruthy();
});

it("filters by stage without changing milestone totals or the open/closed partition", async () => {
  const user = userEvent.setup();
  render(<App />);
  const filter = screen.getByLabelText("Filter issues");
  const choose = async (name: string) => {
    filter.focus();
    await user.keyboard("{Enter}");
    await user.click(await screen.findByRole("menuitemradio", { name }));
    await waitFor(() => expect(document.activeElement).toBe(filter));
  };
  await choose("In Review");
  expect(document.querySelectorAll(".issue")).toHaveLength(1);
  expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(
    /Draft disappears/,
  );
  expect(screen.getByRole("button", { name: /2\/5 closed 40%/ })).toBeTruthy();
  await choose("Open");
  expect(
    screen.getByRole("button", { name: /pending changes.*In Progress/ }),
  ).toBeTruthy();
  expect(
    screen.getByRole("button", { name: /Draft disappears.*In Review/ }),
  ).toBeTruthy();
  await choose("Completed");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(
    /Cache recent/,
  );
  expect(screen.queryByText("Not planned")).toBeNull();
  await choose("In Review");
  await user.click(screen.getByLabelText("Edit issue"));
  await user.clear(screen.getByLabelText("Labels"));
  await user.click(screen.getByText("Save changes"));
  expect(
    within(screen.getByTestId("issues")).getByText("No matching issues"),
  ).toBeTruthy();
  await waitFor(() => expect(document.activeElement).toBe(filter));
  await choose("All");
  expect(
    screen.getByRole("button", { name: /Draft disappears.*Open/ }),
  ).toBeTruthy();
});

it("edits sample details without writing to a provider and cancels safely", async () => {
  const user = userEvent.setup();
  const edit = vi.spyOn(workspace, "edit");
  render(<App />);
  await user.click(screen.getByLabelText("Edit issue"));
  await user.clear(screen.getByLabelText("Title"));
  expect(
    screen.getByRole<HTMLButtonElement>("button", { name: "Save changes" })
      .disabled,
  ).toBe(true);
  await user.click(screen.getByText("Cancel"));
  await user.click(screen.getByLabelText("Edit issue"));
  await user.type(screen.getByLabelText("Title"), " revised");
  await user.clear(screen.getByLabelText("Description"));
  await user.type(screen.getByLabelText("Description"), "**new note**");
  await user.type(screen.getByLabelText("Labels"), "{Enter}plan");
  await user.type(screen.getByLabelText("Assignees"), "@alex");
  await user.click(screen.getByText("Save changes"));
  expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(
    /revised$/,
  );
  expect(screen.getByText("new note").tagName).toBe("STRONG");
  expect(screen.getByText("@alex")).toBeTruthy();
  expect(screen.getByText("plan")).toBeTruthy();
  expect(edit).not.toHaveBeenCalled();
});

it("creates a sample issue under a collapsed milestone and reveals it outside search", async () => {
  const user = userEvent.setup();
  const send = vi.spyOn(workspace, "create");
  render(<App />);
  await user.keyboard("/no-such-title");
  const button = screen.getByLabelText("New issue");
  button.focus();
  await user.keyboard("{Enter}");
  await user.click(screen.getByText("Cancel"));
  expect(screen.queryByRole("dialog")).toBeNull();
  await user.click(button);
  await user.type(screen.getByLabelText("Title"), "Add a map");
  await user.selectOptions(
    screen.getByLabelText("Milestone"),
    projects[0].milestones[2].name,
  );
  await user.click(screen.getByText("Create issue"));
  await screen.findByRole("heading", { name: "Add a map" });
  expect(screen.getByLabelText("Filter issues").textContent).toBe("Open");
  expect(document.activeElement?.textContent).toContain("Add a map");
  expect(screen.getByLabelText("Move to milestone").textContent).toContain(
    "Sharing",
  );
  expect(send).not.toHaveBeenCalled();
});

it("preserves the draft and blocks duplicate posts after an uncertain creation in an empty project", async () => {
  mockDesktop();
  const user = userEvent.setup();
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 1,
      name: "org/maps",
      host: "github.com",
      remote_id: 817,
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [],
    milestones: [],
  });
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  const send = vi
    .spyOn(workspace, "create")
    .mockRejectedValue("Could not confirm the change.");
  render(<App />);
  await screen.findByText(/Updated /);
  await user.click(screen.getByLabelText("New issue"));
  await user.type(screen.getByLabelText("Title"), "First issue");
  const submit = screen.getByText<HTMLButtonElement>("Create issue");
  await user.click(submit);
  await screen.findByRole("alert");
  expect(screen.getByDisplayValue("First issue")).toBeTruthy();
  expect(submit.disabled).toBe(true);
  expect(send).toHaveBeenCalledWith(
    1,
    { title: "First issue", body: "", labels: [], assignees: [] },
    null,
  );
  expect(send).toHaveBeenCalledTimes(1);
});

it("manages sample releases without changing issue state or writing remotely", async () => {
  const user = userEvent.setup();
  const save = vi.spyOn(workspace, "saveMilestone");
  render(<App />);
  await showAllIssues(user);
  const button = screen.getByLabelText("Manage milestones");
  button.focus();
  await user.keyboard("{Enter}");
  await user.type(screen.getByLabelText("Title"), "New cycle");
  fireEvent.change(screen.getByLabelText("Due date"), {
    target: { value: "2027-01-21" },
  });
  await user.click(screen.getByText("Create milestone"));
  expect(screen.getByText("New cycle")).toBeTruthy();
  await waitFor(() => expect(document.activeElement).toBe(button));
  await user.click(button);
  await user.selectOptions(
    screen.getByLabelText("Choose milestone"),
    projects[0].milestones[0].name,
  );
  await user.clear(screen.getByLabelText("Title"));
  await user.type(screen.getByLabelText("Title"), "Renamed");
  await user.click(screen.getByText("Save changes"));
  expect(screen.getByLabelText("Move to milestone").textContent).toBe(
    "Renamed",
  );
  for (const action of ["Close milestone", "Reopen milestone"]) {
    await user.click(button);
    await user.selectOptions(
      screen.getByLabelText("Choose milestone"),
      "Renamed",
    );
    await user.click(
      within(screen.getByRole("dialog")).getByLabelText("Closed"),
    );
    await user.click(screen.getByText(action));
  }
  const group = screen.getByText("Renamed", { selector: ".groupTitle" });
  expect(group.textContent).toContain("2/5");
  expect(save).not.toHaveBeenCalled();
});

it("shows inherited GitLab milestones without edit actions", async () => {
  mockDesktop();
  const user = userEvent.setup();
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 1,
      name: "org/maps",
      host: "https://git.test",
      remote_id: 817,
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [],
    milestones: [{ id: 18, name: "Shared", closed: false, inherited: true }],
  });
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  render(<App />);
  await screen.findByText(/Updated /);
  await user.click(screen.getByLabelText("Manage milestones"));
  await user.selectOptions(screen.getByLabelText("Choose milestone"), "18");
  expect(screen.getByText(/Inherited milestones are read-only/)).toBeTruthy();
  expect(screen.getByLabelText("Title").matches(":disabled")).toBe(true);
  expect(screen.queryByText("Save changes")).toBeNull();
});

it("quotes a sample comment and keeps replies separate from other issues", async () => {
  const user = userEvent.setup();
  const send = vi.spyOn(workspace, "comment");
  render(<App />);
  await user.click(screen.getByText("Comments and activity"));
  expect(screen.getByText(/added this to/)).toBeTruthy();
  const reply = screen.getByText("Reply");
  reply.focus();
  await user.keyboard("{Enter}");
  const draft = screen.getByLabelText<HTMLTextAreaElement>("Comment");
  expect(document.activeElement).toBe(draft);
  expect(draft.value).toContain("> Maya Chen:");
  await user.keyboard("Yes, on restart.");
  await user.click(screen.getByText("Post comment"));
  await screen.findByText("Yes, on restart.");
  await waitFor(() => expect(document.activeElement).toBe(reply));
  await user.keyboard("{ArrowDown}");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toContain(
    "pending changes",
  );
  const activity = screen.getByText("Comments and activity");
  activity.focus();
  await user.keyboard("{Enter}");
  expect(screen.getByText("No activity yet.")).toBeTruthy();
  expect(document.activeElement).toBe(activity);
  await user.keyboard("{ArrowUp}");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toContain(
    "Resume uploads",
  );
  await user.click(screen.getByText("Comments and activity"));
  expect(screen.getByText("Yes, on restart.")).toBeTruthy();
  expect(send).not.toHaveBeenCalled();
});

it("keeps cached activity inert on failure and binds comments to the displayed revision", async () => {
  mockDesktop();
  const user = userEvent.setup();
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 1,
      name: "org/maps",
      host: "github.com",
      remote_id: 817,
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [
      {
        ...projects[0].issues[0],
        id: 92,
        revision: "read:v1:test",
        unread: false,
        milestone_id: null,
        milestone: undefined,
      },
    ],
    milestones: [],
  });
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  vi.spyOn(workspace, "cachedActivity").mockResolvedValue([
    {
      author: "Alex",
      key: "n:1",
      body: "![hidden](https://example.test/test) [link](javascript:evil())",
      system: false,
      created: "2026-06-01",
    },
  ]);
  const refresh = vi
    .spyOn(workspace, "refreshActivity")
    .mockRejectedValue("Network unavailable.");
  const send = vi
    .spyOn(workspace, "comment")
    .mockRejectedValue("Change accepted. Check activity.");
  render(<App />);
  await screen.findByText("Comments and activity");
  expect(refresh).not.toHaveBeenCalled();
  await user.click(screen.getByText("Comments and activity"));
  await screen.findByText(/Showing cached/);
  expect(document.querySelector(".entry img,.entry a")).toBeNull();
  await user.click(screen.getByText("Add comment"));
  await user.type(screen.getByLabelText("Comment"), "A draft");
  const post = screen.getByText<HTMLButtonElement>("Post comment");
  await user.click(post);
  await screen.findByText(/Change accepted/);
  expect(send).toHaveBeenCalledWith(
    { project: 1, issue: 92, revision: "read:v1:test" },
    "A draft",
  );
  expect(post.disabled).toBe(true);
  expect(screen.getByDisplayValue("A draft")).toBeTruthy();
});

it("opens a sample inbox result by keyboard, reviews it and resurfaces edited content", async () => {
  const user = userEvent.setup();
  const mark = vi.spyOn(workspace, "review");
  const inbox = vi.spyOn(workspace, "inbox");
  render(<App />);
  const button = screen.getByLabelText("Review Inbox");
  expect(screen.getByTitle("Needs review").textContent).toBe("4");
  await user.click(button);
  expect(document.activeElement).toBe(screen.getByLabelText("Search inbox"));
  await user.keyboard("Beacon{ArrowDown}{Enter}");
  await screen.findByRole("heading", { name: "Group alerts by service" });
  expect(screen.getByLabelText("Filter issues").textContent).toBe("Open");
  await waitFor(() =>
    expect(document.activeElement?.textContent).toContain("Group alerts"),
  );
  expect(screen.getByTitle("Needs review").textContent).toBe("4");
  await user.click(screen.getByText("Mark reviewed"));
  expect(screen.getByTitle("Needs review").textContent).toBe("3");
  await user.click(screen.getByLabelText("Edit issue"));
  await user.type(screen.getByLabelText("Title"), " again");
  await user.click(screen.getByText("Save changes"));
  expect(screen.getByTitle("Needs review").textContent).toBe("4");
  await user.click(button);
  expect(screen.getByText(/Beacon · #91 · Changed since review/)).toBeTruthy();
  await user.click(screen.getByLabelText("Close inbox"));
  await waitFor(() => expect(document.activeElement).toBe(button));
  expect(mark).not.toHaveBeenCalled();
  expect(inbox).not.toHaveBeenCalled();
});

it("jumps across disconnected projects with the same issue number and reviews only the displayed copy", async () => {
  mockDesktop();
  const user = userEvent.setup();
  const saved = [
    {
      id: 1,
      name: "org/maps",
      host: "github.com",
      remote_id: 817,
      unread: 0,
      refreshed: 1,
    },
    {
      id: 2,
      name: "org/maps",
      host: "https://git.test",
      remote_id: 817,
      unread: 0,
      refreshed: 1,
    },
  ];
  vi.spyOn(workspace, "list").mockResolvedValue(saved);
  vi.spyOn(workspace, "sync").mockResolvedValue("disconnected");
  let reviewed = false;
  vi.spyOn(workspace, "inbox").mockImplementation(async () =>
    reviewed
      ? []
      : [
          {
            project: 2,
            issue: 92,
            number: 5,
            closed: false,
            title: "GitLab entry",
            updated: "2026-01-01",
            reason: "New",
          },
        ],
  );
  vi.spyOn(workspace, "cached").mockImplementation(async (id) => ({
    issues: [
      {
        ...projects[0].issues[0],
        id: 92,
        number: 5,
        revision: "read-5",
        unread: false,
        review_revision: "review-5",
        reviewed: id === 2 && reviewed,
        title: id === 2 ? "GitLab entry" : "GitHub entry",
        milestone_id: id === 2 ? 42 : null,
        milestone: id === 2 ? "Closed release" : undefined,
      },
    ],
    milestones: [{ id: 42, name: "Closed release", closed: true }],
  }));
  const mark = vi.spyOn(workspace, "review").mockImplementation(async () => {
    reviewed = true;
  });
  render(<App />);
  await screen.findByRole("heading", { name: "GitHub entry" });
  await user.click(screen.getByLabelText("Review Inbox"));
  await user.click(await screen.findByText(/git.test\/org\/maps · #5/));
  await screen.findByRole("heading", { name: "GitLab entry" });
  await waitFor(() =>
    expect(document.activeElement?.textContent).toContain("GitLab entry"),
  );
  await user.click(screen.getByText("Mark reviewed"));
  expect(mark).toHaveBeenCalledWith({
    project: 2,
    issue: 92,
    revision: "read-5",
    review_revision: "review-5",
  });
  await screen.findByText("Reviewed");
  await user.click(screen.getByLabelText("Review Inbox"));
  await screen.findByText("Nothing needs review.");
});

function mockDesktop(
  profile: "sample" | "liveDev" | "local" | "release" = "release",
) {
  vi.spyOn(workspace, "relations").mockResolvedValue([]);
  vi.spyOn(desktop, "available").mockReturnValue(true);
  return vi.spyOn(desktop, "info").mockResolvedValue({
    version: "0.1.0",
    platform: "macos",
    profile,
  });
}

it("opens a closed sub-issue from a filtered parent and returns by keyboard", async () => {
  const user = userEvent.setup();
  const relations = vi.spyOn(workspace, "relations");
  render(<App />);
  const filter = screen.getByLabelText("Filter issues");
  expect(filter.textContent).toBe("Open");
  await user.keyboard("/#248");
  expect(screen.getByText("1/2 closed")).toBeTruthy();
  expect(screen.getByRole("link", { name: /#246 .*In Progress/ })).toBeTruthy();
  const child = screen.getByRole("link", { name: /#239 .*Completed/ });
  child.focus();
  await user.keyboard("{Enter}");
  await screen.findByRole("heading", {
    name: "Cache recent documents locally",
  });
  expect(
    screen.getByRole("link", { name: /#248 .*Resume uploads/ }),
  ).toBeTruthy();
  expect(document.activeElement?.getAttribute("data-number")).toBe("239");
  await user.keyboard("{Meta>}[BracketLeft]{/Meta}");
  await screen.findByRole("heading", { name: /Resume uploads/ });
  expect(screen.getByDisplayValue("#248")).toBeTruthy();
  expect(filter.textContent).toBe("Open");
  expect(document.activeElement?.getAttribute("data-number")).toBe("248");
  expect(relations).not.toHaveBeenCalled();
});

it("follows sanitized references within and across sample projects and restores the conversation", async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.click(screen.getByRole("link", { name: "#243" }));
  await screen.findByRole("heading", { name: /Draft disappears/ });
  expect(screen.getByLabelText("Filter issues").textContent).toBe("Open");
  await user.click(screen.getByRole("button", { name: "Back to #248" }));
  await user.click(screen.getByRole("link", { name: "alert routing" }));
  await screen.findByRole("heading", { name: "Group alerts by service" });
  await user.click(screen.getByRole("button", { name: "Back to #248" }));
  await user.click(screen.getByText("Comments and activity"));
  await user.click(screen.getByText("Add comment"));
  await user.type(
    screen.getByLabelText("Comment"),
    "See #227 or northstar/beacon#91. Ignore `#243` and other/project#246.",
  );
  await user.click(screen.getByText("Post comment"));
  const comment = within(
    document.querySelector<HTMLElement>(".entry:last-of-type")!,
  );
  expect(comment.getAllByRole("link")).toHaveLength(2);
  await user.click(comment.getByRole("link", { name: "#227" }));
  await screen.findByRole("heading", { name: /Expire shared links/ });
  await user.click(screen.getByRole("button", { name: "Back to #248" }));
  expect(
    screen.getByRole("link", { name: "northstar/beacon#91" }),
  ).toBeTruthy();
});

it("loads offline related issues by stable ID and confines URL links to saved projects", async () => {
  mockDesktop();
  const user = userEvent.setup();
  const host = "https://git.test/base";
  vi.spyOn(workspace, "list").mockResolvedValue(
    [1, 2].map((id) => ({
      host,
      id,
      name: `org/team/repo${id}`,
      remote_id: 100 + id,
      unread: 0,
      refreshed: 1,
    })),
  );
  vi.spyOn(workspace, "sync").mockResolvedValue("disconnected");
  vi.spyOn(workspace, "inbox").mockResolvedValue([]);
  vi.spyOn(workspace, "cached").mockImplementation(async (id) => ({
    issues: [
      {
        ...projects[0].issues[0],
        id: id + 10,
        number: 7,
        title: `Source ${id}`,
        body: "[valid](https://git.test/base/org/team/repo2/-/issues/7#note_3) [wrong](https://git.test/org/team/repo2/-/issues/7) [#7](javascript:alert) [secret](https://git.test/base/org/team/repo2/-/issues/7?token=secret) `#7` #77",
        revision: `r${id}`,
        unread: false,
        milestone_id: null,
        milestone: undefined,
      },
    ],
    milestones: [],
  }));
  const load = vi
    .mocked(workspace.relations)
    .mockImplementation(async (target) =>
      target.project === 1
        ? [
            {
              kind: "blocked_by",
              item: {
                project: 2,
                id: 12,
                number: 7,
                title: "Source 2",
                closed: false,
              },
            },
            { kind: "child", item: null },
          ]
        : [],
    );
  vi.spyOn(workspace, "cachedActivity").mockResolvedValue([
    {
      key: "note:1",
      created: "2026-05-01",
      author: "Sam",
      body: "mentioned in org/team/repo2#7 <b>system</b>",
      system: true,
    },
  ]);
  render(<App />);
  const linked = await screen.findByRole("link", {
    name: /repo2.*#7.*Source 2/,
  });
  expect(screen.getByText("Blocked by")).toBeTruthy();
  expect(screen.getByText(/1 not in this workspace/)).toBeTruthy();
  expect(screen.getAllByRole("link")).toHaveLength(2);
  await user.click(linked);
  await screen.findByRole("heading", { name: "Source 2" });
  await user.click(screen.getByRole("button", { name: "Back to #7" }));
  await screen.findByRole("heading", { name: "Source 1" });
  await user.click(screen.getByRole("link", { name: "valid" }));
  await screen.findByRole("heading", { name: "Source 2" });
  await user.click(screen.getByRole("button", { name: "Back to #7" }));
  await user.click(await screen.findByText("Comments and activity"));
  const note = await screen.findByRole("link", { name: "org/team/repo2#7" });
  expect(screen.getByText(/<b>system<\/b>/)).toBeTruthy();
  await user.click(note);
  await screen.findByRole("heading", { name: "Source 2" });
  await user.click(screen.getByRole("button", { name: "Back to #7" }));
  await screen.findByRole("link", { name: "org/team/repo2#7" });
  expect(load.mock.calls.every(([, refresh]) => !refresh)).toBe(true);
});

it("opens five offline GitLab tasks missing from the project issue list without losing the parent", async () => {
  mockDesktop("local");
  const user = userEvent.setup();
  const host = "https://git.test/base";
  const parent = {
    ...projects[0].issues[0],
    id: 910,
    number: 45,
    title: "Plan the route",
    body: `[first step](${host}/team/maps/-/work_items/47?iid_path=true)`,
    revision: "displayed",
    unread: false,
    milestone_id: null,
    milestone: undefined,
  };
  vi.spyOn(workspace, "list").mockResolvedValue([
    { id: 1, host, name: "team/maps", remote_id: 817, unread: 0, refreshed: 1 },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [parent],
    milestones: [],
  });
  vi.spyOn(workspace, "sync").mockResolvedValue("disconnected");
  vi.spyOn(workspace, "inbox").mockResolvedValue([]);
  const mark = vi.spyOn(workspace, "setRead");
  const lookup = vi.mocked(workspace.relations).mockResolvedValue(
    [47, 48, 49, 50, 51].map((number) => {
      const item = {
        id: 1000 + number,
        number,
        title: `Step ${number}`,
        closed: number === 51,
      };
      return {
        kind: "child",
        item: {
          ...item,
          project: 1,
          task: {
            ...item,
            parent_id: 910,
            author: "alex",
            updated: parent.updated,
            labels: [{ name: "maps" }],
            assignees: ["sam"],
            body: "**Restore** with #48. See #45. ![image](https://invalid.test/image)",
          },
        },
      };
    }),
  );
  render(<App />);
  await screen.findByText("1/5 closed");
  await user.keyboard("/#45");
  expect(screen.getAllByRole("link", { name: /#\d+ Step/ })).toHaveLength(5);
  expect(screen.queryByText(/not in this workspace/)).toBeNull();
  const first = screen.getByRole("link", { name: /#47 Step/ });
  first.focus();
  await user.keyboard("{Enter}");
  const dialog = within(
    await screen.findByRole("dialog", { name: "Task #47" }),
  );
  expect(dialog.getByRole("heading", { name: "Step 47" })).toBeTruthy();
  expect(dialog.getByText("Restore").tagName).toBe("STRONG");
  expect(dialog.getByText("@sam")).toBeTruthy();
  expect(dialog.queryByRole("img")).toBeNull();
  expect(dialog.queryByRole("button", { name: "Edit issue" })).toBeNull();
  await user.click(dialog.getByRole("link", { name: "#48" }));
  expect(screen.getByRole("dialog", { name: "Task #48" })).toBeTruthy();
  await user.keyboard("{Meta>}[BracketLeft]{/Meta}");
  expect(screen.getByRole("dialog", { name: "Task #47" })).toBeTruthy();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByDisplayValue("#45")).toBeTruthy();
  await user.click(screen.getByRole("link", { name: "first step" }));
  await user.click(screen.getByRole("button", { name: "Back to #45" }));
  expect(screen.getByRole("heading", { name: parent.title })).toBeTruthy();
  expect(mark).not.toHaveBeenCalled();
  expect(
    lookup.mock.calls.every(
      ([target, refresh]) => target.issue === 910 && !refresh,
    ),
  ).toBe(true);
});

it("keeps cached children on refresh failure and lets a complete refresh remove stale hints", async () => {
  mockDesktop();
  const user = userEvent.setup();
  const parent = {
    ...projects[0].issues[0],
    id: 501,
    revision: "original",
    unread: false,
    milestone_id: null,
    milestone: undefined,
    body: "",
  };
  const child = {
    ...parent,
    id: 502,
    parent_id: 501,
    number: 9,
    title: "Previous child",
  };
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 1,
      host: "github.com",
      remote_id: 10,
      name: "org/maps",
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [parent, child],
    milestones: [],
  });
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  vi.spyOn(workspace, "inbox").mockResolvedValue([]);
  let online = false;
  const load = vi
    .mocked(workspace.relations)
    .mockImplementation(async (_, refresh) => {
      if (!refresh) return [{ kind: "child", item: { ...child, project: 1 } }];
      if (!online) throw "Network unavailable";
      return [];
    });
  render(<App />);
  const retry = await screen.findByRole(
    "button",
    { name: /Showing cached links/ },
    { timeout: 3000 },
  );
  expect(load).toHaveBeenCalledWith(
    { project: 1, issue: 501, revision: "original" },
    true,
  );
  expect(screen.getAllByRole("link", { name: /Previous child/ })).toHaveLength(
    1,
  );
  online = true;
  await user.click(retry);
  await waitFor(() => expect(screen.queryByText("Sub-issues")).toBeNull(), {
    timeout: 3000,
  });
});

it("orders each milestone by open state, latest update and descending issue number", async () => {
  mockDesktop();
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 1,
      name: "org/maps",
      host: "github.com",
      remote_id: 817,
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  const issue = (number: number, closed: boolean, hour: number) => ({
    ...projects[0].issues[0],
    id: number,
    number,
    closed,
    updated: `2026-01-01T${hour}:00:00Z`,
    unread: false,
    revision: "first",
    milestone_id: 42,
    milestone: "Release",
  });
  vi.spyOn(workspace, "cached").mockResolvedValue({
    milestones: [{ id: 42, name: "Release", closed: false }],
    issues: [
      issue(12, true, 14),
      issue(9, false, 12),
      issue(24, false, 11),
      issue(7, true, 15),
      issue(10, false, 12),
    ],
  });
  const { container } = render(<App />);
  await screen.findByRole("button", { name: /Release/ });
  expect(container.querySelectorAll("button.issue")).toHaveLength(3);
  await showAllIssues();
  expect(
    Array.from(container.querySelectorAll<HTMLElement>("button.issue"), (row) =>
      Number(row.dataset.number),
    ),
  ).toEqual([10, 9, 24, 7, 12]);
});

it("reorders in a milestone by pointer and keyboard and remembers the order across sort modes", async () => {
  const user = userEvent.setup();
  const write = vi.spyOn(workspace, "move");
  render(<App />);
  const row = screen.getByRole("button", { name: /Resume uploads/ });
  const neighbor = screen.getByRole("button", { name: /Show pending changes/ });
  const first = () => row.parentElement!.querySelector("button.issue");
  vi.spyOn(neighbor, "getBoundingClientRect").mockReturnValue(
    new DOMRect(0, 90, 300, 50),
  );
  vi.useFakeTimers();
  dragIssue(row, neighbor, 130);
  act(() => {
    vi.advanceTimersByTime(60);
  });
  vi.useRealTimers();
  await waitFor(() => expect(first()).toBe(neighbor));
  expect(document.activeElement).toBe(row);
  const change = async (name: string) => {
    screen.getByLabelText("Sort issues").focus();
    await user.keyboard("{Enter}");
    await user.click(await screen.findByRole("menuitemradio", { name }));
  };
  for (const name of ["Number", "Created", "Updated"]) {
    await change(name);
    expect(first()).toBe(row);
  }
  await change("Manual");
  expect(first()).toBe(neighbor);
  row.focus();
  await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
  await waitFor(() => expect(first()).toBe(row));
  expect(write).not.toHaveBeenCalled();
});

function dragIssue(
  source: HTMLElement,
  destination: HTMLElement | RegExp,
  releaseY: number | null = 190,
) {
  const bounds = (el: Element, top: number, height: number) =>
    vi
      .spyOn(el, "getBoundingClientRect")
      .mockReturnValue(new DOMRect(0, top, 300, height));
  bounds(source, 30, 60);
  bounds(source.closest(".scroll")!, 0, 500);
  bounds(source.parentElement!, 0, 140);
  if (
    destination instanceof HTMLElement &&
    destination.parentElement !== source.parentElement
  )
    bounds(destination.parentElement!, 170, 60);
  const point = {
    clientX: 50,
    clientY: 55,
    button: 0,
    isPrimary: true,
    pointerId: 1,
  };
  fireEvent.pointerDown(source, point);
  fireEvent.pointerMove(document, { ...point, clientY: 75 });
  if (destination instanceof RegExp) {
    const target = screen.getByRole("button", { name: destination });
    bounds(target.parentElement!, 170, 60);
  }
  fireEvent.pointerMove(document, { ...point, clientY: 190 });
  if (releaseY !== null)
    fireEvent.pointerUp(document, { ...point, clientY: releaseY });
}

it.each([55, 520])(
  "ignores a release in the source group or outside the list (y=%i)",
  (y) => {
    render(<App />);
    const row = screen.getByRole("button", { name: /Resume uploads/ });
    dragIssue(row, /Sharing/, y);
    expect(screen.queryByRole("button", { name: /Sharing/ })).toBeNull();
    expect(screen.getByLabelText("Move to milestone").textContent).toMatch(
      /Offline/,
    );
    expect(screen.queryByRole("dialog")).toBeNull();
  },
);

it("drags a sample into a hidden, collapsed milestone and keeps focus without IPC", async () => {
  const remote = vi.spyOn(workspace, "move");
  usePreferences
    .getState()
    .fold(`${projects[0].repo}/${projects[0].milestones[2].name}`, true);
  render(<App />);
  const row = screen.getByRole("button", { name: /Resume uploads/ });
  expect(screen.queryByRole("button", { name: /Sharing/ })).toBeNull();
  dragIssue(row, /Sharing/);
  const target = await screen.findByRole("button", { name: /Sharing/ });
  expect(target.getAttribute("aria-expanded")).toBe("true");
  const moved = within(target.parentElement!).getByRole("button", {
    name: /Resume uploads/,
  });
  expect(document.activeElement).toBe(moved);
  expect(moved.getAttribute("aria-current")).toBe("true");
  expect(target.textContent).toContain("1/2");
  expect(remote).not.toHaveBeenCalled();
  expect(projects[0].issues[0].milestone).toMatch(/Offline/);
});

it("cancels a drag without changing groups and exposes filtered destinations by keyboard", async () => {
  const user = userEvent.setup();
  render(<App />);
  const row = screen.getByRole("button", { name: /Resume uploads/ });
  const target = screen.getByRole("button", { name: /Editor polish/ });
  dragIssue(row, target, null);
  expect(target.parentElement?.className).toBe("dropTarget");
  fireEvent.keyDown(document, { key: "Escape", code: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(target.getAttribute("aria-expanded")).toBe("true");
  await user.keyboard("/#248");
  expect(screen.queryByRole("button", { name: /Editor polish/ })).toBeNull();
  screen.getByRole("button", { name: /Resume uploads/ }).focus();
  await user.keyboard("m");
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByRole("option", { name: /Editor polish/ })).toBeTruthy();
  await user.selectOptions(dialog.getByRole("combobox"), "No Milestone");
  await user.click(dialog.getByText("Move issue"));
  expect(
    screen.getByRole("button", { name: "Move to milestone" }).textContent,
  ).toBe("No Milestone");
  expect(
    screen.getByRole<HTMLInputElement>("textbox", { name: "Search issues" })
      .value,
  ).toBe("#248");
});

it("confirms one remote move, handles denied access, then refreshes the revision and group counts", async () => {
  mockDesktop("local");
  const user = userEvent.setup();
  const site = "https://work.test/code";
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 8,
      name: "org/maps",
      host: site,
      remote_id: 817,
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  let moved = false;
  vi.spyOn(workspace, "cached").mockImplementation(async () => ({
    issues: [
      {
        ...projects[0].issues[0],
        id: 910,
        revision: moved ? "second" : "first",
        unread: false,
        milestone_id: moved ? 43 : 42,
        milestone: moved ? "Next" : "Now",
      },
    ],
    milestones: [
      { id: 42, name: "Now", closed: false },
      { id: 43, name: "Next", closed: false },
    ],
  }));
  const write = vi
    .spyOn(workspace, "move")
    .mockRejectedValueOnce("Check write access.")
    .mockImplementation(async () => {
      moved = true;
    });
  render(<App />);
  const row = await screen.findByRole("button", { name: /Resume uploads/ });
  await showAllIssues(user);
  const target = screen.getByRole("button", { name: /Next/ });
  vi.useFakeTimers();
  dragIssue(row, target);
  // Let the drag sensor release its post-drop click suppression.
  act(() => {
    vi.advanceTimersByTime(60);
  });
  vi.useRealTimers();
  const dialog = within(await screen.findByRole("dialog"));
  expect(dialog.getByText(/updates org\/maps on GitLab/)).toBeTruthy();
  expect(dialog.getByText(/updates org\/maps on GitLab/).textContent).toContain(
    site,
  );
  expect(
    dialog.getByRole<HTMLSelectElement>("combobox").selectedOptions[0].text,
  ).toBe("Next");
  expect(write).not.toHaveBeenCalled();
  await user.click(dialog.getByText("Cancel"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(write).not.toHaveBeenCalled();
  await user.keyboard("m");
  await user.selectOptions(screen.getByRole("combobox"), "Next");
  await user.click(screen.getByText("Move issue"));
  await screen.findByText("Check write access.");
  expect(write).toHaveBeenCalledWith({
    project: 8,
    issue: 910,
    revision: "first",
    destination: { milestone: 43 },
  });
  expect(target.textContent).toContain("0/0");
  await user.click(screen.getByText("Close"));
  await user.click(screen.getByLabelText("Move to milestone"));
  await user.selectOptions(screen.getByRole("combobox"), "Next");
  await user.click(screen.getByText("Move issue"));
  await waitFor(() => expect(target.textContent).toContain("0/1"));
  expect(write).toHaveBeenCalledTimes(2);
  expect(screen.getByLabelText("Move to milestone").textContent).toBe("Next");
  expect(document.activeElement).toBe(
    within(target.parentElement!).getByRole("button", {
      name: /Resume uploads/,
    }),
  );
});

it("opens only fixtures in desktop sample mode and keeps keyboard navigation", async () => {
  const user = userEvent.setup();
  mockDesktop("sample");
  const list = vi.spyOn(workspace, "list").mockResolvedValue([]);
  render(<App />);
  expect(list).not.toHaveBeenCalled();
  await screen.findByText("v0.1.0 · macos");
  expect(screen.getByText("Samples only")).toBeTruthy();
  for (const name of ["GitHub", "GitLab", "Plane", "Add project"]) {
    expect(screen.queryByRole("button", { name })).toBeNull();
  }
  await user.keyboard("{ArrowDown}");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(
    /pending changes/,
  );
  window.dispatchEvent(new Event("focus"));
  expect(list).not.toHaveBeenCalled();
});

it("keeps the workspace closed if native metadata fails", async () => {
  mockDesktop().mockRejectedValue(new Error("Unavailable"));
  const list = vi.spyOn(workspace, "list").mockResolvedValue([]);
  render(<App />);
  await screen.findByText("Desktop info unavailable");
  expect(screen.queryByRole("button", { name: "Add project" })).toBeNull();
  expect(list).not.toHaveBeenCalled();
  expect(screen.queryByText("Sample projects")).toBeNull();
});

it("waits for a confirmed empty workspace before showing any samples", async () => {
  const user = userEvent.setup();
  mockDesktop("local");
  vi.spyOn(workspace, "list")
    .mockRejectedValueOnce("Cannot load saved projects")
    .mockResolvedValue([]);
  render(<App />);
  expect(screen.queryByText("Sample projects")).toBeNull();
  await screen.findByText("Cannot load saved projects");
  expect(screen.getByText("v0.1.0 · macos · Local")).toBeTruthy();
  expect(screen.queryByText("Sample data")).toBeNull();
  expect(screen.queryByText("Atlas")).toBeNull();
  expect(screen.queryByRole("heading", { level: 1 })).toBeNull();
  await user.click(screen.getByText("Retry"));
  await screen.findByText("Sample projects");
  expect(screen.getByText("Atlas")).toBeTruthy();
});

it("waits for explicit live development before opening its workspace", async () => {
  mockDesktop("liveDev");
  const list = vi.spyOn(workspace, "list").mockResolvedValue([]);
  render(<App />);
  expect(list).not.toHaveBeenCalled();
  await screen.findByText("v0.1.0 · macos · Dev");
  expect(screen.getByRole("button", { name: "GitLab" })).toBeTruthy();
  expect(list).toHaveBeenCalledOnce();
});

it("adds a discovered repository, keeps cached issues through a failed refresh and preserves selection", async () => {
  const user = userEvent.setup();
  const saved = {
    id: 5,
    host: "github.com",
    remote_id: 77,
    name: "org/live",
    refreshed: 1700000000,
    unread: 0,
  };
  mockDesktop();
  vi.spyOn(github, "discover").mockResolvedValue({
    account: { id: 1, login: "sample" },
    repositories: [
      {
        id: 77,
        full_name: "org/live",
        archived: false,
        private: true,
        description: null,
      },
    ],
  });
  vi.spyOn(workspace, "list")
    .mockResolvedValueOnce([])
    .mockResolvedValue([saved]);
  vi.spyOn(workspace, "add").mockResolvedValue(5);
  const first = {
    ...projects[0].issues[0],
    id: 810,
    number: 4,
    unread: false,
    revision: "read:v1:first",
    title: "Cached issue",
    milestone_id: 23,
    milestone: "Release",
  };
  const base = {
    issues: [first],
    milestones: [{ id: 23, name: "Release", closed: false }],
  };
  const cache = vi.spyOn(workspace, "cached").mockResolvedValue(base);
  let fail!: (e: string) => void;
  const sync = vi
    .spyOn(workspace, "sync")
    .mockImplementationOnce(
      () =>
        new Promise<"synced">((_, reject) => {
          fail = reject;
        }),
    )
    .mockResolvedValue("synced");
  render(<App />);
  await user.click(await screen.findByText("Beacon"));
  await user.click(await screen.findByRole("button", { name: "GitHub" }));
  await user.click(await screen.findByRole("checkbox", { name: "org/live" }));
  expect(screen.getByText("Sample projects")).toBeTruthy();
  await user.click(screen.getByText("Add 1 project"));
  expect(workspace.add).toHaveBeenCalledWith("github.com", 77);
  await screen.findByRole("heading", { name: "Cached issue" });
  expect(screen.queryByText("Sample projects")).toBeNull();
  expect(screen.queryByText("Beacon")).toBeNull();
  expect(screen.queryByText("Sample data")).toBeNull();
  expect(sync).toHaveBeenCalledWith(5, false);
  expect(screen.queryByLabelText("Unread")).toBeNull();
  fail("Network unavailable");
  await screen.findByText("Network unavailable");
  expect(screen.queryByText("Sample projects")).toBeNull();
  expect(screen.getByRole("heading", { name: "Cached issue" })).toBeTruthy();
  cache.mockResolvedValue({
    ...base,
    issues: [first, { ...first, id: 811, number: 5, title: "Newer issue" }],
  });
  await user.click(screen.getByLabelText("Refresh project"));
  await screen.findByText("Newer issue");
  expect(sync).toHaveBeenLastCalledWith(5, true);
  await waitFor(() =>
    expect(screen.queryByText("Network unavailable")).toBeNull(),
  );
  expect(screen.getByRole("heading", { name: "Cached issue" })).toBeTruthy();
});

it("updates the reader, list and project count from local read state", async () => {
  const user = userEvent.setup();
  mockDesktop();
  let unread = true;
  vi.spyOn(workspace, "list").mockImplementation(async () => [
    {
      id: 7,
      host: "github.com",
      remote_id: 27,
      name: "org/tools",
      refreshed: 1700000000,
      unread: Number(unread),
    },
  ]);
  vi.spyOn(workspace, "sync").mockRejectedValue("Offline");
  vi.spyOn(workspace, "cached").mockImplementation(async () => ({
    issues: [
      {
        ...projects[0].issues[0],
        id: 47,
        revision: "read:v1:sample",
        unread,
        milestone: undefined,
        milestone_id: null,
      },
    ],
    milestones: [],
  }));
  const mark = vi
    .spyOn(workspace, "setRead")
    .mockImplementation(async (action) => {
      unread = !action.read;
    });
  render(<App />);
  await screen.findByText("Offline");
  const button = await screen.findByRole("button", { name: "Mark as read" });
  const project = screen.getByTitle("org/tools");
  expect(within(project).getByTitle("Unread issues").textContent).toBe("1");
  expect(screen.getByLabelText("Unread")).toBeTruthy();
  await user.click(button);
  await screen.findByRole("button", { name: "Mark as unread" });
  expect(mark).toHaveBeenCalledWith({
    project: 7,
    issue: 47,
    revision: "read:v1:sample",
    read: true,
  });
  expect(screen.queryByLabelText("Unread")).toBeNull();
  expect(within(project).queryByTitle("Unread issues")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Mark as unread" }));
  await screen.findByLabelText("Unread");
  expect(within(project).getByTitle("Unread issues").textContent).toBe("1");
});

it("keeps the reader selected through organization and confirms removal before switching", async () => {
  const user = userEvent.setup();
  mockDesktop();
  const first = {
    id: 1,
    host: "github.com",
    remote_id: 11,
    name: "team/one",
    refreshed: null,
    unread: 0,
    alias: "",
  };
  const second = { ...first, id: 2, remote_id: 22, name: "team/two" };
  let rows = [first, second];
  vi.spyOn(workspace, "list").mockImplementation(async () =>
    rows.map((p) => ({ ...p, alias: p.alias || null })),
  );
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [],
    milestones: [],
  });
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  const change = vi
    .spyOn(workspace, "change")
    .mockImplementation(async (id, action) => {
      if (action.kind === "down") rows = [second, first];
      if (action.kind === "rename") first.alias = action.alias;
      if (action.kind === "remove") rows = rows.filter((p) => p.id !== id);
    });
  render(<App />);
  await user.click(await screen.findByLabelText("Settings for team/one"));
  await user.type(screen.getByLabelText("Display name"), "Main");
  await user.click(screen.getByText("Save"));
  await screen.findByText("Main");
  await user.click(screen.getByText("Move down"));
  await screen.findByText("Position 2 of 2");
  expect(screen.getByTitle("team/one").getAttribute("aria-pressed")).toBe(
    "true",
  );
  await user.click(screen.getByText("Remove project…"));
  await user.click(screen.getByText("Cancel"));
  expect(change).toHaveBeenCalledTimes(2);
  await user.click(screen.getByText("Remove project…"));
  await user.click(screen.getByText("Remove from Middo"));
  await waitFor(() => expect(screen.queryByTitle("team/one")).toBeNull());
  expect(screen.getByTitle("team/two").getAttribute("aria-pressed")).toBe(
    "true",
  );
  expect(screen.queryByText("Sample projects")).toBeNull();
  await user.click(screen.getByLabelText("Settings for team/two"));
  await user.click(screen.getByText("Remove project…"));
  await user.click(screen.getByText("Remove from Middo"));
  await screen.findByText("Sample projects");
  expect(screen.getByText("Atlas")).toBeTruthy();
  expect(screen.getByText("Sample data")).toBeTruthy();
  expect(screen.queryByTitle("team/two")).toBeNull();
});

it("links only a chosen matching remote, opens it by project ID and unlinks locally", async () => {
  const user = userEvent.setup();
  mockDesktop();
  let directory: string | null = null;
  vi.spyOn(workspace, "list").mockImplementation(async () => [
    {
      id: 1,
      remote_id: 44,
      host: "github.com",
      name: "team/tool",
      directory,
      remote: directory ? "origin" : null,
      refreshed: null,
      unread: 0,
    },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [],
    milestones: [],
  });
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  vi.spyOn(workspace, "choose").mockResolvedValue({
    path: "/work/tool",
    remotes: [
      { name: "fork", matches: false },
      { name: "origin", matches: true },
    ],
  });
  const link = vi.spyOn(workspace, "link").mockImplementation(async () => {
    directory = "/work/tool";
  });
  const open = vi.spyOn(workspace, "open").mockResolvedValue();
  const change = vi.spyOn(workspace, "change").mockImplementation(async () => {
    directory = null;
  });
  render(<App />);
  await user.click(await screen.findByLabelText("Settings for team/tool"));
  await user.click(screen.getByText("Choose folder…"));
  expect(
    ((await screen.findByText("Link folder")) as HTMLButtonElement).disabled,
  ).toBe(true);
  expect(
    (screen.getByText(/fork · Different repository/) as HTMLOptionElement)
      .disabled,
  ).toBe(true);
  await user.selectOptions(screen.getByRole("combobox"), "origin");
  await user.click(screen.getByText("Link folder"));
  expect(link).toHaveBeenCalledWith(1, "origin");
  await user.click(await screen.findByText("Reveal"));
  expect(open).toHaveBeenCalledWith(1, "reveal");
  await user.click(screen.getByText("Unlink folder"));
  expect(change).toHaveBeenCalledWith(1, { kind: "unlink" });
  await screen.findByText("Choose folder…");
});

it("treats a standalone #number as an exact lookup even when other issues mention it", async () => {
  const user = userEvent.setup();
  mockDesktop();
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 1,
      host: "github.com",
      remote_id: 11,
      name: "org/live",
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  const item = {
    ...projects[0].issues[0],
    id: 3,
    number: 3,
    title: "Original issue",
    body: "Example",
    milestone_id: null,
    milestone: undefined,
    revision: "read:v1:first",
    unread: false,
  };
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [
      item,
      {
        ...item,
        id: 30,
        number: 30,
        title: "Follow-up",
        body: "Related to #3",
      },
    ],
    milestones: [],
  });
  render(<App />);
  await screen.findByText("Original issue");
  await user.keyboard("/#3");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe(
    "Original issue",
  );
  expect(screen.queryByText("Follow-up")).toBeNull();
  await user.keyboard("{Escape}/related to #3");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe(
    "Follow-up",
  );
});

it("keeps the cache visible during Local startup and restores moves after a CLI retry", async () => {
  mockDesktop("local");
  const user = userEvent.setup();
  const host = "https://work.test";
  vi.spyOn(workspace, "list").mockResolvedValue([
    { id: 5, host, remote_id: 77, name: "org/tools", unread: 0, refreshed: 1 },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [
      {
        ...projects[0].issues[0],
        id: 910,
        revision: "original",
        unread: false,
        milestone_id: 42,
        milestone: "Now",
      },
    ],
    milestones: [{ id: 42, name: "Now", closed: false }],
  });
  let failRestore!: () => void;
  const first = new Promise<"credentialsUnavailable">((resolve) => {
    failRestore = () => resolve("credentialsUnavailable");
  });
  const sync = vi
    .spyOn(workspace, "sync")
    .mockReturnValueOnce(first)
    .mockResolvedValue("synced");
  const retry = vi.spyOn(gitlab, "retryCredentials").mockResolvedValue(host);
  const cli = vi.spyOn(gitlab, "connectCli");
  const write = vi.spyOn(workspace, "move");
  render(<App />);
  const row = await screen.findByRole("button", { name: /Resume uploads/ });
  expect(screen.getByText("Checking GitLab connection…")).toBeTruthy();
  expect(screen.queryByText("Sample projects")).toBeNull();
  expect(screen.queryByLabelText("Move to milestone")).toBeNull();
  failRestore();
  await screen.findByText(/GitLab CLI reconnect failed/);
  row.focus();
  await user.keyboard("m");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(retry).not.toHaveBeenCalled();
  screen.getByLabelText("Retry credential access").focus();
  await user.keyboard("{Enter}");
  await screen.findByLabelText("Move to milestone");
  expect(retry).toHaveBeenCalledOnce();
  expect(sync).toHaveBeenCalledTimes(2);
  expect(cli).not.toHaveBeenCalled();
  expect(row.getAttribute("aria-current")).toBe("true");
  row.focus();
  await user.keyboard("m");
  expect(screen.getByRole("dialog")).toBeTruthy();
  expect(write).not.toHaveBeenCalled();
});

it("pauses refresh after disconnect and refreshes the cached workspace on reconnect", async () => {
  const user = userEvent.setup();
  mockDesktop();
  const result = { account: { login: "sample", id: 5 }, repositories: [] };
  vi.spyOn(github, "discover").mockResolvedValue(result);
  vi.spyOn(github, "disconnect").mockResolvedValue();
  vi.spyOn(github, "connect").mockResolvedValue(result);
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 5,
      host: "github.com",
      remote_id: 77,
      name: "org/tools",
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [],
    milestones: [],
  });
  const sync = vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  render(<App />);
  await screen.findByText(/Updated /);
  await user.click(screen.getByRole("button", { name: "GitHub" }));
  await user.click(await screen.findByText("Disconnect"));
  await user.click(screen.getByText("Remove token"));
  await screen.findByText(/GitHub disconnected/);
  expect(
    (screen.getByLabelText("Refresh project") as HTMLButtonElement).disabled,
  ).toBe(true);
  window.dispatchEvent(new Event("focus"));
  expect(sync).toHaveBeenCalledTimes(1);
  await user.type(screen.getByLabelText("Personal access token"), "test-input");
  await user.click(screen.getByText("Connect"));
  await waitFor(() => expect(sync).toHaveBeenCalledTimes(2));
  expect(screen.queryByText(/GitHub disconnected/)).toBeNull();
});

it("keeps the selected GitHub project and its refresh active through GitLab changes", async () => {
  const user = userEvent.setup();
  mockDesktop();
  const disconnect = vi.spyOn(github, "disconnect").mockResolvedValue();
  vi.spyOn(gitlab, "discover").mockResolvedValue({
    site: "https://work.test/gitlab",
    account: { id: 2, login: "old" },
    repositories: [],
  });
  vi.spyOn(gitlab, "connect").mockResolvedValue({
    site: "https://work.test/gitlab",
    account: { id: 3, login: "new" },
    repositories: [],
  });
  vi.spyOn(gitlab, "disconnect").mockResolvedValue();
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 5,
      host: "github.com",
      remote_id: 77,
      name: "org/tools",
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [],
    milestones: [],
  });
  const sync = vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  render(<App />);
  await screen.findByText(/Updated /);
  await user.click(screen.getByRole("button", { name: "GitLab" }));
  await user.click(await screen.findByText("Edit connection"));
  await user.keyboard("example{Enter}");
  expect(gitlab.connect).toHaveBeenCalledWith(
    "example",
    "https://work.test/gitlab",
  );
  await screen.findByText("@new");
  await user.click(screen.getByText("Disconnect"));
  await user.click(screen.getByText("Remove token"));
  await screen.findByText("Connect");
  await user.click(screen.getByLabelText("Close GitLab"));
  expect(document.activeElement).toBe(
    screen.getByRole("button", { name: "GitLab" }),
  );
  expect(disconnect).not.toHaveBeenCalled();
  expect(sync).toHaveBeenCalledTimes(1);
  expect(screen.getByTitle("org/tools").getAttribute("aria-pressed")).toBe(
    "true",
  );
  await user.click(screen.getByLabelText("Refresh project"));
  expect(sync).toHaveBeenLastCalledWith(5, true);
});

const site = "https://work.test:8443/engineering";

it("pauses a denied provider across focus changes and retries only the saved site", async () => {
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
  const user = userEvent.setup();
  mockDesktop();
  const retry = vi
    .spyOn(gitlab, "retryCredentials")
    .mockRejectedValueOnce({ credentials: "Access denied." })
    .mockResolvedValue(site);
  const other = "https://work.test/other";
  vi.spyOn(workspace, "list").mockResolvedValue(
    [site, site, other, "github.com"].map((host, i) => ({
      id: i + 1,
      remote_id: i + 1,
      host,
      name: `team/project-${i + 1}`,
      unread: 0,
      refreshed: 1,
    })),
  );
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [
      {
        ...projects[0].issues[0],
        id: 8,
        title: "Cached trail",
        milestone_id: null,
        milestone: undefined,
        revision: "read:v1:cached",
        unread: false,
      },
    ],
    milestones: [],
  });
  const sync = vi
    .spyOn(workspace, "sync")
    .mockImplementation(async (id) =>
      id === 4 ? "synced" : "credentialsUnavailable",
    );
  render(<App />);
  await screen.findByText(/GitLab sync paused/);
  await screen.findByRole("heading", { name: "Cached trail" });
  expect(sync).toHaveBeenCalledTimes(4);
  sync.mockClear();
  await act(async () => {
    await vi.advanceTimersByTimeAsync(300_000);
  });
  window.dispatchEvent(new Event("focus"));
  expect(sync.mock.calls).toEqual([[4, false]]);
  await user.click(screen.getByText("project-2"));
  const button = await screen.findByLabelText("Retry credential access");
  expect(retry).not.toHaveBeenCalled();
  button.focus();
  await user.keyboard("{Enter}");
  await screen.findByText("Access denied.");
  expect(retry).toHaveBeenCalledOnce();
  expect(sync).toHaveBeenCalledTimes(1);
  sync.mockResolvedValue("synced");
  await user.click(button);
  await screen.findByText(/Updated /, { selector: '[role="status"]' });
  expect(retry).toHaveBeenCalledTimes(2);
  expect(sync.mock.calls.slice(1)).toEqual([
    [1, false],
    [2, false],
  ]);
  await user.click(screen.getByText("project-3"));
  await screen.findByText("GitLab disconnected · Cached data");
  expect(screen.queryByText("Sample projects")).toBeNull();
  expect(screen.getByRole("heading", { name: "Cached trail" })).toBeTruthy();
});

const catalog = {
  site,
  account: { id: 3, login: "pilot" },
  repositories: Array.from({ length: 296 }, (_, i) => ({
    id: i + 1,
    full_name: `team/${i < 200 ? "mobile" : "web"}/app-${i + 1}`,
    archived: false,
    private: true,
    description: null,
  })),
};

it("adds only the chosen GitLab projects from 296 results and opens the first selection", async () => {
  const user = userEvent.setup();
  const saved: Saved[] = [];
  mockDesktop();
  vi.spyOn(github, "discover").mockResolvedValue(null);
  vi.spyOn(gitlab, "discover").mockResolvedValue(catalog);
  vi.spyOn(workspace, "list").mockImplementation(async () => [...saved]);
  const add = vi
    .spyOn(workspace, "add")
    .mockImplementation(async (host, remote) => {
      const id = saved.length + 10;
      saved.push({
        id,
        host,
        remote_id: remote,
        name: catalog.repositories[Number(remote) - 1].full_name,
        refreshed: 1,
        unread: 0,
      });
      return id;
    });
  const sync = vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  vi.spyOn(workspace, "cached").mockImplementation(async (id) => ({
    issues: [
      {
        ...projects[0].issues[0],
        title: `GitLab issue ${id}`,
        id: 1,
        milestone_id: 42,
        milestone: "Launch",
        revision: "read:v1:abc",
        unread: false,
      },
    ],
    milestones: [{ id: 42, name: "Launch", closed: false }],
  }));
  render(<App />);
  const trigger = await screen.findByRole("button", { name: "Add project" });
  await user.click(trigger);
  const dialog = within(screen.getByRole("dialog"));
  await user.click(dialog.getByRole("button", { name: "GitLab" }));
  await dialog.findByText("296 projects");
  expect(dialog.getByText("0 selected")).toBeTruthy();
  expect(sync).not.toHaveBeenCalled();
  await user.keyboard("app-296{Enter}");
  await user.keyboard("mobile/app-199{ArrowDown}");
  expect(document.activeElement).toBe(
    dialog.getByLabelText("team/mobile/app-199"),
  );
  await user.keyboard(" ");
  await user.click(dialog.getByText("Selected"));
  expect(dialog.getAllByRole("checkbox", { checked: true })).toHaveLength(2);
  expect(add).not.toHaveBeenCalled();
  await user.click(dialog.getByText("Add 2 projects"));
  await screen.findByRole("heading", { name: "GitLab issue 10" });
  expect(document.activeElement).toBe(trigger);
  expect(add.mock.calls).toEqual([
    [site, 296],
    [site, 199],
  ]);
  expect(sync.mock.calls).toEqual([
    [10, false],
    [11, false],
  ]);
  expect(screen.getByText("app-296")).toBeTruthy();
  expect(screen.getByText("app-199")).toBeTruthy();
  expect(screen.queryByText("Atlas")).toBeNull();
  await user.click(screen.getByText("app-199"));
  await screen.findByRole("heading", { name: "GitLab issue 11" });
  await user.click(screen.getByLabelText("Settings for team/mobile/app-199"));
  expect(screen.queryByText("Choose folder…")).toBeNull();
  await user.click(screen.getByText("Done"));
  await user.click(trigger);
  await user.click(await screen.findByText("Added", { selector: "button" }));
  const added = within(
    screen.getByRole("dialog"),
  ).getAllByRole<HTMLInputElement>("checkbox");
  expect(added).toHaveLength(2);
  expect(added.every((box) => box.checked && box.disabled)).toBe(true);
  await user.keyboard("mobile{Escape}");
  expect(screen.getByLabelText<HTMLInputElement>("Find project").value).toBe(
    "",
  );
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(trigger);
  expect(add).toHaveBeenCalledTimes(2);
});

it("pauses only the disconnected site and resumes cached projects when that site is restored", async () => {
  const user = userEvent.setup();
  mockDesktop();
  vi.spyOn(gitlab, "discover").mockResolvedValue(catalog);
  const other = "https://work.test:8443/another";
  vi.spyOn(gitlab, "connect").mockResolvedValue({
    ...catalog,
    site: other,
    repositories: [],
  });
  vi.spyOn(workspace, "list").mockResolvedValue(
    [other, site, "github.com"].map((host, i) => ({
      host,
      id: i + 1,
      remote_id: 77,
      name: "team/app",
      unread: 0,
      refreshed: 1,
    })),
  );
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [],
    milestones: [],
  });
  const sync = vi
    .spyOn(workspace, "sync")
    .mockResolvedValueOnce("disconnected")
    .mockResolvedValue("synced");
  render(<App />);
  await screen.findByText("GitLab disconnected · Cached data");
  expect(sync).toHaveBeenCalledTimes(3);
  await user.click(screen.getByTitle(`${site}/team/app`));
  expect(
    screen.getByLabelText<HTMLButtonElement>("Refresh project").disabled,
  ).toBe(false);
  await user.click(screen.getByRole("button", { name: "GitLab" }));
  await user.click(await screen.findByText("Edit connection"));
  const url = screen.getByLabelText("GitLab site URL");
  await user.clear(url);
  await user.type(url, other);
  await user.tab();
  await user.keyboard("example{Enter}");
  await screen.findByText("GitLab disconnected · Cached data");
  await user.click(screen.getByText("Cancel"));
  expect(sync.mock.calls.slice(3)).toEqual([[1, false]]);
  await user.click(screen.getByTitle(`${other}/team/app`));
  expect(
    screen.getByLabelText<HTMLButtonElement>("Refresh project").disabled,
  ).toBe(false);
  await user.click(screen.getByTitle("team/app"));
  expect(
    screen.getByLabelText<HTMLButtonElement>("Refresh project").disabled,
  ).toBe(false);
});

it("distinguishes identical remote IDs, keeps successful additions and retries only failures", async () => {
  const user = userEvent.setup();
  const saved: Saved[] = [
    {
      id: 1,
      host: "github.com",
      remote_id: 1,
      name: "other/app-1",
      refreshed: 1,
      unread: 0,
    },
  ];
  mockDesktop();
  vi.spyOn(gitlab, "discover").mockResolvedValue({
    ...catalog,
    repositories: catalog.repositories.slice(0, 2),
  });
  vi.spyOn(workspace, "list").mockImplementation(async () => [...saved]);
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [],
    milestones: [],
  });
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  let fail = true;
  const add = vi
    .spyOn(workspace, "add")
    .mockImplementation(async (host, remote) => {
      if (remote === 2 && fail) throw "Access denied";
      saved.push({
        id: Number(remote) + 1,
        host,
        remote_id: remote,
        name: catalog.repositories[Number(remote) - 1].full_name,
        refreshed: 1,
        unread: 0,
      });
      return Number(remote) + 1;
    });
  render(<App />);
  await screen.findByTitle("other/app-1");
  await user.click(screen.getByRole("button", { name: "GitLab" }));
  await user.click(await screen.findByLabelText("team/mobile/app-1"));
  await user.click(screen.getByLabelText("team/mobile/app-2"));
  await user.click(screen.getByText("Add 2 projects"));
  expect((await screen.findByRole("alert")).textContent).toContain(
    "Access denied",
  );
  expect(
    screen.getByLabelText<HTMLInputElement>("team/mobile/app-1").disabled,
  ).toBe(true);
  expect(screen.getByText("1 selected")).toBeTruthy();
  fail = false;
  await user.click(screen.getByText("Add 1 project"));
  await screen.findByText("app-2");
  expect(screen.getByText("other/app-1")).toBeTruthy();
  expect(screen.getByText("team/mobile/app-1")).toBeTruthy();
  expect(add.mock.calls).toEqual([
    [site, 1],
    [site, 2],
    [site, 2],
  ]);
});

it("reads cached Plane work items by identifier and binds read actions to their UUID and revision", async () => {
  mockDesktop();
  const user = userEvent.setup();
  const host = "plane:https://app.plane.so/trails";
  const remote = "10000000-0000-4000-a000-000000000001";
  const item = "20000000-0000-4000-a000-000000000001";
  const child = "20000000-0000-4000-a000-000000000002";
  const group = "50000000-0000-4000-a000-000000000001";
  const base = {
    ...projects[0].issues[0],
    number: 42,
    id: item,
    identifier: "MAP-42",
    title: "Download a route",
    body: `**View offline** MAP-420 [linked item](https://app.plane.so/trails/projects/${remote}/work-items/${child}/)`,
    revision: "read:v1:current",
    closed: false,
    reason: "In progress",
    assignees: ["Riley"],
    unread: false,
    milestone_id: group,
    milestone: "Field test",
  };
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 1,
      host,
      remote_id: remote,
      name: "Trail Maps",
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "sync").mockResolvedValue("disconnected");
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: [
      base,
      {
        ...base,
        number: 420,
        id: child,
        parent_id: item,
        body: "",
        identifier: "MAP-420",
        title: "Old paths",
        closed: true,
        reason: "Cancelled",
      },
    ],
    milestones: [{ id: group, name: "Field test", closed: false }],
  });
  const mark = vi.spyOn(workspace, "setRead").mockResolvedValue();
  render(<App />);
  await screen.findByText("Plane disconnected · Cached data");
  await screen.findByRole("heading", { name: base.title });
  expect(screen.getByLabelText("Filter work items").textContent).toBe("Open");
  expect(screen.queryByRole("button", { name: /Old paths/ })).toBeNull();
  expect(screen.getAllByText("In progress")).toHaveLength(2);
  expect(screen.getByRole("link", { name: /MAP-420 Old paths/ })).toBeTruthy();
  for (const name of ["MAP-420", "linked item"]) {
    await user.click(screen.getByRole("link", { name }));
    await screen.findByRole("heading", { name: "Old paths" });
    expect(
      screen.getByRole("link", { name: /MAP-42 Download a route/ }),
    ).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Back to MAP-42" }));
  }
  screen.getByLabelText("Filter work items").focus();
  await user.keyboard("{Enter}");
  await user.click(
    await screen.findByRole("menuitemradio", { name: "Cancelled" }),
  );
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe(
    "Old paths",
  );
  screen.getByLabelText("Filter work items").focus();
  await user.keyboard("{Enter}");
  await user.click(await screen.findByRole("menuitemradio", { name: "All" }));
  expect(screen.getByText("Assigned to Riley")).toBeTruthy();
  expect(screen.getByText("View offline").tagName).toBe("STRONG");
  screen.getByRole("button", { name: /Download a route/ }).focus();
  await user.keyboard("{ArrowDown}");
  expect(screen.getByRole("heading", { name: "Old paths" })).toBeTruthy();
  await user.keyboard("/map-42");
  expect(screen.queryByRole("button", { name: /Old paths/ })).toBeNull();
  expect(screen.getByRole("heading", { name: base.title })).toBeTruthy();
  await user.click(screen.getByText("Mark as unread"));
  await waitFor(() =>
    expect(mark).toHaveBeenCalledWith({
      project: 1,
      issue: item,
      revision: base.revision,
      read: false,
    }),
  );
  await user.keyboard("/#420");
  expect(screen.getByRole("heading", { name: "Old paths" })).toBeTruthy();
  expect(screen.getAllByText("Cancelled")).toHaveLength(2);
  await user.keyboard("{Escape}");
  vi.spyOn(plane, "discover").mockResolvedValue(null);
  await user.click(screen.getByRole("button", { name: "Add project" }));
  expect(
    within(screen.getByRole("dialog"))
      .getByRole("button", { name: "Plane" })
      .getAttribute("aria-pressed"),
  ).toBe("true");
});

it("keeps connected Plane work items read-only while allowing local review and ordering", async () => {
  mockDesktop("local");
  const user = userEvent.setup();
  const group = "50000000-0000-4000-a000-000000000001";
  const items = [42, 41].map((number) => ({
    ...projects[0].issues[0],
    number,
    id: `20000000-0000-4000-a000-0000000000${number}`,
    identifier: `MAP-${number}`,
    revision: `read-${number}`,
    review_revision: `review-${number}`,
    title: `Route ${number}`,
    workflow:
      number === 42
        ? { kind: "open" as const, name: "Open" }
        : { kind: "progress" as const, name: "Field checks" },
    unread: false,
    closed: false,
    milestone_id: group,
    milestone: "Field test",
  }));
  vi.spyOn(workspace, "list").mockResolvedValue([
    {
      id: 7,
      name: "Trail maps",
      host: "plane:https://work.test/trails",
      remote_id: "10000000-0000-4000-a000-000000000001",
      unread: 0,
      refreshed: 1,
    },
  ]);
  vi.spyOn(workspace, "sync").mockResolvedValue("synced");
  vi.spyOn(workspace, "cached").mockResolvedValue({
    issues: items,
    milestones: [{ id: group, name: "Field test", closed: false }],
  });
  vi.spyOn(workspace, "inbox").mockResolvedValue([
    { ...items[1], project: 7, issue: items[1].id, reason: "Changed" },
  ]);
  const order = vi.spyOn(workspace, "order").mockResolvedValue();
  const review = vi.spyOn(workspace, "review").mockResolvedValue();
  render(<App />);
  await screen.findByRole("heading", { name: "Route 42" });
  screen.getByLabelText("Filter work items").focus();
  await user.keyboard("{Enter}");
  expect(
    await screen.findByRole("menuitemradio", { name: "Open" }),
  ).toBeTruthy();
  await user.click(screen.getByRole("menuitemradio", { name: "Stage: Open" }));
  expect(document.querySelectorAll(".issue")).toHaveLength(1);
  expect(screen.getByRole("heading", { name: "Route 42" })).toBeTruthy();
  for (const name of [
    "New issue",
    "Manage milestones",
    "Edit issue",
    "Move to milestone",
    "Comments and activity",
  ]) {
    expect(screen.queryByRole("button", { name })).toBeNull();
  }
  await user.click(screen.getByLabelText("Review Inbox"));
  await user.keyboard("map-41");
  expect(
    within(screen.getByRole("dialog")).getByText("Field checks"),
  ).toBeTruthy();
  expect(
    await screen.findByText(/work.test\/trails\/Trail maps · MAP-41/),
  ).toBeTruthy();
  await user.keyboard("{Enter}");
  await screen.findByRole("heading", { name: "Route 41" });
  await waitFor(() =>
    expect(document.activeElement?.textContent).toContain("MAP-41"),
  );
  await user.keyboard("m");
  expect(screen.queryByRole("dialog")).toBeNull();
  await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
  await waitFor(() =>
    expect(order).toHaveBeenCalledWith(7, group, false, [
      items[1].id,
      items[0].id,
    ]),
  );
  await user.click(screen.getByText("Mark reviewed"));
  expect(review).toHaveBeenCalledWith({
    project: 7,
    issue: items[1].id,
    revision: "read-41",
    review_revision: "review-41",
  });
});
