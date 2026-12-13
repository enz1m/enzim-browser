# Local extensions · format 1

This alpha implements an Enzim-specific, declarative extension format. It
does **not** load Chrome CRX, Firefox XPI, MV3 manifests, arbitrary JavaScript,
native helpers or remote code. A local file selects browser-owned actions
and sites. Extensions cannot subscribe to network events, read arbitrary
page contents or obtain login details. Browser-drawn [toolbar tools](extension-tools.md)
can perform specific operations such as reviewing direct media URLs on request. Only install extensions you trust: blocking scripts,
fonts or styles can still break pages.

## Install or author a package

The [developer kit](../dev-extensions/README.md) contains ten independent packages,
their source manifests and artwork, and a deterministic packer. Browser never
scans a package directory. The production binary contains only the host.

[Chrome actions](https://developer.chrome.com/docs/extensions/reference/api/action) and [Firefox popups](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/user_interface/Popups) informed the toolbar. Chrome's [icon manifest](https://developer.chrome.com/docs/extensions/reference/manifest/icons) does not accept SVG, while [Firefox's icon format](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/manifest.json/icons) can. Enzim supports its own restricted SVG geometry only. It reconstructs either an outline or literal flat-color layers from bounded paths and circles. The host tints outlines but keeps the reviewed flat colors. Neither original XML nor paths reach the renderer. Unknown symbols, active markup, external content, invalid coordinates, traversal or symlinks fail the review. Missing artwork uses the puzzle symbol. See the [package guide](../dev-extensions/README.md#format-rules) for exact authoring rules.

## Try an example

1. Build the browser following [Development](development.md). Optional offline
   review: `tools/browser --check-extension examples/extensions/quiet-wiki.json`.
   The binary also accepts `--check-extension PATH`. Neither command installs
   anything. In a default build, review also compiles and reloads any network
   rules in a temporary WebKit cache. Status 2 means invalid input; status 1
   means a native check could not complete.
2. In a regular window, open **Settings → Extensions → Open package…**. Select
   a file in [examples/extensions](../examples/extensions). Confirm **Install disabled** after review. Newly added
   extensions are **off**. Review the exact sites, actions and request
   destinations before switching one on.
3. Reload open pages to observe the new policy. Use the same switch to
   disable it, or **Remove** to uninstall. To update without losing settings, open and review a strictly newer numeric version of the same ID with identical scope, permissions and actions. Names, manual presets and panel labels may change, but panel effects, targets and their ordering are immutable across updates. The fingerprint is not a signature. The profile stores a validated
   snapshot, not the path. Subsequent file edits cannot expand a grant.

| File | Visible effect |
| --- | --- |
| [wrap-code.json](../examples/extensions/wrap-code.json) | Wrap long code and underline links on MDN and the Rust documentation site. |
| [quiet-wiki.json](../examples/extensions/quiet-wiki.json) | Block image and media loads from upload.wikimedia.org while browsing English Wikipedia. Mute initial autoplay elements. |
| [login-shortcut.json](../examples/extensions/login-shortcut.json) | On verified GitHub and GitLab sign-in pages, right-click an editable field and select **Choose saved login…**. The browser's own password manager must be set up and autofill enabled. |

Enabled and disabled entries persist per browser profile and synchronize
across its regular windows. No extension runs in a private window, a
named container or a routed non-default web profile. Newly issued commands
are checked against the current policy. Styles can update live; requests
already in flight are not undone, and already muted elements remain muted
until unmuted or reloaded. If a tab reports a policy error, reload it. If
that fails, disable the extension before retrying.

## Write an extension

Use a regular UTF-8 JSON file, at most 16 KiB, not a symlink. Start from any
example. The following fields are required:

- `enzim_manifest_version`: the number `1`.
- `id`: unique within the profile, 1–48 lowercase ASCII letters, digits
  or hyphens, first character a letter.
- `name`: 1–48 ASCII letters, digits, spaces, underscores, dots, plus or hyphens,
  without leading or trailing whitespace. `version`: up to 20 ASCII
  characters, one or more dot-separated groups of digits.
- `host_permissions`: for non-toolbar packages, 1–8 distinct `https://host.example/*` patterns. Use
  canonical lowercase ASCII DNS names (including punycode), no wildcards,
  IP literals, credentials, explicit ports, or path restrictions. Subdomains
  need separate entries. Localhost and common local suffixes are rejected.
  This syntax check does not replace Enzim's network destination guard.
- `permissions`: the distinct permissions actually used. Unknown fields,
  mismatched capabilities, duplicate actions and unknown values are refused.

Each permission requires its corresponding field:

| Permission | Field and scope |
| --- | --- |
| `toolbarAction` | A single `toolbar_action` selects a [browser-owned menu](extension-tools.md). May be combined only with `contextMenus`. For YouTube actions list exact approved YouTube hosts; gain and cache require an empty list; all other tools may be narrowed to exact sites. Authors may [compose native panels](../dev-extensions/README.md#build-your-own-native-popup) using validated switches and sliders. No implicit automatic grants. |
| `page` | `page`: array of `wrapCode`, `underlineLinks`, `relaxSpacing`, `reduceMotion`, `muteAutoplay`. Top frame only. The first four select fixed user styles. The last runs fixed browser code at document end, in a named isolated world, on the first 256 matching autoplay elements. No observers or background work. WebKit match patterns are host-scoped, not a per-port grant. |
| `declarativeNetRequest` | `block`: 1–8 objects. Each `request_host` specifies an exact destination hostname, with a nonempty `resource_types` subset of `image`, `media`, `font`, `script`, `style-sheet`. One reviewed rule combines an HTTPS destination and the approved HTTPS top sites, using default-port URL prefixes. It can affect matching subresources initiated by a child frame under that top site. Only a block action is supported. No callbacks, headers, cookies, bodies, rewrites, redirects or main-document blocking. |
| `passwordPicker` | `password_picker: true` contributes only a native menu command. A user click rechecks the visible active tab, reported and displayed HTTPS origin (default port), TLS, login document, profile, grant and manager settings. Existing browser controls handle unlock, selection and fill. No extension receives a credential, form value, vault listing or even a callback. |

There are at most 16 entries per profile. A registry change validates the
snapshot once and builds an immutable plan shared across tabs. Up to 128
rules become **one** additional native content-filter list. Existing shield
lists are kept separate; turning shields off does not turn extensions off.
WebKit compiles the list through the existing cache keyed by its content.
Changing the extension list invalidates spare tabs and updates living
regular views. A discarded tab receives the new policy on restore. No
extension worker or per-request Rust/JavaScript callback is introduced.
A requested cookie choice can wait up to 15 seconds for a known banner.

## Verification

Run the following on a provisioned checkout, with the pinned SDK and runtime and the source checkout:

```sh
tools/build
tools/test extension -- --test-threads=1
python3 tools/check_extensions.py
python3 -m unittest discover -s tools -p 'test_*.py'
node tools/check_extensions.cjs
```

For a real browser smoke test on a sandbox-capable Linux desktop:

1. In a disposable, isolated test environment, serve
   [the static lab](../tools/fixtures/extension-lab) at
   `https://extensions.example.test/` and `https://other.example.test/`
   on loopback using a **trusted development certificate**. Do not ignore
   certificate errors, disable sandboxing or change production network
   safeguards. Approve only the intended test address if Enzim prompts
   for local access. Use a fresh browser profile, no real accounts.
2. Load the fixture with caching disabled. Before enabling the lab's
   `manifest.json`, expect no wrapping, an unmuted element and an image
   request. After enabling and reloading the allowed host, expect
   `pre-wrap`, muted autoplay, an underlined link, and no request for
   `mark.svg` in the test server's log. Repeat with shields on and off.
3. With the browser's password manager and autofill enabled, focus a sign-in
   field and right-click to open the native login picker. Only use synthetic
   accounts. Check that the menu command cannot act after navigation,
   disabling the extension or switching tabs.
4. Verify the other host, a container and a private window retain baseline
   behavior. Check a second regular window, restart, and discard/restore.
   Disable or remove, reload, and confirm the image loads and wrapping,
   muting and the shortcut are gone.

## Why this design

Chrome separates [API and host permissions](https://developer.chrome.com/docs/extensions/develop/concepts/declare-permissions);
Firefox likewise supports [site grants](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/manifest.json/host_permissions).
Both [Chrome's network rules](https://developer.chrome.com/docs/extensions/reference/api/declarativeNetRequest)
and [Firefox's declarative API](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/declarativeNetRequest)
inform the bounded, browser-matched block list here. An isolated world
separates globals, **not the DOM** ([Chrome](https://developer.chrome.com/docs/extensions/develop/concepts/content-scripts),
[Firefox](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Content_scripts)).
That is why extension authors cannot supply scripts or CSS. Password-saving
preferences in [Chrome](https://developer.chrome.com/docs/extensions/reference/api/privacy)
and [Firefox](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/privacy/services)
do not themselves provide an API for reading saved credentials. Enzim keeps
the picker and all secrets inside its existing [password manager](password-manager.md).

### Native popup presentation

Optional toolbar-only popup_style declares a native layout and a reviewed accent token.
The current host theme is read for each view; the extension cannot force light or dark.
Changing these visual fields does not expand an existing permission set. Legacy outlines
keep their original canonical bytes. Compatible 1.2 updates preserve 1.1 rules and pins.
Unknown layout fields and CSS values are rejected.

## Future store integration

No URI handler is registered and no signing authority is configured.
Reserve `enzim-extension://install/<id>` for an explicit handoff to a regular
window. The handler should accept only a canonical package ID, resolve it
against a trusted catalog, and refuse arbitrary download URLs or file paths.

The proposed entry point is `review_store_install(id, bytes, signature, verifier)`.
Require `verifier.verify(id, bytes, signature)` to authenticate the exact bounded
package bytes and expected publisher before parsing. Fail closed if verification
is unavailable. Parse with `Manifest::parse_in(bytes, None)` to prohibit sibling
files, check the signed ID and version against the manifest, then pass the
snapshot to the same review flow as `ExtensionCommand::Loaded`. Carry verified
provenance into the review and persist publisher identity for update checks.
Keep the explicit install confirmation, disabled default and scope checks.
