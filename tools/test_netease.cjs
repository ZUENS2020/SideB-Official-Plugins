const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const run = new Function('input', fs.readFileSync(path.join(__dirname, '../sdk/netease-lyrics/main.js'), 'utf8'));
const track = {title:'Echo', artist:'A / B / C', album:'Night Sessions 03', seconds:240};
const row = {id:1, name:'Echo', artists:[{name:'A'}, {name:'B'}], album:{name:track.album}, duration:240000};
function search(t, ...songs) {
    return run({protocol:2, sourceId:'netease', grants:['music.163.com'], track:t,
        state:'search', response:JSON.stringify({result:{songs}})}).request;
}
assert.ok(search(track,row));
for (const override of [
    {duration:240800}, {artists:[{name:'A'}]}, {artists:[{name:'A'},{name:'D'}]},
    {album:{name:'Another'}}, {name:'Echo (Live)'}, {name:'Echo (Instrumental)'}
]) assert.equal(search(track,{...row,...override}),undefined);
const pair = {...track,artist:'A / B'};
assert.ok(search(pair,row,{...row,id:2}));
assert.ok(search(pair,{...row,name:'Echo (2021 Remastered Version)',duration:240500}));
assert.equal(search(pair,{...row,name:'Echo (Remastered)',duration:242000}),undefined);
assert.equal(search(pair,{...row,album:{name:'Live 2020'}}),undefined);
assert.equal(search(pair,row,{...row,id:2,artists:[{name:'B'},{name:'A'}]}),undefined);
const credit = '[0,0](0,0,0) 作曲 : Artist';
const vocal = '[0,1200](0,500,0)Hello(500,700,0) world';
const yrc = lyric => run({protocol:2, sourceId:'netease', grants:['music.163.com'], track,
    state:'song', response:JSON.stringify({code:200, yrc:{lyric}})}).lyric;
assert.equal(yrc(credit+'\r\n'+vocal),vocal);
assert.equal(yrc(credit+'\n[800,500](800,500,0)Hello'),credit+'\n[800,500](800,500,0)Hello');
assert.equal(yrc('[0,0](0,0,0)Yeah\n'+vocal),'[0,0](0,0,0)Yeah\n'+vocal);
const input = {protocol:2, sourceId:'netease', grants:['music.163.com'], track:pair};
assert.deepEqual(run({...input,grants:['lrclib.net']}), {});
assert.deepEqual(run({...input,sourceId:'lrclib'}), {});
assert.equal(run(input).request.domain, 'music.163.com');
assert.ok(!run(input).request.path.includes(encodeURIComponent(track.album)));
const first = run({...input,state:'search',response:JSON.stringify({result:{songs:[row,{...row,id:2}]}})});
const lyrics = (fields,purpose,state=first.state) => run({...input,purpose,state,response:JSON.stringify({code:200,...fields})});
const line = '[00:01.00]Hello world', lt = '[00:01.00]你好世界', yt = '[00:00.00]你好世界';
const data = {yrc:{lyric:vocal},lrc:{lyric:line},tlyric:{lyric:lt},ytlrc:{lyric:yt}};
assert.deepEqual(lyrics(data), {lyric:vocal,translation:yt});
assert.deepEqual(lyrics(data,'translation'), {lyric:line,translation:lt});
assert.deepEqual(lyrics({...data,ytlrc:{}}), {lyric:line,translation:lt});
const retry = lyrics({lrc:{lyric:line}},'translation');
assert.equal(retry.request.domain,'music.163.com');
assert.ok(retry.request.path.includes('id=2&'));
assert.deepEqual(lyrics({lrc:{lyric:line}},'translation',retry.state), {reason:"missing_translation"});
assert.deepEqual(lyrics({lrc:{lyric:line}}), {lyric:line});
assert.deepEqual(run({...input,state:'search',response:'<error>'}), {reason:"invalid_response"});
for (const state of ['search', first.state]) {
    const result = body => run({...input,state,response:JSON.stringify(body)});
    assert.deepEqual(result({code:405,msg:'操作频繁，请稍候再试'}), {reason:"throttled"});
    assert.deepEqual(result({code:429,retryAfter:180}), {reason:"throttled",retry_after:180});
    assert.deepEqual(result({code:500}), {reason:"invalid_response"});
}
assert.deepEqual(run({...input,state:'search',response:'{"code":200,"result":{"songCount":0}}'}), {});
console.log('NetEase timing, alternate editions and isolation checks passed');
