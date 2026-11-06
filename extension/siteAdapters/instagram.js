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

  function parseInstagramFixture(fixture) {
    if (!fixture || typeof fixture !== 'object') return null;
    const items = [];
    if (Array.isArray(fixture.video_versions)) {
      for (const v of fixture.video_versions) {
        if (v.url) {
          items.push({
            url: v.url,
            format: 'MP4',
            outputFormat: 'mp4',
            quality: v.height ? `${Math.min(v.width || v.height, v.height)}p` : 'HD',
            audioState: 'Video + audio',
            codecs: 'avc1,mp4a'
          });
        }
      }
    } else if (fixture.dash_manifest) {
      const vMatch = fixture.dash_manifest.match(/<AdaptationSet[^>]*contentType=["']video["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
      const aMatch = fixture.dash_manifest.match(/<AdaptationSet[^>]*contentType=["']audio["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
      const videoUrl = vMatch?.[1];
      const audioUrl = aMatch?.[1];
      if (videoUrl) {
        items.push({
          url: videoUrl,
          audioUrl: audioUrl || undefined,
          format: 'MP4',
          outputFormat: 'mp4',
          quality: 'HD',
          audioState: audioUrl ? 'Video + audio' : 'Audio not verified'
        });
      }
    }
    const username = fixture.username || '';
    const caption = fixture.caption || '';
    const title = username && caption ? `${username}: ${caption}` : username ? `@${username}` : caption || 'Instagram Video';
    return {
      isInstagram: true,
      shortcode: fixture.shortcode || '',
      username,
      caption,
      title,
      directItems: items
    };
  }

  const adapter = {
    name: 'instagram',
    enabled: true,
    findInstagramMediaNodes,
    parseInstagramFixture,
  };

  root.instagramAdapter = adapter;
  if (typeof module !== 'undefined') module.exports = adapter;
})(typeof globalThis !== 'undefined' ? globalThis : this);
