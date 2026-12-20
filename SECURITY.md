# Security Policy

Focal is a local macOS utility built on two promises: it needs **no permissions**
by default (Guest Lock's Strict mode asks for Accessibility, and the experimental
onlooker guard for the camera, each only when turned on), and it **stays off the network** apart from what you can see and turn
off: one update check a day (ADR-036), and, only if you turn it on, a listener
for phones you pair on your own network (ADR-037). No telemetry, analytics or
licensing. Those promises are the security model. Anything that breaks them is a
security issue, even if nothing "crashes".

## What counts as a security issue

Please treat these as security reports, not ordinary bugs:

- Focal requesting, or being able to request, a permission (Screen Recording,
  Accessibility, Automation, …) without the user opting in and being told why.
- Any network connection made by the app or one of its dependencies, other than
  the update check and the phone remote.
- The onlooker guard (experimental, ADR-044): any way to turn the camera on
  without the user turning the guard on at the Mac (a `focal://` link or a phone
  must not), to use any camera but the Mac's built-in one, to keep it on while
  the guard is off or the screen is asleep or locked, or to get a frame, or a
  count of faces, out of Focal: onto disk, into the log, over the network or the
  phone remote.
- The phone remote (More settings › Phone on macOS, Settings › Phone on
  Windows): any way to send it a command or read
  its replies without a phone the user allowed, to reach it from outside the
  local network while it's on, to make it listen while it's off, or to make it
  do more than the panel can (quit Focal, run something, read a file).
  That includes getting linked as a paired phone (ADR-037) without sharing
  its network address while it is in use. On Windows, a way to make Focal's
  firewall rule allow more than `focal.exe` on its port, from the local
  subnet, on Private networks.
- Guest Lock (ADR-038), within what it promises: any way for someone at the
  keyboard to end or change a lock through Focal itself (the `focal://` URL
  scheme, the CLI, a paired phone, the settings file, the menu, the panel, a
  hotkey other than unlock) without the owner's Touch ID or password; a way
  for a lock to start that nobody can end; Focal seeing, storing or logging a
  password, or Strict's keyboard filter recording or logging keys; the
  fail-closed helper doing anything but lock the screen and show the apps
  Focal hid. Its stated limits are not security issues: Guest Lock is a
  privacy lock for guests you trust, and can't stop the power button, another
  boot disk, SSH, typing blind into an app behind the cover, or what the
  locked window itself can reach (a signed-in browser). A focused password
  field turning Strict's filter off is macOS behaviour (Secure Input).
- Reading, writing, or leaking data outside Focal's own settings and log files.
- A way to make Focal capture or expose screen contents it shouldn't.
- A dependency with a known vulnerability that affects Focal.
- Code execution or privilege escalation via the `focal://` URL scheme, the CLI,
  the phone remote, or the settings file.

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
