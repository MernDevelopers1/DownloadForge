// Instagram Site Adapter (P6-8): extracts Instagram post metadata and media tracks.
// Gated behind feature flag `enabled`. If disabled or if extraction fails, caller falls back to generic media sniffing.

(function(root) {
  function findInstagramMediaNodes(node, shortcode) {
    const results = [];
    function walk(curr, depth = 0) {
      if (!curr || depth > 20 || results.length > 0) return;
      if (typeof curr !== 'object') return;

      if (Array.isArray(curr)) {
        for (const item of curr) walk(item, depth + 1);
        return;
      }

      const matchesShortcode = shortcode ? (curr.code === shortcode || curr.shortcode === shortcode) : false;

      if (Array.isArray(curr.video_versions) && curr.video_versions.length > 0 && matchesShortcode) {
        const sorted = [...curr.video_versions].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0));
        for (const v of sorted) {
          if (v.url) {
            results.push({
              url: v.url,
              format: 'MP4',
              outputFormat: 'mp4',
              quality: v.height ? `${Math.min(v.width || v.height, v.height)}p` : 'HD',
              audioState: 'Video + audio',
              codecs: 'avc1,mp4a'
            });
          }
        }
        return;
      }

      if (typeof curr.video_dash_manifest === 'string' && matchesShortcode) {
        const vMatch = curr.video_dash_manifest.match(/<AdaptationSet[^>]*contentType=["']video["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
        const aMatch = curr.video_dash_manifest.match(/<AdaptationSet[^>]*contentType=["']audio["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
        const unescapeXml = s => s ? s.replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').trim() : '';
        const videoUrl = unescapeXml(vMatch?.[1]);
        const audioUrl = unescapeXml(aMatch?.[1]);
        if (videoUrl) {
          results.push({
            url: videoUrl,
            audioUrl: audioUrl || undefined,
            format: 'MP4',
            outputFormat: 'mp4',
            quality: 'HD',
            audioState: audioUrl ? 'Video + audio' : 'Audio not verified'
          });
        }
        return;
      }

      for (const key of Object.keys(curr)) {
        walk(curr[key], depth + 1);
      }
    }
    walk(node);
    return results;
  }

  const adapter = {
    name: 'instagram',
    enabled: true,
    findInstagramMediaNodes,
  };

  root.instagramAdapter = adapter;
  // P7-8: register with the adapter registry, with a self-test on a tiny inline sample.
  if (root.siteAdapters) {
    root.siteAdapters.register({
      name: 'instagram',
      hosts: ['instagram.com'],
      enabled: adapter.enabled,
      run: findInstagramMediaNodes,
      selfTest: () => {
        const sample = {items: [{code: 'S1', video_versions: [{width: 2, height: 2, url: 'https://cdn.example/s.mp4'}]}]};
        const r = findInstagramMediaNodes(sample, 'S1');
        return r.length === 1 && r[0].url === 'https://cdn.example/s.mp4';
      },
    });
  }
  if (typeof module !== 'undefined') module.exports = adapter;
})(typeof globalThis !== 'undefined' ? globalThis : this);
