// Execute the actual read-only WebView discovery script with synthetic page data.
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const path = require("node:path");
const fs = require("node:fs");
const source = fs.readFileSync(path.join(__dirname, "../android/app/src/main/java/com/downloadforge/app/ui/screens/BrowserMedia.kt"), "utf8");
const block = key => source.split('private const val ' + key + ' = """')[1].split('"""')[0];
const scan = block("SCAN").replace("/* POST_FILES */",block("POST_FILES").replace("__CODE__", "ABC").replace("__ID__","66"));
function inspect(records, player = null) {
    const host = {shadowRoot: {querySelectorAll: () => player ? [player] : []}};
    const document = {
        querySelectorAll: s => s.startsWith("script") ? [{textContent: JSON.stringify(records)}] : [],
        createTreeWalker(root) {
            let next = root === document ? host : null;
            return { nextNode() { const node = next; next = null; return node; } };
        }
    };
    return JSON.parse(JSON.stringify(vm.runInNewContext(scan, {
        URL, document, NodeFilter: {SHOW_ELEMENT: 1}, window: {}, innerWidth: 390, innerHeight: 850,
        location: new URL("https://www.instagram.com/reel/ABC/")
    }, { timeout: 1000 })));
}
const url = "https://media.cdninstagram.com/clip.mp4";
test("exact GraphQL post with vertical dimensions retains audio and quality", () => {
    const result = inspect([{ shortcode:"ABC", video_url:url, dimensions:{width:1080,height:1920} }]);
    assert.deepEqual(result[0], [[url,"VIDEO",1080,false]]);
    assert.equal(result[3],true);
});
test("skip adjacent posts, protected videos, partial responses and non-CDN links", () => {
    for (const override of [{code:"other",pk:"66"},{is_drm_protected:true},{is_video_encrypted:true},
        {video_url:url+"?bytestart=0"},{video_url:"https://elsewhere.example/video.mp4"},
        {video_url:"https://media.fbcdn.net:8443/video.mp4"}]) {
        assert.deepEqual(inspect([{code:"ABC",video_url:url,...override}])[0],[]);
    }
});
test("multiple sizes stay with their post and duplicates collapse", () => {
    const v = {url,width:720,height:1280};
    const list = inspect([{code:"ABC",video_versions:[v,v,{...v,width:360,url:url+"?sm"}],has_audio:false}])[0];
    assert.deepEqual(list, [[url,"VIDEO",720,true],[url+"?sm","VIDEO",360,true]]);
});
test("open shadow player sources are scanned with declared quality", () => {
    const player = {tagName:"VIDEO", currentSrc:"blob:preview",getClientRects:()=>[],
        querySelectorAll:()=>[{src:url,getAttribute:()=>"2160p"}]};
    assert.deepEqual(inspect([],player)[0],[[url,"VIDEO",2160]]);
    assert.deepEqual(inspect([],{...player,mediaKeys:{}})[0],[]);
});
