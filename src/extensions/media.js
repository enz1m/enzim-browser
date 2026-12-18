// Browser-owned code, supplied only for native Media Saver gestures.
// No cross-origin access, ambient authentication, general URL fetch, renderer
// bridge or transfer on startup. A new review is required for every operation.
function reviewedMedia(op, state, discover, href, origin) {
    "use strict";
    const old = state.transfer;
    if (op.op === "transferStatus") {
        if (old?.page !== href) return "No transfer in this document.";
        if (old.choices && !old.active) return {notice:old.message,source:old.source,variants:old.choices.map(c=>c.label)};
        return old.message;
    }
    if (op.op === "cancelTransfer") {
        state.remove("transfer");
        return old?.message || "No transfer to cancel.";
    }
    if (!href || href !== location.href || op.op !== "transfer") return "Review this page first.";
    if (old?.active) return old.message;
    const url = new URL(op.url);
    const hls = /\.m3u8$/i.test(url.pathname);
    if (url.origin !== origin || url.protocol !== "https:" || url.username || url.password ||
        url.search || url.hash || url.href !== op.url ||
        (!hls && !/\.(mp3|flac)$/i.test(url.pathname)) || !discover(false).urls.includes(url.href))
        return "Select a current, public, unprotected same-origin source.";
    if (!globalThis.AbortController || !globalThis.fetch || !globalThis.Blob ||
        !URL.createObjectURL) return "This engine does not support local media preparation.";
    let rendition=null;
    if (op.variant !== undefined) {
        if (!hls || old?.source!==url.href || old.page!==href || !Number.isInteger(op.variant) ||
            !old.choices?.[op.variant]) return "Review this playlist again.";
        rendition=old.choices[op.variant].address;
    }
    state.remove("transfer");
    const controller = new AbortController();
    const tx = state.transfer = {active:true,page:href,source:url.href,message:"Preparing locally. Check progress for available qualities or cancel here."};
    let objectURL = null, expiry = null;
    const timeout = setTimeout(()=>controller.abort(),90000);
    state.set("transfer",()=>{
        clearTimeout(timeout); clearTimeout(expiry); controller.abort();
        if (objectURL) URL.revokeObjectURL(objectURL);
        if (tx.active || tx.choices) tx.message="Transfer cancelled.";
        delete tx.choices;
        tx.active=false;
    });
    function ensure(valid) {
        if (!valid || !tx.active || location.href!==href || controller.signal.aborted) throw Error();
    }
    async function read(address, limit) {
        ensure(address.origin===origin && limit>0);
        const response = await fetch(address.href, {
            signal:controller.signal, mode:"same-origin", credentials:"omit", cache:"no-store",
            redirect:"error", referrerPolicy:"no-referrer"
        });
        ensure(response.status===200 && !response.redirected && response.url===address.href &&
            Number(response.headers.get("content-length")||0)<=limit && response.body);
        const reader=response.body.getReader(), chunks=[];
        let size=0;
        try {
            for (;;) {
                const {done,value}=await reader.read();
                if (done) break;
                size+=value.byteLength;
                ensure(size<=limit && chunks.length<8192);
                chunks.push(value);
            }
        } catch(e) { try { await reader.cancel(); } catch {} throw e; }
        ensure(size>0);
        const bytes=new Uint8Array(size);
        let at=0;
        for (const chunk of chunks) { bytes.set(chunk,at); at+=chunk.length; }
        return bytes;
    }
    function variants(lines) {
        const choices=[];
        for (let i=0;i<lines.length;i++) {
            const line=lines[i];
            if (/^#EXT-X-VERSION:\d+$/.test(line) || line==="#EXT-X-INDEPENDENT-SEGMENTS") continue;
            ensure(choices.length<12 && line.startsWith("#EXT-X-STREAM-INF:"));
            const attrs=line.slice("#EXT-X-STREAM-INF:".length);
            // Only independent muxed renditions. No key, alternate audio,
            // session data, I-frame or nested playlist features.
            const tokens=attrs.match(/[A-Z-]+=(?:"[A-Za-z0-9._, -]+"|[A-Za-z0-9.x-]+)/g)||[];
            ensure(tokens.join(",")===attrs);
            const fields=new Map();
            for(const pair of tokens){
                const [key,value]=pair.split("=");
                ensure(!fields.has(key) && ["BANDWIDTH","AVERAGE-BANDWIDTH","RESOLUTION","FRAME-RATE","CODECS","CLOSED-CAPTIONS"].includes(key));
                if(key==="CLOSED-CAPTIONS")ensure(value==="NONE");
                fields.set(key,value);
            }
            const rate=Number(fields.get("BANDWIDTH"));
            ensure(Number.isSafeInteger(rate) && rate>0 && rate<=1000000000);
            let resolution=fields.get("RESOLUTION")||"";
            ensure(!resolution || /^[1-9]\d{0,4}x[1-9]\d{0,4}$/.test(resolution));
            const file=lines[++i];
            ensure(/^(?:[a-zA-Z0-9_-]{1,60}\/){0,2}[a-zA-Z0-9_-][a-zA-Z0-9._-]{0,126}\.m3u8$/i.test(file));
            const address=new URL(file,url);
            ensure(address.href!==url.href && !choices.some(c=>c.address.href===address.href));
            choices.push({address,label:(resolution?resolution+" · ":"")+Math.ceil(rate/1000)+" kbps"});
        }
        ensure(choices.length);
        return choices;
    }
    // RFC 8216 §3.3: one clear, muxed initialization map followed by
    // self-contained fragments. Reject unusual layouts, rather than trying
    // to repair them. No key requests, demuxing, decoding or remuxing.
    function checkFragment(bytes,initial) {
        const view=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
        const boxes=[];
        for (let at=0;at<bytes.length;) {
            ensure(at+8<=bytes.length && boxes.length<24);
            const size=view.getUint32(at);
            ensure(size>=8 && size<=bytes.length-at);
            const type=String.fromCharCode(...bytes.subarray(at+4,at+8));
            // Reject protection boxes even when nested in a sample entry.
            // A conservative false rejection is preferable to guessing.
            if (type!=="mdat") {
                ensure(size<=1024*1024);
                const header=new TextDecoder("latin1").decode(bytes.subarray(at,at+size));
                ensure(!/pssh|sinf|schm|encv|enca|tenc|senc|cenc|cbcs|saiz|saio|uuid/.test(header));
                if (type==="moov") ensure(header.includes("mvex") && header.includes("trak"));
                if (type==="moof") ensure(header.includes("tfdt") && header.includes("traf"));
            }
            boxes.push(type);
            at+=size;
        }
        ensure(initial ? boxes.join(",")==="ftyp,moov" :
            /^(?:styp,)?(?:sidx,){0,2}moof,mdat$/.test(boxes.join(",")));
    }
    async function vod() {
        const list=rendition||url;
        const manifest = new TextDecoder("utf-8",{fatal:true}).decode(await read(list,64*1024));
        const lines=manifest.trim().split(/\r?\n/).map(x=>x.trim()).filter(Boolean);
        ensure(lines.shift()==="#EXTM3U");
        if (!rendition && lines.some(s=>s.startsWith("#EXT-X-STREAM-INF:"))) {
            tx.choices=variants(lines);
            tx.message="Select one quality. No video parts requested yet.";
            return null;
        }
        ensure(lines.pop()==="#EXT-X-ENDLIST");
        const parts=[];
        let next=false,total=0,init=null;
        for (const line of lines) {
            const map=/^#EXT-X-MAP:URI="([a-zA-Z0-9_-][a-zA-Z0-9._-]{0,126}\.mp4)"$/.exec(line);
            if (map) {
                ensure(!init && !next && !parts.length);
                init=new URL(map[1],list);
                continue;
            }
            if (/^#EXT-X-(?:VERSION|TARGETDURATION|MEDIA-SEQUENCE):\d+$/.test(line) ||
                line==="#EXT-X-PLAYLIST-TYPE:VOD" || line==="#EXT-X-INDEPENDENT-SEGMENTS") {
                ensure(!next);continue;
            }
            const duration=/^#EXTINF:([0-9]+(?:\.[0-9]+)?),[^\r\n]*$/.exec(line);
            if (duration) {
                total+=Number(duration[1]);
                ensure(!next && Number(duration[1])>0 && total<=1800);
                next=true;continue;
            }
            // Only plain sibling files. No live updates, ranges, keys,
            // discontinuities, mixed segment types, path components or queries.
            ensure(next && /^[a-zA-Z0-9_-][a-zA-Z0-9._-]{0,126}\.(ts|m4s)$/i.test(line) &&
                Boolean(init)===/\.m4s$/i.test(line) && parts.length<120);
            parts.push(new URL(line,list)); next=false;
        }
        ensure(!next && parts.length);
        const chunks=[];
        let available=96*1024*1024;
        if (init) {
            const bytes=await read(init,1024*1024);
            checkFragment(bytes,true);
            chunks.push(bytes);available-=bytes.length;
        }
        for(const [index,part] of parts.entries()) {
            tx.message="Preparing "+(init?"MP4":"TS")+" part "+(index+1)+" of "+parts.length+".";
            const bytes=await read(part,Math.min(available,12*1024*1024));
            if (init) {
                checkFragment(bytes,false);
                chunks.push(bytes);available-=bytes.length;
                continue;
            }
            ensure(bytes.length%188===0);
            for(let at=0;at<bytes.length;at+=188) {
                // Refuse malformed and transport-scrambled packets.
                ensure(bytes[at]===0x47 && !(bytes[at+1]&0x80) &&
                    !(bytes[at+3]&0xc0) && (bytes[at+3]&0x30));
            }
            chunks.push(bytes);available-=bytes.length;
        }
        return new Blob(chunks,{type:init?"video/mp4":"video/mp2t"});
    }
    function pcm(buffer) {
        const n=buffer.length, channels=buffer.numberOfChannels, rate=buffer.sampleRate;
        ensure((channels===1||channels===2) && rate===44100 && n>0 && n<=rate*180);
        const output=new ArrayBuffer(44+n*channels*2);
        const view=new DataView(output);
        function ascii(i,text){for(const c of text) view.setUint8(i++,c.charCodeAt(0));}
        const u32=(i,x)=>view.setUint32(i,x,true),u16=(i,x)=>view.setUint16(i,x,true);
        ascii(0,"RIFF");u32(4,output.byteLength-8);ascii(8,"WAVEfmt ");u32(16,16);
        u16(20,1);u16(22,channels);u32(24,rate);u32(28,rate*2*channels);
        u16(32,2*channels);u16(34,16);ascii(36,"data");u32(40,output.byteLength-44);
        for(let c=0;c<channels;c++){
            const data=buffer.getChannelData(c);
            for(let i=0;i<n;++i){
                const x=Math.max(-1,Math.min(1,data[i]));
                view.setInt16(44+2*(i*channels+c),Math.round(x*(x<0?32768:32767)),true);
            }
        }
        return new Blob([output],{type:"audio/wav"});
    }
    async function wav() {
        ensure(typeof OfflineAudioContext!=="undefined");
        const mp3=/\.mp3$/i.test(url.pathname);
        const bytes=await read(url,mp3?3*1024*1024:8*1024*1024);
        const header=String.fromCharCode(...bytes.slice(0,4));
        if (mp3) {
            // Validate every MPEG-1 Layer III frame and bound actual duration
            // before involving a codec, not just compressed byte length.
            let i=0,seconds=0;
            if (header.startsWith("ID3")) {
                ensure(bytes.length>=10 && !bytes.slice(6,10).some(v=>v>127));
                i=10+bytes.slice(6,10).reduce((n,b)=>n*128+b,0);
            }
            while(i<bytes.length) {
                if (bytes.length-i===128 && String.fromCharCode(...bytes.slice(i,i+3))==="TAG") { i+=128;break; }
                ensure(bytes[i]===255 && (bytes[i+1]&254)===250);
                const bitrate=[0,32,40,48,56,64,80,96,112,128,160,192,224,256,320,0][bytes[i+2]>>4];
                const hz=[44100,48000,32000,0][(bytes[i+2]>>2)&3];
                ensure(bitrate && hz);
                seconds+=1152/hz;
                ensure(seconds<=180);
                i+=Math.floor(144000*bitrate/hz)+((bytes[i+2]>>1)&1);
            }
            ensure(i===bytes.length && seconds>0);
        } else {
            ensure(header==="fLaC" && bytes.length>42 && (bytes[4]&127)===0 &&
                bytes[5]===0 && bytes[6]===0 && bytes[7]===34);
            const view=new DataView(bytes.buffer);
            const rate=view.getUint32(18)>>>12, samples=(bytes[21]&15)*4294967296+view.getUint32(22);
            ensure(rate>0 && rate<=96000 && ((bytes[20]>>1)&7)<2 && samples>0 && samples/rate<=180);
        }
        tx.message="Converting to 16-bit WAV…";
        const context=new OfflineAudioContext(2,1,44100);
        const decoded=await context.decodeAudioData(bytes.buffer);
        return pcm(decoded);
    }
    (async()=>{
        try {
            const blob=await (hls?vod():wav());
            if (!blob && tx.choices) return;
            ensure(blob.size>0 && discover(false).urls.includes(url.href));
            objectURL=URL.createObjectURL(blob);
            const link=document.createElement("a");
            link.href=objectURL;
            link.download=hls?(blob.type==="video/mp4"?"video.mp4":"video.ts"):"audio.wav";
            link.rel="noreferrer";
            link.click();
            expiry=setTimeout(()=>{if(objectURL)URL.revokeObjectURL(objectURL);objectURL=null;},30000);
            tx.message="Prepared "+link.download+". Check Downloads; the engine may require a new gesture.";
        } catch {
            if(tx.active)tx.message=controller.signal.aborted ? "Timed out. No retry." :
                "Could not prepare this file. Check the source, format and size limits.";
        } finally {
            clearTimeout(timeout);tx.active=false;
        }
    })();
    return tx.message;
}
