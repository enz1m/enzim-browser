# Custom Scripts · portable display changes

Enzim translates a **subset** of local Tampermonkey-format files, not arbitrary
JavaScript. It reads a file once. No original code is saved, loaded into WebKit
or given access to the page. A file with an unsupported statement fails as a
whole: no silent partial import.

1. Install the separate Custom Scripts package. Open a matching **public HTTPS**
   page in a normal tab. For the first two samples, try
   [IANA's example domains](https://www.iana.org/help/example-domains).
2. Open **Custom Scripts → Review .user.js or JSON…**. Select a local file.
   Check the site, paths, exclusions, timing and every display step. Use the
   temporary outline to inspect targets or apply once before you save a rule.
3. Save only if you want automatic activation. Reload to check the chosen timing.
   Pause or forget the rule to remove its authority. Changing a rule requests
   cleanup in existing documents. Reload if an old page still shows a change.
4. For a terminal-only review from a prepared checkout, run:

       tools/browser --check-userscript examples/extensions/iana-reading.user.js https://www.iana.org

   This prints normalized JSON without installation or script execution.
   Use an origin without trailing slash. The JSON is also suitable for review
   in the recipe editor. Exit status 2 indicates unsupported input.

## Included portable examples

| File | Mechanism | Scope and timing |
| --- | --- | --- |
| [IANA reading](../examples/extensions/iana-reading.user.js) | GM_addStyle; literal multiline stylesheet | /help/ and /domains/ except contact; document-start |
| [IANA typography](../examples/extensions/iana-type.user.js) | @grant none; querySelectorAll, setProperty and style assignment | /help/; document-end |
| [MDN headings](../examples/extensions/mdn-headings.user.js) | GM.addStyle; selector list | [MDN English docs](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/img) except Glossary; document-idle |

These examples are locally authored, not downloaded community programs.
Reference: [Tampermonkey metadata, grants, timing and style API](https://www.tampermonkey.net/documentation.php?locale=en).
The tests below check a common subset, not execution in a Tampermonkey installation.

## Compatibility contract

- One UTF-8 regular file up to 16 KiB, no symlink. Start with the conventional
  UserScript header. One @name containing up to 40 ASCII letters, digits,
  spaces, dots, underscores or hyphens. Versions, authors, descriptions, license,
  namespaces, homepage, support and icon metadata are informational only.
  No icon download, automatic update, external dependencies or remote resources.
- 1–8 distinct @match / @include entries plus up to eight @exclude /
  @exclude-match entries. **All** must be on the current exact origin.
  Use an absolute path of letters, digits, dot, underscore, hyphen or slash;
  at most 160 bytes and optionally a single trailing * for prefix matching.
  No wildcard schemes or hosts, regular expressions, dot segments, internal
  wildcards or query patterns. Query strings and fragments are ignored at
  runtime. Exclusions win. Only top-frame documents, even without @noframes.
- @run-at document-start, document-end or document-idle (default).
  Start can wait for the first document node when constructed sheets are
  unavailable; idle waits for load, not a byte-for-byte replication of
  Tampermonkey scheduling. Display paths are rechecked on navigation events
  and with a 500 ms fallback for same-document changes.
- A single grant of none, GM_addStyle or GM.addStyle. Omission behaves as
  none. The latter two names accept literal CSS only and must match the grant.
  Single and double quotes or a non-interpolated template literal; no escapes.
  Simple function and arrow IIFEs, comments and use strict are recognized.
  DOM changes support literal getElementById or ID querySelector assignments,
  querySelectorAll(...).forEach(...) and style.setProperty. No general
  expressions, unsafeWindow, script-level network, storage, listeners, remote
  code, credentials or dynamic execution.
- Each selector × declaration produces one step (1–12). Use a simple .class
  or #id, or main, article, aside, pre, code, p, nav, footer, header,
  blockquote, figure, section or h1–h3. No combinators or pseudo-selectors.
  The accepted property/value pairs are display:none, white-space:pre-wrap
  or normal, max-width:96vw or none, font-size:1.2em, outline:3px solid
  #d88a21, text-align:center or justify, line-height:1.7,
  text-decoration:underline, font-family:monospace, font-weight:bold and
  font-style:italic.
- Output is a **persistent, revocable stylesheet** rather than a one-shot DOM
  edit. It affects later matches, adds important priority, adds overflow-wrap
  for pre-wrap, and excludes form controls, dialog or editable targets and
  many containing elements. Normal CSS inheritance still applies. Never rely
  on a display rule to protect content. The site can observe visible changes.
  Origin and timing validation also applies to JSON imports.

## Offline checks

From the checkout after building, use disposable directories and Node with
jsdom 26.1.0 available (not an application dependency):

    reviews=$(mktemp -d)
    python3 -B tools/check_userscripts.py "$reviews"
    node tools/check_userscript_styles.cjs "$reviews"

The second test runs **only** the three pinned, developer-authored examples
in offline fixtures with style shims. It compares their literal declarations
to the browser's emitted styles and verifies cleanup. Never use untrusted
scripts as test code.
