// Input: [{"ms": 800, "text": "原文", "translation": "译文"}]
const rows = JSON.parse(input.text);
if (!Array.isArray(rows)) return {};
function timed(field) {
  return rows.filter(r => Number.isInteger(r.ms) && r.ms >= 0 && typeof r[field] === "string")
    .map(r => "[" + Math.floor(r.ms / 60000) + ":" + (r.ms % 60000 / 1000).toFixed(3) + "]" + r[field])
    .join("\n");
}
return { lyric: timed("text"), translation: timed("translation") };
