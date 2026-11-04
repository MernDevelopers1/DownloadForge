(function(root){
  function assetKey(value) {
    try {
      const u=new URL(value);
      if (/(^|\.)twimg\.com$/.test(u.hostname)) {
        return /\/(?:amplify_video|ext_tw_video|tweet_video)(?:_thumb)?\/(\d+)/.exec(u.pathname)?.[1] || '';
      }
      if (/(^|\.)(cdninstagram\.com|fbcdn\.net)$/.test(u.hostname)) {
        return /\/(\d{10,}_\d+)/.exec(u.pathname)?.[1] || /\/([a-zA-Z0-9_-]{10,}\.mp4)/.exec(u.pathname)?.[1] || '';
      }
      if (/(^|\.)(tiktok\.com|tiktokcdn\.com|byteoversea\.com)$/.test(u.hostname)) {
        return /\/([a-zA-Z0-9_-]{12,})(?:\/|\.mp4|\?|$)/.exec(u.pathname)?.[1] || '';
      }
      return '';
    } catch { return ''; }
  }

  function stripByteRanges(value) {
    try {
      const u = new URL(value);
      let changed = false;
      for (const p of ['bytestart', 'byteend', '_nc_rid', 'sq']) {
        if (u.searchParams.has(p)) {
          u.searchParams.delete(p);
          changed = true;
        }
      }
      return changed ? u.href : value;
    } catch {
      return value || '';
    }
  }

  function cleanUrl(u) {
    try {
      const p = new URL(u);
      return p.origin + p.pathname;
    } catch {
      return u || '';
    }
  }

  function mediaChoices(items,context={}) {
    if(items.some(i=>i.provider==='youtube'))return items.filter(i=>i.provider==='youtube');

    // Strip byte-range chunk parameters (Meta/Instagram DASH streaming slices)
    items = items.map(i => ({
      ...i,
      url: stripByteRanges(i.url),
      audioUrl: i.audioUrl ? stripByteRanges(i.audioUrl) : undefined
    }));

    let list=items.filter(i=>!i.unsupported && !/\.(m4s|ts|aac)(?:[?#]|$)/i.test(i.url)&&!/^https:\/\/(?:www\.)?youtube\.com\/s\//.test(i.url));

    const wanted=assetKey(context.url)||assetKey(context.poster);
    const targetClean = context.url ? cleanUrl(context.url) : '';

    // When clicking the grabber on a specific video element, scope choices to THIS video
    // instead of dumping all previous videos accumulated during infinite scrolling.
    if (wanted || targetClean) {
      const targetMaster = list.find(i => (context.url && i.url === context.url) || (targetClean && cleanUrl(i.url) === targetClean))?.masterUrl;
      const scoped = list.filter(i => {
        if (wanted && assetKey(i.url) === wanted) return true;
        if (context.url && i.url === context.url) return true;
        if (targetClean && cleanUrl(i.url) === targetClean) return true;
        if (targetMaster && i.masterUrl === targetMaster) return true;
        return false;
      });
      if (scoped.length > 0) {
        list = scoped;
      }
    }

    // Auto-pair separate video and audio streams for Meta/Instagram CDN
    const metaAudios = list.filter(i => {
      const u = i.url.toLowerCase();
      const m = (i.mime || '').toLowerCase();
      return /(cdninstagram\.com|fbcdn\.net)/.test(u) && (m.startsWith('audio/') || /mp4a|aac|opus/i.test(i.codecs || ''));
    });
    if (metaAudios.length > 0) {
      for (const item of list) {
        if (!item.audioUrl && /(cdninstagram\.com|fbcdn\.net)/.test(item.url) && !metaAudios.some(a => a.url === item.url)) {
          item.audioUrl = metaAudios[0].url;
        }
      }
    }

    const richAssets=new Set(list.filter(i=>i.masterUrl).map(i=>assetKey(i.url)).filter(Boolean));
    const audioUrls=new Set(list.map(i=>i.audioUrl).filter(Boolean));
    list=list.filter(i=>!audioUrls.has(i.url) && (!richAssets.has(assetKey(i.url))||i.masterUrl));
    const seen=new Set(), choices=[];
    for(const item of list.sort((a,b)=>(b.bitrate||0)-(a.bitrate||0))) {
      const hls=item.format==='HLS';
      const audioState=item.audioUrl||/mp4a|ac-3|ec-3|opus/i.test(item.codecs||'')?'Video + audio':item.codecs?'Video only (silent)':'Audio not verified';
      const video={...item,format:hls?'MP4':item.format,outputFormat:hls?'mp4':item.outputFormat,audioState,asset:assetKey(item.url)};
      const variants=[video];
      if(item.audioUrl)variants.push({...item,url:item.audioUrl,audioUrl:undefined,format:'MP3',outputFormat:'mp3',quality:'',bitrate:0,audioState:'Audio only',asset:assetKey(item.url)});
      for(const choice of variants){const key=choice.url+'|'+(choice.outputFormat||'');if(!seen.has(key)){seen.add(key);choices.push(choice);}}
    }
    return choices;
  }
  root.mediaChoices=mediaChoices;
  if(typeof module!=='undefined')module.exports={mediaChoices,assetKey};
})(globalThis);
