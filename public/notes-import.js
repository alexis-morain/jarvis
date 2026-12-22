// A recording made elsewhere becomes a note (#647): the « Importer un enregistrement » button of the
// notes list, or an audio file dropped on it. The server cuts it into chunks for the transcription queue.
(() => {
  const home = document.getElementById("notes-home");
  const btn = document.getElementById("note-import");
  if (!home || !btn) return;
  const input = document.createElement("input");
  input.type = "file";
  input.accept = "audio/*,video/mp4,video/quicktime,.wav,.mp3,.m4a,.aac,.ogg,.opus,.flac,.webm,.mp4,.mov";
  input.hidden = true;
  home.appendChild(input);
  let busy = false;

  async function importFile(file) {
    if (!file || busy) return;
    busy = true;
    btn.disabled = true;
    home.classList.add("importing");
    const label = btn.querySelector("span");
    const was = label.textContent;
    label.textContent = "Import de l'enregistrement…";
    try {
      const q = new URLSearchParams({ name: file.name, modified: String(file.lastModified || "") });
      const r = await fetch("/api/meeting/import?" + q, {
        method: "POST",
        headers: { "X-Nemos": "1", "Content-Type": file.type || "application/octet-stream" },
        body: file,
        signal: AbortSignal.timeout(30 * 60 * 1000),
      });
      const d = await r.json().catch(() => ({}));
      if (!r.ok || !d.id) alert(d.error || "L'import de l'enregistrement a échoué.");
      else if (typeof openNoteById === "function") await openNoteById(d.id);
    } catch (_) {
      alert("Impossible de joindre le moteur de Nemos.");
    } finally {
      busy = false;
      btn.disabled = false;
      home.classList.remove("importing");
      label.textContent = was;
    }
  }

  btn.addEventListener("click", () => { if (!busy) input.click(); });
  input.addEventListener("change", () => {
    const f = input.files && input.files[0];
    input.value = "";
    importFile(f);
  });

  const hasFiles = (e) => e.dataTransfer && [...e.dataTransfer.types].includes("Files");
  let depth = 0;
  home.addEventListener("dragenter", (e) => { if (!hasFiles(e)) return; e.preventDefault(); depth++; home.classList.add("drop-audio"); });
  home.addEventListener("dragover", (e) => { if (hasFiles(e)) e.preventDefault(); });
  home.addEventListener("dragleave", () => { if (depth && --depth === 0) home.classList.remove("drop-audio"); });
  home.addEventListener("drop", (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth = 0;
    home.classList.remove("drop-audio");
    importFile(e.dataTransfer.files[0]);
  });
})();
