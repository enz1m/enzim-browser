# Shared website logins

Use Passwords 0.2 and Browser 0.1.38 together.

## Fresh setup

On enzimOS, in **Default** with no credentials
configuration, local vault or System revision, Welcome → Passwords defaults to
**Passwords (oo7)**. Browser only, Not now or Bitwarden remain explicit choices.
Use an unlocked, protected oo7 Login keyring. Install both as Flatpaks or run both natively with matching XDG directories.
The Flatpaks share a runtime subdirectory for a lock and generation marker.
They access the desktop Login collection directly through Secret Service.
This is separate from the per-app Secret portal. No peer authenticates the
other app. Other authorized keyring clients may read both documents. There is no pairing service, account
registration, network synchronization, clipboard reader, extension or MCP API.
If the required collection cannot be opened with an encrypted session, sharing
fails closed. Do not use a passwordless collection.

* Browser → Passwords: accept the normal save offer for an eligible HTTPS login
  in the default session with **Passwords + system keyring** as its destination.
  Open Passwords or return to its list and use Refresh shared logins. The shared
  row uses a globe. Nothing is taken from a form without the normal save action.
* Passwords → Browser: New → Website login → enter a title, HTTPS site, account
  and password → Save shared login. Open the same HTTPS origin in the default
  session. Unlock the System provider if requested and explicitly choose the
  matching login in the usual fill UI. No automatic form submission. Existing
  private-window policy applies; it is off by default for private windows.
* Changes and deletions to shared rows affect both apps. This is one item,
  not two synchronized copies. An external change can invalidate the browser's
  System authorization. Reopen that provider and choose the fresh suggestion;
  an already open Passwords list refreshes on refocus or manual refresh, and a
  stale shared edit must be reopened. It is not a live cross-window feed.
* The Passwords app PIN gates that app only. It does not block an authorized
  browser from filling shared logins. The Login collection controls protection
  at rest. Secret Service cannot attest encryption at rest or isolate two
  authorized clients of the same user. Do not assume external keyring lock
  immediately erases a displayed record or revokes an already issued fill.

## Existing installations

Settings are not silently migrated. Under Browser → Passwords → Password settings
and connections, use Providers → Add system keyring if needed. Under **Autofill
and local vault settings**, enable **Share website logins with Passwords**.
Set System as Default save destination if wanted; saving to a connected remote
account, including Bitwarden, or to Browser vault stays separate.

**Existing System logins stay profile-only even after enabling sharing.** In
Default, open one eligible saved System login for editing, choose **Copy saved
login to Passwords…**, then **Confirm separate copy**. This copies the saved
version, not unsaved edits. Browser will list both records; use the one labeled
Passwords · shared for future changes. The original is not linked, renamed or
deleted. Duplicate (origin, account) conflicts are rejected, never overwritten.
Do not copy a stale original over a newer shared entry. There is no bulk action.

* Browser-vault passwords and third-party accounts are not read or moved by
  Passwords. To share a specific one, deliberately create a Website login after
  checking the exact destination. There is no automatic conversion.
* Old Passwords logins and imports remain private. A private login has its own
  reviewed **Create shared copy** action. If a code is attached, it is explicitly
  omitted; the original and code stay private. Use Private login for a combined
  login and code. Keys, notes, TOTP seeds and passkeys are never shared.
* Container, other-profile and rich Browser records stay separate. Browser's
  pre-existing encrypted export and CSV controls do not export shared logins.
  Passwords encrypted backup includes **private entries only**. Shared records
  depend on the Login keyring; coordinate recovery with the desktop's supported
  process. Removing the relationship is not deletion.

## Implementation and trust boundary

The two copies of web_logins.rs must stay byte-identical. One exact match in
the default Login collection is required. The fixed label and attributes
(application org.enzimos.WebLogins, schema website-only-v1, hash of the default profile scope) expose existence, profile linkage and change timing, never the site
or account. A provider-added binary content-type attribute is allowed. The
secret is one versioned, bounded document (500 rows, 512 KiB), with random ID,
title, canonical HTTPS origin, username and password only. It omits paths, URL
queries, tags, notes, OTP, private app data, history, keys and settings.

Cooperating local clients serialize read-modify-verify transactions with an
exclusive nonblocking file lock. An owner-only generation marker is replaced
before publication, invalidating browser leases even before watch events. Writes
reload under lock, compare generations, rotate the affected reference on each
edit, validate duplicates and bounds, change just that row and verify the result.
The files hold no vault material. A busy, stale or ambiguous result requires a
fresh read. A timeout/cancel after dispatch may have committed. Secret Service
has no cross-client CAS: no protection is claimed against out-of-protocol writes,
same-user malware, provider replacement or an untrusted local filesystem.
No website receives a credential outside Browser's normal, user-selected fill.
Site scripts can see values once filled. This is not phishing protection.

## Acceptance on a disposable desktop

Use a fresh protected Login keyring and generated accounts. Check welcome choices,
service absent, locked, denied, normal session unlock, both save directions,
focus refresh, edited and deleted rows, stale editor, app PIN, cancellation,
reopen, private-window policy, separate profile/container, alternative HTTPS
port, trusted-frame focus, and the non-destructive per-item copy. Verify denied
operations never create a fallback store. Never test against personal data.
