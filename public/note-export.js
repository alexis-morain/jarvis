// A meeting note as files (subtitles, file name) and the names given to its speakers. No DOM here:
// test/note-export.js runs it as is.
(() => {
  const speakerOf = (s, names) => {
    const label = String((s && s.speaker) || "");
    const name = names && Object.prototype.hasOwnProperty.call(names, label) ? String(names[label] || "") : "";
    return name || label;
  };

  // Times restart at 0 with each recording of the same note: `at` places every segment on one timeline.
  function cues(note, label) {
    const names = note.speakerNames || {};
    const segs = (note.transcript || []).filter((s) => String(s.text || "").trim());
    const atOf = (s) => { const t = Date.parse(s.at || ""); return Number.isFinite(t) ? t / 1000 : null; };
    const zero = Math.min(...segs.map((s) => (atOf(s) === null ? 0 : atOf(s) - (+s.start_time || 0))));
    return segs.map((s) => {
      const at = atOf(s);
      const start = Math.max(0, at === null ? +s.start_time || 0 : at - zero);
      const length = (+s.end_time || 0) - (+s.start_time || 0);
      const own = names[s.speaker];
      const who = own ? speakerOf(s, names) : label(String(s.speaker || ""));
      return { seg: s, start, end: start + (length > 0 ? length : 1), who, text: String(s.text).replace(/\s*\n\s*/g, " ").trim() };
    }).sort((a, b) => a.start - b.start);
  }

  // The index in note.transcript of the segment at `t` seconds on that timeline (#645), -1 without any.
  function segmentAt(note, t) {
    const list = cues(note, (s) => s);
    const hit = list.find((c) => c.start >= t - 0.05) || list[list.length - 1];
    return hit ? note.transcript.indexOf(hit.seg) : -1;
  }

  function clock(sec, sep) {
    const ms = Math.round(sec * 1000);
    const p = (n, w = 2) => String(n).padStart(w, "0");
    return `${p(Math.floor(ms / 3600000))}:${p(Math.floor(ms / 60000) % 60)}:${p(Math.floor(ms / 1000) % 60)}${sep}${p(ms % 1000, 3)}`;
  }

  // label(text): how the page shows a stored label ("Moi" in the user's language); chosen names stay as typed.
  // SRT has no escape of its own; players read <i>, <font>… as tags and decode &lt;
  const srtText = (t) => t.replace(/</g, "&lt;").replace(/>/g, "&gt;");
  function srt(note, label) {
    return cues(note, label).map((c, i) => [i + 1, clock(c.start, ",") + " --> " + clock(c.end, ","), srtText((c.who ? c.who + " : " : "") + c.text), ""].join("\r\n")).join("\r\n");
  }

  function vtt(note, label) {
    const list = cues(note, label);
    if (!list.length) return "WEBVTT\n";
    const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    return "WEBVTT\n\n" + list.map((c) => clock(c.start, ".") + " --> " + clock(c.end, ".") + "\n" + (c.who ? "<v " + esc(c.who) + ">" : "") + esc(c.text) + "\n").join("\n");
  }

  // "2026-12-22 Point équipe.md": the date of the meeting, then its title without what Windows or macOS refuse.
  function fileName(note, ext) {
    const d = new Date(note.eventStart || note.startedAt || note.createdAt || Date.now());
    const day = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    const title = String(note.title || "").replace(/[\\/:*?"<>|\u0000-\u001f]/g, " ").replace(/\s+/g, " ").replace(/^[\s.]+|[\s.]+$/g, "").slice(0, 100).trim() || "Sans titre";
    return `${day} ${title}.${ext}`;
  }

  // Words the user or the transcription wrote, kept as text in Markdown: no emphasis, link, heading nor HTML tag.
  const mdText = (t) => String(t).replace(/[\\`*_[\]<>#]/g, "\\$&");

  // "**Claire** (10:00) : …", one paragraph per segment. time(at) formats the hour.
  function transcriptMd(note, time) {
    return (note.transcript || []).map((s) => `**${mdText(speakerOf(s, note.speakerNames))}** (${time(s.at)}) : ${mdText(s.text)}`).join("\n\n");
  }

  // The Markdown made above as plain text: no bold marks, no escapes.
  const plainText = (md) => md.replace(/\*\*((?:\\.|[^*\\])+)\*\*/g, "$1").replace(/\\([\\`*_[\]<>#])/g, "$1");

  // Moves a block's headings down so the highest one sits at `top` (### under a ## section), at most ######.
  function nestHeadings(md, top) {
    const levels = [...String(md).matchAll(/^(#{1,6})\s/gm)].map((m) => m[1].length);
    const shift = levels.length ? Math.max(0, top - Math.min(...levels)) : 0;
    return shift ? md.replace(/^(#{1,6})(?=\s)/gm, (h) => "#".repeat(Math.min(6, h.length + shift))) : md;
  }

  window.NoteExport = { segmentAt, speakerOf, srt, vtt, fileName, mdText, transcriptMd, plainText, nestHeadings };
})();
