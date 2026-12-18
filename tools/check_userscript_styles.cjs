// Offline parity oracle for three pinned, developer-authored examples only.
// It is NOT a general userscript runner. Imported text is never evaluated by Enzim.
"use strict";
const { JSDOM } = require("jsdom");
const assert = require("node:assert/strict");
const fs = require("node:fs"), path = require("node:path"), crypto = require("node:crypto");
const read = f => fs.readFileSync(f,"utf8");
const fixture="<h1>Heading</h1><h2>Section</h2><p>Reader</p>";
const action=read(path.join(__dirname,"../src/extensions/action.js"));
const sources = [
    ["iana-reading","bdf51e13d0e77ec778065e8b83f1c4d942fc782bb4e7b07eb55af3d61f66bdb4","https://www.iana.org/help/example-domains"],
    ["iana-type","c19311faf91c1c1e6984971b61eed0b3e6d5b31434d7e79fb07c3afbd0c0d86a","https://www.iana.org/help/example-domains"],
    ["mdn-headings","e97cb25baa2e76cf24b7e84cab382121678fd2cffb507480e2ab919099112a45","https://developer.mozilla.org/en-US/docs/Web/HTML"],
];
let declarations=0;
for(const [name,hash,url] of sources){
    const original=read(path.join(__dirname,"../examples/extensions/",name+".user.js"));
    assert.equal(crypto.createHash("sha256").update(original).digest("hex"),hash);
    const recipe=JSON.parse(read(path.join(process.argv[2],name+".json")));
    const newWindow=()=>new JSDOM(fixture,{runScripts:"outside-only",url}).window;
    const source=newWindow(), browser=newWindow();
    try{
        const css = text=>{
            const sheet=source.document.createElement("style");
            sheet.textContent=text;
            source.document.head.append(sheet);
            return sheet;
        };
        source.GM_addStyle=css; source.GM={addStyle:css};
        source.eval(original);
        const rules=[];
        function add(selector,style){
            for(let i=0;i<style.length;i++){
                const k=style[i];
                rules.push([selector,k,style.getPropertyValue(k).trim()]);
            }
        }
        const originalStyles=source.document.styleSheets;
        for(const sheet of originalStyles)for(const r of sheet.cssRules)for(const s of r.selectorText.split(","))add(s.trim(),r.style);
        for(const el of source.document.querySelectorAll("[style]"))add(el.tagName.toLowerCase(),el.style);
        const invoke=op=>browser.eval("("+action+")("+JSON.stringify({origin:browser.origin,href:url,operations:[op]})+")");
        invoke({op:"recipe",recipe});
        browser.dispatchEvent(new browser.Event("load"));
        const actual=Array.from(browser.document.styleSheets[0].cssRules).map(r=>{
            assert.match(r.selectorText,/:not\(input/);
            const first=r.style[0];
            assert.equal(r.style.getPropertyPriority(first),"important");
            return [r.selectorText.split(":not")[0],first,r.style.getPropertyValue(first).trim()];
        });
        assert.ok(rules.length);
        assert.deepEqual(actual.sort(),rules.sort());
        declarations+=actual.length;
        invoke({op:"reset"});
        assert.equal(browser.document.styleSheets.length,0);
        console.log(name+": "+actual.length+" original literal declarations matched; reset removed the translated sheet.");
    } finally {source.close();browser.close();}
}
console.log("Passed: "+declarations+" declarations from 3 pinned examples (DOM fixture, not Tampermonkey runtime).");
