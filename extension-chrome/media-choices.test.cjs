const test=require('node:test'),assert=require('node:assert/strict');
const {mediaChoices}=require('./media-choices.js');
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
