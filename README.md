# enzim Browser

A native Linux web browser built with Rust, enzUI, and WPE WebKit. It is in
alpha and intended for development and review.

[enzim Browser on enzim.dev](https://enzim.dev/apps/browser)

<table>
  <tr>
    <td align="center"><a href="docs/screenshots/window-light.png"><img src="docs/screenshots/window-light.png" width="390" alt="Vertical tabs and an encyclopedia page, light"></a><br><sub>Vertical tabs · Light</sub></td>
    <td align="center"><a href="docs/screenshots/window-dark.png"><img src="docs/screenshots/window-dark.png" width="390" alt="Vertical tabs and an encyclopedia page, dark"></a><br><sub>Vertical tabs · Dark</sub></td>
  </tr>
  <tr>
    <td align="center"><a href="docs/screenshots/top-tabs.png"><img src="docs/screenshots/top-tabs.png" width="390" alt="Horizontal tab strip over KDE Plasma"></a><br><sub>Top tabs · Light amber</sub></td>
    <td align="center"><a href="docs/screenshots/icon-rail.png"><img src="docs/screenshots/icon-rail.png" width="390" alt="Icon-only tab rail with site favicons"></a><br><sub>Icon rail · Dark violet</sub></td>
  </tr>
  <tr>
    <td align="center"><a href="docs/screenshots/grain.png"><img src="docs/screenshots/grain.png" width="390" alt="Dark rose grain frame around the GNOME website"></a><br><sub>Grain frame · Dark rose</sub></td>
    <td align="center"><a href="docs/screenshots/immersive.png"><img src="docs/screenshots/immersive.png" width="390" alt="Full-height page with the immersive sidebar revealed"></a><br><sub>Immersive view · Dark teal</sub></td>
  </tr>
  <tr>
    <td align="center"><a href="docs/screenshots/assistant.png"><img src="docs/screenshots/assistant.png" width="390" alt="Assistant panel displaying an example reply alongside a web page"></a><br><sub>Assistant · Dark blue</sub></td>
    <td align="center"><a href="docs/screenshots/privacy.png"><img src="docs/screenshots/privacy.png" width="390" alt="Per-site privacy controls open over a web page"></a><br><sub>Site privacy · Dark green</sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><a href="docs/screenshots/capture.png"><img src="docs/screenshots/capture.png" width="390" alt="Save page dialog with Full-page PNG selected"></a><br><sub>Page capture · Light orange</sub></td>
  </tr>
</table>

Click a screenshot to enlarge. The Assistant shows a sample conversation.

## What you can do

- Arrange tabs across the top or in a sidebar. Pin and group tabs, or use
  immersive mode to give the page more room.
- Separate browsing with named profiles, private windows, and containers.
  Manage per-site permissions, cookie storage, and content blocking.
- Save and fill logins with the encrypted browser vault, desktop keyring, or
  Bitwarden. Import bookmarks, history, and passwords from supported browsers.
- Open PDFs and local documents, manage downloads, and use developer tools.
  Capture an entire web page as PNG or export it as PDF, HTML, or MHTML.
- Open the optional Assistant beside a page or connect the browser to the
  enzUI Agent Center with per-function consent.

[Features and shortcuts](docs/features.md) ·
[Appearance](docs/appearance.md) ·
[Privacy and storage](docs/PRIVACY-DESIGN.md) ·
[Alpha limitations](docs/alpha-status.md)

## Privacy and content blocking

- Balanced protection blocks ads and trackers by default. WebKit filters
  matching network requests using built-in lists including EasyList and
  EasyPrivacy. Cosmetic rules hide supported on-page ads.
  Strict mode extends blocking to first-party requests.
- Open the shield to adjust ad, tracker, and other privacy controls for a
  website. The browser also supports tracking prevention, third-party cookie
  blocking, and tracking-parameter cleanup.
- Use containers to separate site storage. Private windows keep their history
  and sessions temporary. Files you explicitly download or export stay on disk.

See the [privacy and filtering guide](docs/PRIVACY-DESIGN.md) for details.

## Install the Flatpak

Add the enzim Apps remote and install Browser on an x86-64 Wayland desktop:

```sh
flatpak remote-add --user --if-not-exists enzim https://flatpak.enzim.dev/enzim.flatpakrepo
flatpak install --user enzim dev.enzim.Browser
```

Flatpak installs the WebKit Platform from the same remote. Browser uses
software rendering when the graphics driver is unavailable. For Mesa hardware
acceleration, install the matching extension in the same Flatpak installation:

```sh
flatpak install --user flathub org.freedesktop.Platform.GL.default//26.08
```

See the [Flatpak build guide](docs/development.md#build-the-flatpak) to rebuild the
package.

## Build from source

Use a Linux desktop with Wayland and a systemd user manager, Rust 1.95 or
newer, Python 3, a C toolchain, and `pkg-config`. Install the development
libraries for enzUI, libcurl, OpenSSL, and SQLite. The prebuilt WebKit runtime
and development SDK are qualified for Arch Linux x86-64.

From a workspace directory, clone the browser and the SDK launch tools:

```sh
git clone https://github.com/enz1m/enzim-browser.git apps/enzim-browser
git clone https://github.com/enz1m/enzim-webkit-rs.git
git -C enzim-webkit-rs checkout --detach 54f565b33b585b2b275a5f30fe795eab7766825b
```

[Verify and unpack the WebKit v0.1.6 archives](docs/development.md#prepare-the-native-runtime)
into `browser-deps/` beside `apps/` and `enzim-webkit-rs/`. Then build and run:

```sh
cd apps/enzim-browser
python3 tools/prepare_bitwarden.py
cargo fetch --locked
../../browser-deps/enzim-webkit-sdk-v0.1.6-archlinux-x86_64/bin/enzim-webkit-env ./tools/build
./tools/browser https://example.org/
```

Cargo fetches the Rust dependencies from the public revisions recorded in
[DEPENDENCIES.json](DEPENDENCIES.json). See the [development guide](docs/development.md)
for focused checks and desktop registration.

## Launch options

```sh
./tools/browser ./report.html ./document.pdf
./tools/browser --private-window
./tools/browser -P
./tools/browser --create-profile Work
./tools/browser --profile Work https://example.org/
./tools/browser --sign-in-window https://id.example.org/authorize
```

`--sign-in-window` is for other programs. It shows one address in a temporary
window that keeps nothing, and closes when the caller closes its standard input.
See [temporary sign-in windows](docs/features.md#temporary-sign-in-windows).

[All documentation](docs/README.md) ·
[Contributing](CONTRIBUTING.md) ·
[Changelog](CHANGELOG.md)

The application is [MIT licensed](LICENSE). Bundled filter inputs, connectors,
and native dependencies have separate [third-party notices](THIRD_PARTY.md).

## Passwords integration

See [shared website logins](SHARED-WEBSITE-LOGINS.md) for fresh defaults, existing System keyring copies, privacy, and manual desktop acceptance.

## Community

Questions, ideas or something to show? Join the [enzimOS forum](https://forum.enzim.dev).
