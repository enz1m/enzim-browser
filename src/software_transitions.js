// The engine draws page transitions only with GPU compositing and ends the page without it.
(() => {
    delete Document.prototype.startViewTransition;
    // The last rule in a document decides about transitions to another page.
    const rule = new CSSStyleSheet();
    rule.replaceSync("@view-transition { navigation: none; }");
    const skip = () => {
        const others = document.adoptedStyleSheets.filter((sheet) => sheet !== rule);
        document.adoptedStyleSheets = [...others, rule];
    };
    skip();
    window.navigation?.addEventListener("navigate", skip);
})();
