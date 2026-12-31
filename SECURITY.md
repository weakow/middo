# Reporting a vulnerability

Keep suspected vulnerabilities private. Examples include a token appearing in logs, remote Markdown running code, or a checkout action opening an unexpected path.

Use [GitHub private vulnerability reporting](https://github.com/weakow/middo/security/advisories/new) if available. If the repository has no **Report a vulnerability** button under **Security**, open a public issue titled “Private reporting channel requested” with no details. Wait for a private channel before sharing the report.

In private, include the Middo version or commit, OS, steps using synthetic data, expected behavior and potential impact. Remove secrets, account details, private repository content and local paths. Never attach a real workspace database.

If a token was exposed, revoke it in [GitHub settings](https://github.com/settings/personal-access-tokens), [GitLab personal access token settings](https://docs.gitlab.com/user/profile/personal_access_tokens/) or **Profile Settings → Personal Access Tokens** on the issuing Plane site. Disconnecting Middo only removes the selected provider’s local credential. The plaintext issue cache remains on the device.
