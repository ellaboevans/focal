# Security Policy

Focal is a local macOS utility built on two promises: it needs **no permissions**
by default, and it **never touches the network** (no telemetry, analytics,
licensing, or auto-update). Those promises are the security model. Anything that
breaks them is a security issue, even if nothing "crashes".

## What counts as a security issue

Please treat these as security reports, not ordinary bugs:

- Focal requesting, or being able to request, a permission (Screen Recording,
  Accessibility, Automation, …) without the user opting in and being told why.
- Any network connection made by the app or one of its dependencies.
- Reading, writing, or leaking data outside Focal's own settings and log files.
- A way to make Focal capture or expose screen contents it shouldn't.
- A dependency with a known vulnerability that affects Focal.
- Code execution or privilege escalation via the `focal://` URL scheme, the CLI,
  or the settings file.

## Reporting a vulnerability

**Please do not open a public issue for a security problem.** Report it
privately so it can be fixed before it's widely known:

1. Email the maintainer, Evans Elabo, at
   [ellaboevans@gmail.com](mailto:ellaboevans@gmail.com).
2. If the repository offers **Report a vulnerability** under its **Security**
   tab, you can use [GitHub's private vulnerability reporting](https://github.com/ellaboevans/focal/security/advisories/new)
   instead.

When you report, please include:

- a description of the issue and why it matters,
- steps to reproduce (a proof of concept if you have one),
- the Focal version or commit, and your macOS version,
- and any relevant log output (`FOCAL_LOG=debug`).

## What to expect

Focal is a small, part-time project, so there are no paid bounties and response
times are best-effort. That said:

- We aim to acknowledge a report within about a week.
- We'll keep you updated on whether it's accepted and when a fix lands.
- With your permission, we'll credit you when the fix is released. If you'd
  rather stay anonymous, that's fine too.

Please give us a reasonable chance to fix an issue before disclosing it publicly.

## Supported versions

Focal moves fast. Security fixes land on `main` and in
the next build; there is no back-porting to older versions. Always test against
the latest `main` before reporting.
