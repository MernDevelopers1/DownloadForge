(function(root){
  function classifyMetaMedia(url) {
    try {
      const u = new URL(url);
      if (!/(^|\.)(cdninstagram\.com|fbcdn\.net)$/i.test(u.hostname)) return null;

      const efgParam = u.searchParams.get('efg');
      if (efgParam) {
        try {
          let str = '';
          if (typeof atob === 'function') str = atob(efgParam);
          else if (typeof Buffer !== 'undefined') str = Buffer.from(efgParam, 'base64').toString('utf8');
          const efg = JSON.parse(str);
          if (efg.aencode_tag || efg.is_audio || /audio/i.test(efg.vencode_tag || '')) {
            return { type: 'audio', codecs: 'mp4a.40.2' };
          }
          if (efg.vencode_tag) {
            const isProgressive = /progressive/i.test(efg.vencode_tag);
            return {
              type: 'video',
              codecs: isProgressive ? 'avc1,mp4a' : 'avc1',
              progressive: isProgressive
            };
          }
        } catch {}
      }

      if (/_audio(?:_dashinit|\.)|\/audio(?:_|\/)|\/m(?:[0-9]{2}|366)\//i.test(u.pathname)) {
        return { type: 'audio', codecs: 'mp4a.40.2' };
      }
      if (/_video(?:_dashinit|\.)|\/video(?:_|\/)|\/m(?:36[7-9]|[4-9]\d{2})\//i.test(u.pathname)) {
        return { type: 'video', codecs: 'avc1' };
      }
    } catch {}
    return null;
  }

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
    items = items.map(i => {
      const cleanU = stripByteRanges(i.url);
      const cleanA = i.audioUrl ? stripByteRanges(i.audioUrl) : undefined;
      const meta = classifyMetaMedia(cleanU);
      return {
        ...i,
        url: cleanU,
        audioUrl: cleanA,
        mime: (meta?.type === 'audio' ? 'audio/mp4' : i.mime) || (meta?.type === 'video' ? 'video/mp4' : i.mime),
        codecs: i.codecs || meta?.codecs || ''
      };
    });

    let list=items.filter(i=>!i.unsupported && !/\.(m4s|ts|aac)(?:[?#]|$)/i.test(i.url)&&!/^https:\/\/(?:www\.)?youtube\.com\/s\//.test(i.url));

    const wanted=assetKey(context.url)||assetKey(context.poster);
    const targetClean = context.url ? cleanUrl(context.url) : '';

    // Target URLs passed from DOM or resource timing
    if (Array.isArray(context.targetUrls) && context.targetUrls.length > 0) {
      const targetCleanSet = new Set(context.targetUrls.map(stripByteRanges).map(cleanUrl));
      const scoped = list.filter(i => targetCleanSet.has(cleanUrl(i.url)) || (i.audioUrl && targetCleanSet.has(cleanUrl(i.audioUrl))));
      if (scoped.length > 0) {
        list = scoped;
      }
    } else if (wanted || targetClean) {
      // When clicking the grabber on a specific video element, scope choices to THIS video
      // instead of dumping all previous videos accumulated during infinite scrolling.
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
      const meta = classifyMetaMedia(i.url);
      const isProgressive = meta?.progressive || (/avc1|h264|vp9|av01/i.test(i.codecs || '') && /mp4a|aac|opus/i.test(i.codecs || ''));
      if (isProgressive) return false;
      return (meta?.type === 'audio') || /(cdninstagram\.com|fbcdn\.net)/.test(u) && (m.startsWith('audio/') || (!/avc1|h264|vp9/i.test(i.codecs || '') && /mp4a|aac|opus/i.test(i.codecs || '')));
    });

    if (metaAudios.length > 0) {
      for (const item of list) {
        const meta = classifyMetaMedia(item.url);
        const isAudio = meta?.type === 'audio' || (item.mime || '').startsWith('audio/');
        const isProgressive = meta?.progressive || (/mp4a/i.test(item.codecs || '') && /avc1|h264|vp9/i.test(item.codecs || ''));
        if (!isAudio && !isProgressive && !item.audioUrl && /(cdninstagram\.com|fbcdn\.net)/.test(item.url)) {
          // Pair with the matching audio track
          item.audioUrl = metaAudios[0].url;
          item.audioState = 'Video + audio';
        }
      }
    }

    // On infinite-scrolling platforms (e.g. Instagram Reels), if multiple video items exist,
    // prevent dumping historical videos and separate audio tracks by scoping strictly to the single active video.
    const isInstagramSite = context.site === 'instagram' || (typeof location !== 'undefined' && /(^|\.)instagram\.com$/.test(location?.hostname || ''));
    if (isInstagramSite && list.length > 0) {
      const metaAudioUrls = new Set(metaAudios.map(a => a.url));
      let videoItems = list.filter(i => !metaAudioUrls.has(i.url));

      // 1. If any video item is progressive (already has audio built-in), prefer that!
      const progressiveVideo = videoItems.find(i => {
        const meta = classifyMetaMedia(i.url);
        return meta?.progressive || (/mp4a/i.test(i.codecs || '') && /avc1/i.test(i.codecs || ''));
      });

      // 2. If targetUrls matched any video, filter to only those matched
      if (Array.isArray(context.targetUrls) && context.targetUrls.length > 0) {
        const targetCleanSet = new Set(context.targetUrls.map(stripByteRanges).map(cleanUrl));
        const matched = videoItems.filter(i => targetCleanSet.has(cleanUrl(i.url)));
        if (matched.length > 0) {
          videoItems = matched;
        }
      }

      // Instagram Reels are individual videos. Always narrow down to the single active video!
      const chosenVideo = progressiveVideo || (videoItems.length > 0 ? (context.targetUrls?.length ? videoItems[0] : videoItems[videoItems.length - 1]) : list[0]);
      if (chosenVideo) {
        // Ensure it has an audio track paired if available
        if (!chosenVideo.audioUrl && metaAudios.length > 0) {
          chosenVideo.audioUrl = metaAudios[metaAudios.length - 1].url;
          chosenVideo.audioState = 'Video + audio';
        }
        list = [chosenVideo];
      }
    }

    // Apply descriptive title and filename if provided by page context
    if (context.title) {
      for (const item of list) {
        item.title = context.title;
        const safeTitle = context.title.replace(/[\\/:*?"<>|]/g, ' ').replace(/\s+/g, ' ').trim();
        if (safeTitle) {
          item.filename = `${safeTitle}.${item.outputFormat || 'mp4'}`;
        }
      }
    }

    const richAssets=new Set(list.filter(i=>i.masterUrl).map(i=>assetKey(i.url)).filter(Boolean));
    const audioUrls=new Set(list.map(i=>i.audioUrl).filter(Boolean));
    list=list.filter(i=>!audioUrls.has(i.url) && (!richAssets.has(assetKey(i.url))||i.masterUrl));
    const seen=new Set(), choices=[];
    for(const item of list.sort((a,b)=>(b.bitrate||0)-(a.bitrate||0))) {
      const hls=item.format==='HLS';
      const format=item.format||(hls?'MP4':(/\.(mp4|webm|mp3|m4a|mov)(?:[?#]|$)/i.exec(item.url)?.[1]?.toUpperCase()||'MP4'));
      const outputFormat=item.outputFormat||(hls?'mp4':(format?format.toLowerCase():'mp4'));
      const audioState=item.audioUrl||/mp4a|ac-3|ec-3|opus/i.test(item.codecs||'')?'Video + audio':item.codecs?'Video only (silent)':'Audio not verified';
      const video={...item,format,outputFormat,audioState,asset:assetKey(item.url)};
      const variants=[video];
      if(item.audioUrl && !isInstagramSite) {
        variants.push({...item,url:item.audioUrl,audioUrl:undefined,format:'MP3',outputFormat:'mp3',quality:'',bitrate:0,audioState:'Audio only',asset:assetKey(item.url)});
        if(context.includeM4a) {
          variants.push({...item,url:item.audioUrl,audioUrl:undefined,format:'M4A',outputFormat:'m4a',quality:'',bitrate:0,audioState:'Audio only',asset:assetKey(item.url)});
        }
      }
      for(const choice of variants){const key=choice.url+'|'+(choice.outputFormat||'');if(!seen.has(key)){seen.add(key);choices.push(choice);}}
    }
    return choices;
  }
  root.mediaChoices=mediaChoices;
  root.assetKey=assetKey;
  root.classifyMetaMedia=classifyMetaMedia;
  if(typeof module!=='undefined')module.exports={mediaChoices,assetKey,classifyMetaMedia};
})(globalThis);
