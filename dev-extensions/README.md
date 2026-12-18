# Optional toolbar tools

Choose a single file from [packages](packages) under **Settings → Extensions → Open package…**.
Check the listed permissions before installing. Every new tool starts disabled.
The browser never scans this directory. These files are excluded from Cargo packaging.

## Build and verify

Run from the Browser checkout with Python 3 and a built Browser.

```sh
python3 dev-extensions/package.py
(cd dev-extensions/packages && sha256sum -c SHA256SUMS)
python3 tools/check_extensions.py
```

Each source directory contains a format 1 manifest and an icon. The packer
embeds the SVG, sorts keys, writes deterministic UTF-8 JSON with a final newline
and records SHA-256 over the **entire file**. Browser validates the result
independently. Its review fingerprint describes the normalized snapshot, so it
can differ from the file hash. Neither digest authenticates a publisher.
Distribute each JSON file separately with its expected hash through a trusted channel.

## Format rules

See [manifest permissions and limits](../docs/extensions.md). Keep the ID stable
and increase the numeric version to update. The capability, approved origins,
menu registrations and panel bindings must remain the same. Use a single 24×24
SVG with bounded paths or circles. Scripts, styles and references are refused.

## Native right-click menus

An optional `contextMenus` permission requires 1–4 entries under `context_menus`.
An entry such as `{"title":"Open reading tools","context":"selection"}` opens
the tool without passing selected text. Other contexts are page, image, media
and link. The image, media and archive tools also support their built-in shortcuts.

## Build your own native popup

Use `"toolbar_action":"panel"` with `toolbarAction` and a `panel` list.
Each entry names a label and a fixed display binding, for example
`{"label":"Wrap code","binding":{"effect":"wrap","selector":"pre"}}`.
The browser renders controls and checks each change against the active page.
