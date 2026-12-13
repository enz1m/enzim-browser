// ==UserScript==
// @name Quiet article
// @match https://example.org/*
// @grant GM_addStyle
// @run-at document-end
// ==/UserScript==
GM_addStyle("aside { display: none !important; }");
GM_addStyle("article { max-width: 96vw; }");
