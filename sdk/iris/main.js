if (input.event !== "ui.open") return {};
const song = input.track;
return {
  page: true,
  title: song ? song.title.slice(0, 64) : "今天想听点什么？",
  summary: song ? [song.artist, song.album].filter(Boolean).join("  ·  ").slice(0, 228) : "从本地曲库挑选一首歌",
  blocks: [
    {kind:"metric",col:0,row:0,span:4,label:"曲库",value:input.library.tracks+" 首"},
    {kind:"metric",col:4,row:0,span:4,label:"播放列表",value:String(input.library.playlists)},
    {kind:"metric",col:8,row:0,span:4,label:"当前队列",value:input.queue.count+" 首"},
    {kind:"progress",col:0,row:1,span:8},
    {kind:"volume",col:8,row:1,span:4}
  ],
  rows: [
    {label:"播放状态", value:input.playback.playing ? "播放中" : "暂停"},
    {label:"歌词", value:input.lyrics.bilingual ? "双语" : input.lyrics.timed ? "同步" : "无时间轴"}
  ],
  actions: [
    {label:input.playback.playing ? "暂停" : "播放", kind:"toggle"},
    {label:"下一首", kind:"next"},
    {label:"队列", kind:"queue"},
    {label:"播放顺序", kind:"mode"},
    {label:"均衡器", kind:"navigate", value:"eq"},
    {label:"迷你窗", kind:"mini"}
  ]
};
