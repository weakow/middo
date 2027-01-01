-- Full refreshes replace issue rows; keep the last successful lookup separately.
CREATE TABLE issue_relations (
    project INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    issue INTEGER NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY(project, issue)
);
