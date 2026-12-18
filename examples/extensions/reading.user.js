// ==UserScript==
// @name Read articles
// @match https://example.org/articles/*
// @exclude https://example.org/articles/compose*
// @grant none
// @run-at document-idle
// ==/UserScript==
document.getElementById("sidebar").style.display = "none";
document.querySelectorAll("p").forEach(el => el.style.lineHeight = "1.7");
document.querySelector("#code-sample").style.fontFamily = "monospace";
