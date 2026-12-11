# Controlling Focal from a phone: feasibility study

Prepared 10 December 2026, against the code at `b34744f` (v1.5.0). Research only: no code was written or run for this study. Platform facts are from the sources in [Sources](#sources); facts about Focal are read from the code, with file and line.

**Built:** the Mac version of this design is on the `feat/phone-remote` branch, recorded in [ADR-037](adr/ADR-037-phone-remote-on-the-local-network.md). Two changes from sections 4 and 5: requests are encrypted and authenticated with HMAC-SHA256 under a key derived from the QR code's secret, not signed with Ed25519; and a paired phone can do everything the panel does, with encrypted replies that include app names, not only change the look (the ADR says why).

**The design studied:** when the phone and the computer are on the same network, you pair the phone once by scanning a QR code that Focal shows. After that, the phone can turn the blur on or off and change settings without anyone touching the computer.

---

## Summary

**It's feasible, and it fits Focal well.** The work is moderate, and nothing leaves your network: no server, no account, no cloud.

- **Focal is already built for this.** Every change goes through one set of commands (ADR-016), shared by the `focal://` links and the `focal` command line (`focal_core::remote::parse`). The phone would send the same commands (`blur/40`, `toggle`, `tint/color/red`) over the network. Nothing inside Focal needs to change; only the way commands arrive is new.
- **The QR code solves the hardest part, finding the computer.** It carries Focal's address, its public key and a one-time pairing secret. Because the phone learns the address from the QR code, Focal never has to announce itself on the network, and announcing is what triggers prompts.
- **Mac: no prompts at all.** Apple says accepting incoming connections needs no Local Network permission; only Bonjour (announcing or searching) does. The Mac firewall is off by default, and when it's on, it lets signed apps accept connections by default.
- **Windows: one administrator prompt when Remote is turned on, and one trap.**
  - **The prompt:** Focal installs without administrator rights, but opening a port to the network needs a firewall rule, and adding one needs administrator approval. Focal should ask for it once (a UAC prompt), after explaining why.
  - **The trap:** Windows 11 treats every new Wi-Fi network as *Public*, which blocks incoming connections. Focal must detect this and tell the user to mark the network Private.
- **The phone side is the real design decision.**
  - A web page that Focal serves to the phone needs no app store, but it runs without the browser's built-in cryptography, which is only available on HTTPS pages.
  - A native phone app is more secure and nicer, but it means App Store review and two more apps to maintain.
  - A web page hosted on tryfocal.elabo.me can't reach a computer on the local network from Safari, so it isn't an option on iPhone.
  - **Recommendation:** start with the page served by Focal, and build a native app only if people want it.
- **Security comes from keys, not IP addresses.** The phone makes its own key and signs every command; Focal acts only on signatures from phones you approved on the computer. IP addresses are only used to *find* the computer, never to trust it. Because Focal can only change how your screen looks (ADR-009), the worst a stolen key allows is someone on your Wi-Fi changing your blur.
- **It changes one written rule.** ADR-016 says "no TCP port is opened" and that network control is "not planned". A new ADR replaces that clause: Remote is off by default, and Focal listens only while Remote is on, only on the local network.

**Effort (rough, one person part-time):**

| Stage | Time |
|---|---|
| Spike on the Mac | about one week |
| Feature on both platforms, with the phone page | about 4–6 weeks |
| Native phone app, if wanted | a separate project of several weeks |

---

## 1. How it would work

```
   phone (web page or app)                          computer running Focal
   ───────────────────────                          ──────────────────────
1. scans QR  ◀───────────── shown in Focal's panel: address, port, Focal's key, one-time secret
2. makes its own key pair
3. "pair me" + its public key ───────────────────▶  panel: "iPhone wants to control Focal  [Allow] [Deny]"
                                                      both screens show the same 4-digit code
4. ◀──────────────────────────────────────────────  stores the phone's key in devices.toml
5. later: {device, counter, "blur/40"} + signature ─▶ checks signature, counter, allowlist
                                                      → remote::parse → controller (Source::Remote)
6. ◀────────────────────────────── reduced status   {"on":true,"blur":40,…}  (no app names)
```

- **Pairing happens once, at the computer.** That's the only time you touch it, and the approval stays on the computer's screen, so someone who photographs the QR code still can't pair without your click.
- **Afterwards** the phone just needs to be on the same network while the computer is awake.

---

## 2. On the Mac

| Question | Answer | Source |
|---|---|---|
| Does listening on a port need Local Network permission? | **No.** Accepting incoming TCP needs no access. | TN3179 |
| What would trigger the prompt? | Any Bonjour operation (announcing or browsing), or *outgoing* connections to local addresses. Focal does neither: it only replies on connections the phone opened. | TN3179 |
| New `Info.plist` keys? | **None**, as long as Focal doesn't use Bonjour. Don't set a `service` on the listener. | TN3179 |
| The Mac firewall? | Off by default. When on, "Automatically allow downloaded signed software" is on by default, and Focal is signed with Developer ID, so it's allowed silently. | Apple Support, Digital Trends |
| If the user has turned that option off? | macOS asks "Allow Focal to accept incoming connections?" That window may open behind other apps (ADR-033: Focal never activates). The panel should mention it. | Apple Support |
| A stable address for the QR code? | macOS already announces the computer's own name on the network (for example `your-mac.local`). Focal can put that name in the QR code without using Bonjour itself, so there's no prompt. | To confirm in the spike |
| When the Mac sleeps? | Unreachable. The phone page shows "Can't reach your Mac. Is it awake?" | n/a |

**Building it:** a listener thread like today's socket thread (`crates/macos/src/remote.rs:99`). It hands each request to the main thread the same way (`DispatchQueue::main().exec_sync`). Use a small, synchronous HTTP server crate (for example `tiny_http`) or Apple's Network framework (`NWListener` without a service). Either way, no TLS library is needed (section 5 explains why).

---

## 3. On Windows

This is where the work is.

> **Result (2026-12-11).** Checked with a throwaway listener and a real iPhone, then built (ADR-037, Windows). Windows 11 answers its own `.local` name. The IPv6 socket needs `IPV6_V6ONLY` off to take IPv4. A program rule on the local subnet and Private networks let the phone in once the Wi-Fi was Private. Focal adds the rule itself with the COM firewall API from `focal.exe --firewall add`, rather than `netsh`, and the settings window's Phone page has the card. On a managed PC, check that policy lets local rules apply.

**The firewall rule.** Focal installs per user with no administrator rights (`packaging/windows/focal.iss:33`), into `%LOCALAPPDATA%\Programs\Focal`. When a program first listens on the network without a rule, Windows shows its "Windows Defender Firewall has blocked some features" alert:
- An administrator who clicks **Allow** creates an allow rule.
- A **standard user**, or anyone who clicks **Cancel**, creates a **block rule**. The alert never appears again, and block rules override allow rules, so Remote would silently never work.

**So Focal must add its own rule before it listens:**
1. More settings › Remote › Turn on explains: "Windows needs your permission to let your phone reach Focal on this network." (ADR-009: opt-in and explained.)
2. Focal runs one elevated command, which shows a UAC prompt:

       netsh advfirewall firewall add rule name="Focal Remote" dir=in action=allow
         program="%LOCALAPPDATA%\Programs\Focal\focal.exe" protocol=TCP localport=<port>
         remoteip=localsubnet profile=private

   This rule allows only Focal's program, only on its port, only from the same subnet, and only on Private networks.
3. Only then does Focal start listening, so Windows' own alert never appears.

**The Public network trap.** Windows 11 marks every new network Public, and the rule above deliberately doesn't apply on Public networks, because those are cafés and airports. Many home networks are still Public just because nobody changed them, so:
- Focal reads the current network's category through `INetworkListManager`, which needs no administrator rights.
- When it's Public, the panel says: "This network is set to Public, so Windows blocks your phone. If this is your home network, set it to Private in Settings › Network & internet." It links to the setting.

**Other points:**
- **Standard users** need an administrator's password at the UAC prompt. Without one, Remote can't work, and the panel should say so plainly.
- **An existing block rule** for `focal.exe` (from an earlier Cancel) wins over the allow rule. Focal can read the rules through `INetFwPolicy2`, which needs no administrator rights, and say which rule to remove.
- **Uninstalling:** the uninstaller runs without administrator rights, so it can't remove the rule. Turning Remote off in Focal should offer to remove it (another UAC prompt). Otherwise a harmless rule for a deleted program is left behind.
- **Each Windows account** has its own install path, so it needs its own rule and its own approval.
- **Windows and `.local` names:** whether Windows reliably announces its own `.local` name isn't confirmed. If it doesn't, the QR code uses the IP address (see section 4).

---

## 4. The phone side

The hardest choice. There are three ways to build it:

| | A. Page served by Focal (`http://<computer>:<port>/`) | B. Page on tryfocal.elabo.me (HTTPS) | C. Native app (iOS, Android) |
|---|---|---|---|
| Install | None: the QR code opens it. "Add to Home Screen" gives an icon. | None | App Store and Play Store |
| Can it reach the computer? | Yes, same origin | **iPhone: no.** Safari and Firefox block an HTTPS page from talking to a plain-HTTP local address. Chrome 142+ allows it after its own Local Network permission prompt. | Yes, after the phone's own Local Network prompt (iOS), which users expect |
| Cryptography | Browser cryptography (WebCrypto) works only on HTTPS pages, so a small vendored JS library is needed, for example `@noble/ed25519`, audited, about 5 KB | WebCrypto | Platform cryptography |
| Where the phone's key is kept | Browser storage for that address | Browser storage | Keychain or Android Keystore |
| Weak point | The page arrives unencrypted, so someone *on your Wi-Fi at that moment* could alter it and copy the phone's key | Doesn't work on iPhone | Cost: two apps, store review, ongoing upkeep |
| Extras | none | none | Widgets, Siri and Shortcuts actions, Control Center buttons |

**Recommendation: A for the first version, C later if people ask for it.**

A is acceptable because the stakes are low:
- The key could only leak to an attacker who is on your network *and* actively interfering while you open the page.
- With a stolen key, they could only change your blur.
- Pairing still needs your click on the computer.

The document and the panel should say this plainly, and suggest pairing at home rather than on public Wi-Fi.

**A detail that decides the address in the QR code.** Browser storage belongs to the exact address of the page. If the QR code says `http://192.168.1.20:7419` and the computer later gets `192.168.1.34`, the phone opens a "new" site, has no key, and must pair again. To avoid that:
- **Mac:** use the computer's `.local` name, which doesn't change when the IP address does. iPhones resolve `.local` names; check Android in the spike.
- **Windows:** use the `.local` name if Windows announces it reliably; otherwise use the IP address and accept re-pairing when it changes. Home routers usually keep giving a computer the same address.
- **Either way:** "Pair a device" again shows the current address, and re-scanning with an already-paired phone just updates the address with no new approval.

---

## 5. Pairing and security

**Why no HTTPS between phone and computer?**
- A local computer can't get a certificate browsers trust, and a self-signed certificate shows a full-page warning on every phone.
- Encryption would mostly hide commands like `blur/40`, which aren't secret.
- What matters is that **only your phone can send commands**, and signatures give that over plain HTTP.
- A native app (C) would add encryption with Focal's key pinned from the QR code (Noise protocol, `snow` crate). For the web page, it would add complexity without protecting much more.

**The protocol:**
- **Focal's identity:** an Ed25519 key pair per install, made when Remote is first turned on. It's stored in the Keychain on the Mac and protected with DPAPI on Windows. It is **not** the release signing key from ADR-036, which must never go near a running app.
- **The QR code:** `http://your-mac.local:7419/pair#k=<Focal's public key>&s=<one-time secret>`. The part after `#` isn't sent to Focal, so it doesn't appear in requests. The secret works once and expires after five minutes.
- **Pairing request:** the phone sends its new public key and a name ("iPhone"), proved with the one-time secret (HMAC). Both screens show a 4-digit code derived from both keys. You compare them and click Allow on the computer.
- **Commands:** `{device, counter, command}` signed by the phone. Focal checks:
  1. the signature, against a paired key;
  2. that the counter is higher than the last one from that device (stops replays);
  3. that the command is on the allowlist.
- **Replies:** a reduced status with on/off, the effect settings and paused or not. **Never** app names, bundle IDs, process IDs or pinned windows. Today's `focal status` includes all of those (`crates/core/src/status.rs:131-154`), so the remote reply needs its own function.

**What Focal checks before reading a request:**
- **Only local addresses:** private IPv4 (`10/8`, `172.16/12`, `192.168/16`), link-local, and IPv6 ULA or link-local; everything else is refused. Many routers let IPv6 traffic in from the internet, so this matters even at home.
- **Limits:** a small maximum request size, a short read timeout (as `READ_TIMEOUT` does today), and a limit of about 10 commands a second per device.
- **Listening:** only while Remote is on. Turning Remote off closes the port.

**The command allowlist:**

| Allowed by default | Allowed if you choose | Never remote |
|---|---|---|
| `on`, `off`, `toggle`, `blur/…`, `tint/…`, `texture/…`, `grain/…`, `grayscale/…`, `mode/…`, `gradient/…`, `blurfree/…`, `app-wide/…`, `peek/…`, `status` | `ignore/<bundle-id>`, `unignore/<bundle-id>` (they edit the settings file) | `quit` (nobody could start Focal again), `settings` and `check-updates` (they open windows nobody is looking at), `pin`, `unpin`, bare `ignore` (they act on "the window in front", which the phone can't see) |

**What you can see on the computer:**
- More settings › Remote lists paired devices, when each was last used, and Remove for each. The menu has "Remove all devices".
- Remote changes are logged with the device name (`Source::Remote` is a new variant in `crates/core/src/command.rs:7`).
- The menu-bar icon briefly shows that a change came from a phone, and VoiceOver announces it.

**Threats:**

| Threat | Defence |
|---|---|
| Someone else on the Wi-Fi sends commands | No paired key, no effect |
| Trusting IP addresses | Not done. They change, they're shared, and on a local network they can be faked. |
| Someone photographs the QR code | One use, five minutes, and Allow on the computer |
| A captured command is resent | The counter |
| The page is altered in transit while you pair (web page only) | Low stakes: an attacker can change your blur. Pair at home; a native app removes this risk. |
| A lost phone | Remove it on the computer |
| A bug in the network code | Rust; a small, mature HTTP crate; request limits; local addresses only; off by default. Add `cargo audit` to CI. |

---

## 6. What it changes in Focal's rules

| Document | Today | With Remote |
|---|---|---|
| ADR-016 | "IPC is local-only and per-user; no TCP port is opened." Network control "not planned". | A new ADR: a local-network port, only while Remote is on |
| ADR-009 | Elevated capabilities are opt-in and explained | Fits as written: Remote is opt-in. On Windows its UAC prompt is explained first. |
| ADR-036, site, README | Focal makes one request a day | Unchanged. Remote sends nothing to the internet; a good line for the site: "Your phone talks to your computer directly. Nothing goes through our servers." |
| `SECURITY.md` | "Never touches the network"; "any network connection" is a security issue | Out of date since 1.5.0 already. Rewrite to list the update check and Remote, and put the Remote listener in scope for reports. |
| ADR-017 | Runtime state isn't in `settings.toml` | Paired devices go in a separate local `devices.toml`, never synced: a synced copy would pair the phone with every machine. |

---

## 7. Other routes, for comparison

- **SSH (works today, no code).** `ssh you@your-mac focal off` already works, because the command-line socket is protected by file permissions, not tied to the login session. iOS Shortcuts has a **Run Script over SSH** action. It's worth a paragraph in the README for power users, but it gives full shell access and is too much setup for most people.
- **Same settings on several computers.** This is sync, not remote control. ADR-017 intended `settings.toml` to be shareable. But today, saving replaces the file by renaming a temp file over it (`crates/core/src/settings.rs:819`), which breaks a symlink into iCloud Drive or Dropbox the first time the panel saves. A `FOCAL_SETTINGS` path, or a "Keep settings in…" choice, fixes that in a day or two. It's independent of Remote.
- **From anywhere, not just the same network.** A later step: Focal keeps an *outgoing* connection to a relay (for example Cloudflare Durable Objects). The phone's signed commands pass through it, and the relay can't read or forge them. The same pairing and keys work. The cost is running a service, and holding a connection open always. Build it only if "same network" turns out to be too limiting.
- **Apple and Microsoft push services.** On the Mac they need a provisioning profile, and Focal would still need its own server to send. On Windows, full support needs MSIX packaging and an Azure app. That's two systems for what the local design does with one.
- **Company management (MDM, Group Policy).** Only relevant if Focal is ever sold to organisations.

---

## 8. Plan

### Spike (about a week, Mac only, throwaway, in `spikes/remote-lan/`)
- A listener on a fixed port, a QR code in a plain window, a bare page with `@noble/ed25519`, pairing, and `toggle`.
- Questions to answer:
  1. Does anything prompt on macOS 27, with the firewall off and with it on?
  2. Do an iPhone (Safari) and an Android phone (Chrome) open `http://your-mac.local:<port>` reliably?
  3. Does Safari on iPhone prompt for Local Network access when it loads a page from the LAN?
  4. Time from tap to blur change.
  5. Does browser storage on an `http://` address keep the key after closing Safari, rebooting the phone, and after "Add to Home Screen"?

### Windows check (2–3 days, same spike)
- On a standard account and on an administrator account, on a Public and on a Private network:
  - the elevated `netsh` rule;
  - listening after it;
  - reading the network category;
  - whether Windows 11 answers `.local` lookups for its own name.

### Feature (about 4–6 weeks part-time)

| Step | What | Time |
|---|---|---|
| 1 | ADR: "Remote control on the local network, paired by QR code" | — |
| 2 | `focal_core::remote_auth`: keys, pairing, `devices.toml`, signature and counter checks, allowlist, reduced status. Shared and unit-tested with no network. | ~1 week |
| 3 | The listener on the Mac and Windows; the Windows firewall rule, network category and block-rule checks | ~1.5 weeks |
| 4 | Panel: More settings › Remote, the QR code, Allow/Deny in the glass panel (ADR-033: no dialogs), the device list, the menu indicator | ~1 week |
| 5 | The phone page: a single bundled HTML file, served from the binary, VoiceOver-friendly | ~1 week |
| 6 | CLI: `focal remote on\|off\|devices\|unpair <name>` | — |
| 7 | `SECURITY.md`, README, site | — |
| 8 | Tests: wrong key, replay, expired secret, command not allowed, non-local source address, oversized request | — |

### Later, only if wanted
- A native iOS and Android app (pinned keys, encryption, widgets, Siri).
- The relay for control from anywhere.

---

## 9. Decisions for you

1. **Web page first, or straight to a native app?** Recommended: web page first. It ships with Focal, works on every phone, and needs no store review.
2. **The port.** Recommended: a fixed default (for example 7419, to be checked for conflicts), with a fallback if it's taken. A fixed port keeps the Windows firewall rule narrow.
3. **Allow `ignore/<app>` remotely?** Recommended: off by default, a per-device switch.
4. **Allow `quit`?** Recommended: no.
5. **Public networks on Windows.** Recommended: don't add a rule for them. Tell the user to mark their home network Private instead of opening Focal on café Wi-Fi.

---

## Sources

- Apple, [TN3179: Understanding local network privacy](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy): incoming TCP needs no access; Bonjour and outgoing local connections do.
- Howard Oakley, [How local network privacy could affect you](https://eclecticlight.co/2026/01/14/how-local-network-privacy-could-affect-you/).
- Apple Support, [Change Firewall settings on Mac](https://support.apple.com/guide/mac-help/change-firewall-settings-on-mac-mh11783/mac); [Digital Trends](https://www.digitaltrends.com/computing/how-to-use-a-firewall-and-stealth-mode-on-a-mac/) and [Tend](https://tendmac.app/guides/mac-firewall) on the defaults.
- Chrome, [New permission prompt for Local Network Access](https://developer.chrome.com/blog/local-network-access) and [Local Network Access guide](https://developer.chrome.com/docs/modern-web-guidance/guides/security/local-network-access); MDN, [Local network access](https://developer.mozilla.org/en-US/docs/Web/Security/Defenses/Local_network_access): Safari and Firefox block it as mixed content.
- [Windows Firewall rules for a LAN app (DEV Community)](https://dev.to/ashwar_sadh_f7abe6f82c8e9/works-on-localhost-silent-from-the-phone-windows-firewall-rules-for-a-lan-app-3o9b), [Windows Firewall inbound rules: installer registration](https://comcomponent.com/en/blog/windows-firewall-business-apps/), [ElderSuite](https://www.eldersuite.com/adult-day-care-resources/windows-firewall-prompt-eldersuite): the alert, block rules for standard users, per-user installs.
- [InformatiWeb: network profiles on Windows 11](https://us.informatiweb.net/tutorials/it/windows/windows-11-change-the-network-profile-used.html), [itechguides](https://www.itechguides.com/how-to-change-network-location-to-private-or-public-in-windows-11-why-domain-is-different/), [4sysops](https://4sysops.com/archives/change-windows-network-profiles-between-public-and-private/): new networks are Public.
- Apple, [Developer ID](https://developer.apple.com/support/developer-id); Microsoft, [Push notifications quickstart](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/push-notifications/push-quickstart) (section 7 only).
- Focal: ADR-009, ADR-016, ADR-017, ADR-033, ADR-036, `SECURITY.md`, `packaging/windows/focal.iss`, and the source files cited inline.

**Not verified, for the spike:**
- Whether Safari on iPhone prompts for Local Network access when it loads a LAN page.
- Whether Android phones resolve `.local` names.
- Whether Windows 11 answers `.local` lookups for its own name.
- Whether browser storage on an `http://` origin survives over time on iOS (Safari can clear site data after a period without use).
