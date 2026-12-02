# Tab memory management

The browser enables WPE GPU-process compositing on the native owner thread
before creating a session. GPU frame presentation remains enabled. The GPU
process paints and composites every page and creates the buffers they are
shown in, so a web process loads the graphics driver only when its page uses
WebGL or plays video. The selected
runtime is pinned in [DEPENDENCIES.json](../DEPENDENCIES.json). Its source
patches and source bundle are maintained in the WebKit SDK.

The tab-memory policy samples system and cgroup availability and memory pressure
once a second. A tab hidden for four seconds gets one garbage collection while
it remains hidden, provided it is idle and silent. Eight seconds after the last
page is hidden, the web process releases unused JavaScript heap pages, decoded
images and nonessential script caches while retaining style, layout and tiles.
After thirty seconds without a script-text read, hidden processes can release
disk-backed script text or compress in-memory sources of at least 16 KiB.

Loading or playing audio postpones trimming. **Settings → Memory → Background
tabs** controls additional cache releases. A tab repaints when shown after a
cache release.

| Setting | Most recently shown hidden tabs | Other hidden tabs | Later releases | Discard under moderate pressure |
|---|---|---|---|---|
| Aggressive (default) | — | 15 s | 5 min, then every 30 min | after 10 min |
| Balanced | 5 most recent: 1 min | 15 s | 5 min, then every 30 min | after 10 min |
| Relaxed | 10 most recent: 5 min | 1 min | 10 min, then every 30 min | after 30 min |

A tab that is no longer among the most recent ones releases on the other tabs'
schedule, at once if that time has passed.
These releases preserve the running document. Hidden GPU frames are dropped
without waiting for this schedule. A release drops the tab's tiles, and the GPU
process then asks the graphics driver for that memory, which the driver would
otherwise keep until something else is drawn. The window's own renderer gives
back the textures of an animation ten seconds after it ends.

Under critical pressure, the least recently visible eligible tab is discarded,
at most one per tick. Under moderate pressure it must have been hidden for
ten minutes. Visible tabs, audio-playing tabs, pinned tabs and tabs with user
edits are protected. Pending native operations, active downloads, loading pages
and open developer tools also prevent discarding. Pin protection is published
through the shared admission state before command processing.

Form-edit detection uses one trusted input notification per document, including
embedded frames, and carries only a boolean. It has no timer and sends no field
contents. The flag remains conservative until explicit navigation. Native
credential filling and IME editing also protect the page.

Discarding hides the page before consuming its session, cancels favicon work,
and drops held compositor frames. The tab retains the engine’s history/form/
scroll snapshot in memory. It keeps its title and address in the browser’s
existing tab state. Activating it creates a new session in the same profile,
reapplies privacy, permissions, theme, zoom and content filters, then restores
the snapshot. Resizing a discarded background tab does not revive it. Theme,
zoom and vault-refresh changes preserve discarded state. Retained privacy and
permission preferences are reapplied when restoring the session.

The default policy has no age-only Memory Saver timeout. Ordinary background
tabs remain loaded unless memory pressure calls for discarding. Closing a tab
also drops its retained snapshot. Snapshots are not added to session JSON or
written to disk by this feature.
