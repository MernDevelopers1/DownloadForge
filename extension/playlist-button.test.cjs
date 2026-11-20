// Review fix (Phase 12F): YouTube's playlist page keeps a hidden 0x0 <video> (hover previews).
// The "Download playlist" button used to disappear whenever any <video> existed, so it never
// showed on the playlist page in the user's Chrome (2026-11-15).
const test=require('node:test');
const assert=require('node:assert/strict');
const vm=require('node:vm');
const fs=require('node:fs');
const path=require('node:path');

function run(video){
  const hosts=[],noop=()=>{};
  class Observer{observe(){}unobserve(){}disconnect(){}}
  const runtime={id:'test-extension',sendMessage(){return Promise.resolve({ok:true});},onMessage:{addListener:noop,removeListener:noop}};
  const document={title:'Eugene Cernan - YouTube',
    documentElement:{appendChild(host){host.parentNode=this;hosts.push(host);},contains(h){return hosts.includes(h);}},
    querySelector(s){return s==='video'?video:null;},
    querySelectorAll(s){return s==='video'?(video?[video]:[]):[];},addEventListener:noop,
    createElement(){const host={style:{},getBoundingClientRect(){return {top:0,bottom:32,left:0,right:120,width:120,height:32};},remove(){const i=hosts.indexOf(host);if(i>=0)hosts.splice(i,1);},
      attachShadow(){const root={set innerHTML(v){host.html=v;},querySelector(){return {addEventListener:noop,style:{},getBoundingClientRect(){return {width:120,height:32};}};}};return root;}};return host;}};
  const url='https://www.youtube.com/playlist?list=PL2aBZuCeDwlRYKXmU8JIMsYuNNuheAm6H';
  const context={chrome:{runtime},document,location:{href:url,hostname:'www.youtube.com',pathname:'/playlist',origin:'https://www.youtube.com'},
    window:{},URL,AbortController,ResizeObserver:Observer,MutationObserver:Observer,addEventListener:noop,removeEventListener:noop,
    requestAnimationFrame(fn){return 1;},cancelAnimationFrame:noop,setTimeout,clearTimeout,dispatchEvent:noop,Event,innerHeight:800,innerWidth:1200,getComputedStyle(){return {};}};
  vm.runInNewContext(fs.readFileSync(path.join(__dirname,'content.js'),'utf8'),context);
  return hosts;
}
const playlistButtons=hosts=>hosts.filter(h=>/Download playlist/.test(h.html||''));

test('playlist page with only a hidden preview <video> shows "Download playlist"',async()=>{
  const hidden={currentSrc:'',src:'',offsetWidth:0,offsetHeight:0,querySelectorAll(){return[];},addEventListener(){},isConnected:true,
    getBoundingClientRect(){return {top:0,bottom:0,left:0,right:0,width:0,height:0};}};
  const hosts=run(hidden);
  await new Promise(r=>setTimeout(r,50));
  assert.equal(playlistButtons(hosts).length,1);
});

test('a playing video on the page keeps its own menu instead of the floating playlist button',async()=>{
  const playing={currentSrc:'https://www.youtube.com/blob',src:'',offsetWidth:640,offsetHeight:360,querySelectorAll(){return[];},addEventListener(){},isConnected:true,
    getBoundingClientRect(){return {top:50,bottom:410,left:0,right:640,width:640,height:360};}};
  const hosts=run(playing);
  await new Promise(r=>setTimeout(r,50));
  assert.equal(playlistButtons(hosts).length,0);
});

test('playlist button extracts video count from playlist header stats (O-8)',async()=>{
  const hidden={currentSrc:'',src:'',offsetWidth:0,offsetHeight:0,querySelectorAll(){return[];},addEventListener(){},isConnected:true,
    getBoundingClientRect(){return {top:0,bottom:0,left:0,right:0,width:0,height:0};}};
  const hosts=[],noop=()=>{};
  class Observer{observe(){}unobserve(){}disconnect(){}}
  const runtime={id:'test-extension',sendMessage(){return Promise.resolve({ok:true});},onMessage:{addListener:noop,removeListener:noop}};
  const headerElem={textContent:'4 videos • 12,345 views • Updated today'};
  const document={title:'Eugene Cernan - YouTube',
    documentElement:{appendChild(host){host.parentNode=this;hosts.push(host);},contains(h){return hosts.includes(h);}},
    querySelector(s){
      if(s==='video')return hidden;
      if(s.includes('ytd-playlist-header-renderer'))return headerElem;
      return null;
    },
    querySelectorAll(s){
      if(s==='video')return [hidden];
      if(s.includes('ytd-playlist-header-renderer'))return [headerElem];
      return [];
    },addEventListener:noop,
    createElement(){const host={style:{},getBoundingClientRect(){return {top:0,bottom:32,left:0,right:120,width:120,height:32};},remove(){const i=hosts.indexOf(host);if(i>=0)hosts.splice(i,1);},
      attachShadow(){const root={set innerHTML(v){host.html=v;},querySelector(){return {addEventListener:noop,style:{},getBoundingClientRect(){return {width:120,height:32};}};}};return root;}};return host;}};
  const url='https://www.youtube.com/playlist?list=PL2aBZuCeDwlRYKXmU8JIMsYuNNuheAm6H';
  const context={chrome:{runtime},document,location:{href:url,hostname:'www.youtube.com',pathname:'/playlist',origin:'https://www.youtube.com'},
    window:{},URL,AbortController,ResizeObserver:Observer,MutationObserver:Observer,addEventListener:noop,removeEventListener:noop,
    requestAnimationFrame(fn){return 1;},cancelAnimationFrame:noop,setTimeout,clearTimeout,dispatchEvent:noop,Event,innerHeight:800,innerWidth:1200,getComputedStyle(){return {};}};
  vm.runInNewContext(fs.readFileSync(path.join(__dirname,'content.js'),'utf8'),context);
  await new Promise(r=>setTimeout(r,50));
  const buttons=playlistButtons(hosts);
  assert.equal(buttons.length,1);
  assert.match(buttons[0].html,/Download playlist \(4\)/);
});
