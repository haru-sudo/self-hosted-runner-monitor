# Security

## Reporting a vulnerability

If you find a vulnerability (e.g. the token in the settings file leaks, or the UI can open arbitrary files or URLs), **do not open a public issue**. Report it privately here:

https://github.com/haru-sudo/self-hosted-runner-monitor/security/advisories/new

It helps to include:

- Where (screen, settings, file) and how it happens
- What it allows an attacker to do
- The version you tested (shown at the bottom of Settings)

Do not send real tokens or logs. We will reply with a plan for the fix and its disclosure once we have confirmed the issue.

## Supported versions

Only the latest release is supported.

## Recommendations

- Use a fine-grained token that only allows **reading Actions** on the repositories you need.
- The token is stored in the settings file. On shared computers, use the `GITHUB_TOKEN` environment variable instead, or do not set a token.
