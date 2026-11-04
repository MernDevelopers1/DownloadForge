const test=require('node:test'),assert=require('node:assert/strict');
const {mediaChoices, classifyMetaMedia}=require('./media-choices.js');
test('choices keep only the matching tweet and deduplicate paired audio',()=>{
  const base='https://video.twimg.com/amplify_video/123/';
  const audioUrl=base+'audio.m3u8';
  const items=[{url:base+'720.m3u8',format:'HLS',quality:'720p',audioUrl,masterUrl:base+'master.m3u8'},
    {url:base+'360.m3u8',format:'HLS',quality:'360p',audioUrl,masterUrl:base+'master.m3u8'},
    {url:audioUrl,format:'HLS'}, {url:base+'init.mp4'},
    {url:'https://video.twimg.com/amplify_video/456/other.mp4'}];
  const choices=mediaChoices(items,{poster:'https://pbs.twimg.com/amplify_video_thumb/123/img/a.jpg'});
  assert.equal(choices.length,3);
  assert.equal(choices.filter(i=>i.format==='MP3').length,1);
  assert.equal(choices.filter(i=>i.audioState==='Video + audio').length,2);
});

test('choices scope to the clicked video on infinite-scroll platforms like Instagram', () => {
  const reel1 = 'https://instagram.fna.fbcdn.net/v/t50.2886-16/1111111111_1111_n.mp4?token=abc';
  const reel2 = 'https://instagram.fna.fbcdn.net/v/t50.2886-16/2222222222_2222_n.mp4?token=def';
  const reel3 = 'https://instagram.fna.fbcdn.net/v/t50.2886-16/3333333333_3333_n.mp4?token=ghi';

  const items = [
    { url: reel1, format: 'MP4', title: 'Instagram' },
    { url: reel2, format: 'MP4', title: 'Instagram' },
    { url: reel3, format: 'MP4', title: 'Instagram' },
  ];

  // User clicked download button on Reel 2 specifically:
  const choices = mediaChoices(items, { url: reel2 });
  assert.equal(choices.length, 1);
  assert.equal(choices[0].url, reel2);
});

test('choices strip bytestart and byteend from Meta/Instagram chunked DASH streams and deduplicate into one full video', () => {
  const base = 'https://instagram.flhe7-1.fna.fbcdn.net/o1/v/t2/f2/m367/AQNGZa9t3swaU8jWgZK.mp4?_nc_cat=101&oh=test_token&oe=6789ABCD';
  const chunks = [];
  for (let i = 0; i < 68; i++) {
    const start = i * 250000;
    const end = (i + 1) * 250000 - 1;
    chunks.push({
      url: `${base}&bytestart=${start}&byteend=${end}&_nc_rid=123`,
      format: 'MP4',
      mime: 'video/mp4',
      title: 'Instagram'
    });
  }

  const choices = mediaChoices(chunks);
  assert.equal(choices.length, 1);
  assert.equal(choices[0].url.includes('bytestart'), false);
  assert.equal(choices[0].url.includes('byteend'), false);
  assert.equal(choices[0].url.includes('_nc_rid'), false);
  assert.equal(choices[0].url.includes('oh=test_token'), true);
});

test('classifyMetaMedia identifies audio and video streams from efg and path patterns', () => {
  const videoUrl = 'https://instagram.flhe7-1.fna.fbcdn.net/o1/v/t2/f2/m367/AQNGZa9L3swaU8jWgZK.mp4?token=123';
  const audioUrl = 'https://instagram.flhe3-1.fna.fbcdn.net/o1/v/t2/f2/m366/AQOVZhVGAEVwRXhsz00Z.mp4?token=456';

  const vClass = classifyMetaMedia(videoUrl);
  const aClass = classifyMetaMedia(audioUrl);

  assert.equal(vClass.type, 'video');
  assert.equal(aClass.type, 'audio');
  assert.equal(aClass.codecs, 'mp4a.40.2');

  // Test efg base64 parameter decoding
  const efgAudio = Buffer.from(JSON.stringify({ aencode_tag: 'dash_sep_audio_v1' })).toString('base64');
  const efgAudioUrl = `https://instagram.fna.fbcdn.net/v/t50.2886-16/test.mp4?efg=${efgAudio}`;
  assert.equal(classifyMetaMedia(efgAudioUrl).type, 'audio');

  const efgProg = Buffer.from(JSON.stringify({ vencode_tag: 'xpv_progressive.INSTAGRAM.CLIPS' })).toString('base64');
  const efgProgUrl = `https://instagram.fna.fbcdn.net/v/t50.2886-16/test.mp4?efg=${efgProg}`;
  assert.equal(classifyMetaMedia(efgProgUrl).progressive, true);
});

test('auto-pairs separate Meta/Instagram DASH video and audio streams and formats title and filename', () => {
  const videoUrl = 'https://instagram.flhe7-1.fna.fbcdn.net/o1/v/t2/f2/m367/AQNGZa9L3swaU8jWgZK.mp4?bytestart=0&byteend=1000';
  const audioUrl = 'https://instagram.flhe3-1.fna.fbcdn.net/o1/v/t2/f2/m366/AQOVZhVGAEVwRXhsz00Z.mp4?bytestart=0&byteend=200';

  const items = [
    { url: videoUrl, title: 'Instagram', mime: 'video/mp4' },
    { url: audioUrl, title: 'Instagram', mime: 'video/mp4' },
  ];

  const context = {
    title: 'darainqularooba: Karam Hussain(AS)ka ha...',
    site: 'instagram'
  };

  const choices = mediaChoices(items, context);

  // Video choice should be paired with audioUrl and labeled Video + audio
  assert.equal(choices.length, 2); // 1 video+audio + 1 audio-only MP3
  const videoChoice = choices.find(c => c.format === 'MP4');
  assert.ok(videoChoice);
  assert.equal(videoChoice.audioState, 'Video + audio');
  assert.equal(videoChoice.audioUrl.includes('m366'), true);
  assert.equal(videoChoice.audioUrl.includes('bytestart'), false);
  assert.equal(videoChoice.url.includes('m367'), true);
  assert.equal(videoChoice.url.includes('bytestart'), false);
  assert.equal(videoChoice.title, 'darainqularooba: Karam Hussain(AS)ka ha...');
  assert.equal(videoChoice.filename, 'darainqularooba Karam Hussain(AS)ka ha....mp4');

  const audioChoice = choices.find(c => c.format === 'MP3');
  assert.ok(audioChoice);
  assert.equal(audioChoice.audioState, 'Audio only');
  assert.equal(audioChoice.url.includes('m366'), true);
});

test('scopes strictly to targetUrls to prevent infinite-scrolling feed clutter', () => {
  const items = [];
  for (let i = 0; i < 20; i++) {
    items.push({
      url: `https://instagram.fna.fbcdn.net/o1/v/t2/f2/m367/video_${i}.mp4`,
      title: `Old Video ${i}`,
      mime: 'video/mp4'
    });
  }

  // Active target URLs from performance resource timing for current reel
  const currentVideo = 'https://instagram.fna.fbcdn.net/o1/v/t2/f2/m367/video_15.mp4?bytestart=0&byteend=500';
  const choices = mediaChoices(items, {
    targetUrls: [currentVideo],
    title: 'active_creator: Amazing Reel',
    site: 'instagram'
  });

  assert.equal(choices.length, 1);
  assert.equal(choices[0].url, 'https://instagram.fna.fbcdn.net/o1/v/t2/f2/m367/video_15.mp4');
  assert.equal(choices[0].title, 'active_creator: Amazing Reel');
});
