// ==UserScript==
// @name         IANA typography
// @namespace    https://www.iana.org/
// @license      MIT
// @version      1.0
// @match        https://www.iana.org/help/*
// @run-at       document-end
// @grant        none
// @noframes
// ==/UserScript==
(() => {
    'use strict';
    document.querySelectorAll('h1, h2').forEach((heading) => {
        heading.style.setProperty('text-align', 'center', 'important');
    });
    document.querySelectorAll('p').forEach(p => p.style.fontFamily = 'monospace');
})();
