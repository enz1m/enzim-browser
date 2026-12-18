// ==UserScript==
// @name         IANA reading mode
// @namespace    https://www.iana.org/
// @version      1.0.0
// @description  Give IANA documentation a stronger typographic hierarchy.
// @license      MIT
// @match        https://www.iana.org/help/*
// @include      https://www.iana.org/domains/*
// @exclude      https://www.iana.org/help/contact*
// @run-at       document-start
// @noframes
// @grant        GM_addStyle
// ==/UserScript==
(function () {
    'use strict';
    GM_addStyle(`
      h1 { text-align: center; text-decoration: underline; }
      p { font-size: 1.2em; line-height: 1.7; }
      h2 { font-style: italic; }
    `);
})();
