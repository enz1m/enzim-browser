// ==UserScript==
// @name         MDN headings
// @namespace    https://developer.mozilla.org/
// @license      MIT
// @version      1.0
// @match        https://developer.mozilla.org/en-US/docs/*
// @exclude-match https://developer.mozilla.org/en-US/docs/Glossary/*
// @run-at       document-idle
// @noframes
// @grant        GM.addStyle
// ==/UserScript==
(() => {
    "use strict";
    GM.addStyle(`h1, h2 { font-style: italic; text-decoration: underline; }`);
})();
