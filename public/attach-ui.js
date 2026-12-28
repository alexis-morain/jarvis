// Files and photos attached to a Dialogue question (#163): a paperclip (or drag and drop) and a camera in the text bar.
// Everything stays in memory until the question is sent; the server then keeps a copy with the conversation (documents.rs).
// The camera is asked for when the user clicks it, never before. Server side: attachments.js.
(function () {
  const MAX_FILES = 4;
  const MAX_TOTAL = 4 * 1024 * 1024;   // decoded bytes, same limit as attachments.js
  const MAX_TEXT_FILE = 200 * 1024;
  const MAX_SIDE = 1600;               // photos are shrunk before sending
  const TEXT_EXT = /\.(txt|md|markdown|csv|tsv|json|xml|html?|css|js|ts|py|log|ini|ya?ml|toml|sql|srt|vtt|ics|rtf)$/i;
  const $ = (id) => document.getElementById(id);
  const t = (s) => (window.tr ? window.tr(s) : s);

  let items = [];        // { name, mime, data | text, size, thumb?, camera? }
  let taken = [];        // what the last question took, put back if it fails
  const form = $("text-form"), screenBtn = $("composer-screen");
  if (!form || !screenBtn) return;

  const ICON = (d) => `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const mkBtn = (id, title, svg) => {
    const b = document.createElement("button");
    b.type = "button"; b.id = id; b.className = "bar-icon"; b.title = title; b.setAttribute("aria-label", title); b.innerHTML = svg;
    return b;
  };
  const fileBtn = mkBtn("composer-attach", "Joindre un fichier (image, PDF ou texte)", ICON('<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48"/>'));
  const camBtn = mkBtn("composer-camera", "Prendre une photo avec la caméra", ICON('<path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3z"/><circle cx="12" cy="13" r="3"/>'));
  screenBtn.before(fileBtn, camBtn);

  const input = document.createElement("input");
  input.type = "file"; input.multiple = true; input.hidden = true;
  input.accept = "image/*,application/pdf,text/*,.md,.csv,.json,.xml,.log,.yml,.yaml,.srt,.vtt,.ics";
  form.appendChild(input);

  // the chips above the bar, and a line for errors
  const chips = document.createElement("div");
  chips.id = "attach-chips"; chips.className = "attach-chips"; chips.hidden = true;
  form.before(chips);

  const flash = (msg) => {
    const el = document.createElement("span");
    el.className = "attach-err"; el.setAttribute("role", "alert");
    el.textContent = t(msg);
    chips.hidden = false; chips.prepend(el);
    setTimeout(() => { el.remove(); if (!items.length && !chips.children.length) chips.hidden = true; }, 6000);
  };

  function render() {
    chips.querySelectorAll(".attach-chip").forEach((n) => n.remove());
    items.forEach((it, i) => {
      const c = document.createElement("span");
      c.className = "attach-chip"; c.dataset.noi18n = "";
      if (it.thumb) { const im = document.createElement("img"); im.src = it.thumb; im.alt = ""; c.appendChild(im); }
      const n = document.createElement("span"); n.className = "attach-name"; n.textContent = it.camera ? "Photo" : it.name; c.appendChild(n);
      const x = document.createElement("button");
      x.type = "button"; x.textContent = "×"; x.title = t("Retirer la pièce jointe"); x.setAttribute("aria-label", t("Retirer la pièce jointe"));
      x.addEventListener("click", () => { items.splice(i, 1); render(); });
      c.appendChild(x); chips.appendChild(c);
    });
    chips.hidden = !items.length && !chips.children.length;
  }

  const total = () => items.reduce((a, it) => a + (it.size || 0), 0);
  const readAs = (file, how) => new Promise((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(r.result); r.onerror = () => no(r.error);
    how === "text" ? r.readAsText(file) : r.readAsDataURL(file);
  });

  // An image becomes a JPEG of at most MAX_SIDE pixels (smaller upload, EXIF data dropped).
  function shrink(src) {
    return new Promise((ok, no) => {
      const im = new Image();
      im.onload = () => {
        const k = Math.min(1, MAX_SIDE / Math.max(im.naturalWidth, im.naturalHeight));
        const c = document.createElement("canvas");
        c.width = Math.max(1, Math.round(im.naturalWidth * k)); c.height = Math.max(1, Math.round(im.naturalHeight * k));
        const g = c.getContext("2d");
        g.fillStyle = "#fff"; g.fillRect(0, 0, c.width, c.height); g.drawImage(im, 0, 0, c.width, c.height);
        const url = c.toDataURL("image/jpeg", 0.85);
        ok(url);
      };
      im.onerror = () => no(new Error("img"));
      im.src = src;
    });
  }
  const b64 = (url) => url.slice(url.indexOf(",") + 1);
  const bytesOf = (b) => Math.floor((b.length * 3) / 4);

  async function addFile(file) {
    if (items.length >= MAX_FILES) return flash("Joins 4 fichiers au plus à la fois.");
    try {
      const mime = (file.type || "").toLowerCase();
      if (mime.startsWith("image/")) {
        const url = await shrink(await readAs(file, "url"));
        const data = b64(url);
        if (total() + bytesOf(data) > MAX_TOTAL) return flash("Les fichiers joints sont trop lourds (4 Mo au plus en tout).");
        items.push({ name: file.name || "image", mime: "image/jpeg", data, size: bytesOf(data), thumb: url });
      } else if (mime === "application/pdf" || /\.pdf$/i.test(file.name)) {
        if (total() + file.size > MAX_TOTAL) return flash("Les fichiers joints sont trop lourds (4 Mo au plus en tout).");
        const data = b64(await readAs(file, "url"));
        items.push({ name: file.name, mime: "application/pdf", data, size: file.size });
      } else if (mime.startsWith("text/") || TEXT_EXT.test(file.name) || mime === "application/json") {
        if (file.size > MAX_TEXT_FILE) return flash("Ce fichier texte est trop long (200 Ko au plus).");
        if (total() + file.size > MAX_TOTAL) return flash("Les fichiers joints sont trop lourds (4 Mo au plus en tout).");
        items.push({ name: file.name, mime: "text/plain", text: await readAs(file, "text"), size: file.size });
      } else return flash("Ce type de fichier n'est pas lu (images, PDF et fichiers texte seulement).");
    } catch (_) { return flash("Ce fichier n'a pas pu être lu."); }
    render();
  }
  async function addFiles(list) { for (const f of Array.from(list || [])) await addFile(f); }

  fileBtn.addEventListener("click", () => input.click());
  input.addEventListener("change", async () => { await addFiles(input.files); input.value = ""; });

  // drag and drop onto the Dialogue (only while it is the visible tab)
  const log = $("log");
  const drop = document.createElement("div");
  drop.className = "attach-drop"; drop.hidden = true; drop.textContent = t("Dépose ton fichier pour le joindre à ta question");
  document.body.appendChild(drop);
  const hasFiles = (e) => e.dataTransfer && Array.from(e.dataTransfer.types || []).includes("Files");
  const dialogShown = () => log && log.offsetParent !== null;
  let depth = 0;
  window.addEventListener("dragenter", (e) => { if (!hasFiles(e) || !dialogShown()) return; e.preventDefault(); depth++; drop.hidden = false; });
  window.addEventListener("dragover", (e) => { if (hasFiles(e) && dialogShown()) e.preventDefault(); });
  window.addEventListener("dragleave", () => { depth = Math.max(0, depth - 1); if (!depth) drop.hidden = true; });
  window.addEventListener("drop", (e) => {
    if (!hasFiles(e) || !dialogShown()) return;
    e.preventDefault(); depth = 0; drop.hidden = true;
    addFiles(e.dataTransfer.files);
  });

  // ---- camera ----
  let modal = null, stream = null;
  function stopStream() { if (stream) { stream.getTracks().forEach((tk) => tk.stop()); stream = null; } }
  function closeCamera() { stopStream(); if (modal) { modal.remove(); modal = null; } }

  async function openCamera() {
    if (modal) return;
    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) return flash("La caméra ne démarre pas pour le moment.");
    if (items.length >= MAX_FILES) return flash("Joins 4 fichiers au plus à la fois.");
    // the browser asks for permission here, on this click
    try { stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment", width: { ideal: 1920 } }, audio: false }); }
    catch (e) {
      const n = e && e.name;
      return flash(n === "NotFoundError" || n === "OverconstrainedError" ? "Aucune caméra n'a été trouvée sur cet ordinateur."
        : n === "NotAllowedError" || n === "SecurityError" ? "Autorise la caméra dans la demande du navigateur, puis réessaie."
        : "La caméra ne démarre pas pour le moment.");
    }
    modal = document.createElement("div");
    modal.className = "modal attach-cam"; modal.setAttribute("role", "dialog"); modal.setAttribute("aria-modal", "true"); modal.setAttribute("aria-label", t("Caméra"));
    modal.innerHTML = `<div class="modal-box"><h2>Caméra</h2>
      <div class="attach-stage"><video autoplay playsinline muted></video><img alt="" hidden></div>
      <p class="muted">Rien n'est enregistré : la photo n'est envoyée à l'IA qu'avec ta question.</p>
      <div class="modal-foot attach-foot">
        <button type="button" class="pill-btn" data-act="cancel">Annuler</button>
        <button type="button" class="pill-btn" data-act="retake" hidden>Reprendre</button>
        <button type="button" class="pill-btn primary" data-act="shoot">Prendre la photo</button>
        <button type="button" class="pill-btn primary" data-act="keep" hidden>Joindre la photo</button>
      </div></div>`;
    document.body.appendChild(modal);
    const video = modal.querySelector("video"), still = modal.querySelector(".attach-stage img");
    const btn = (a) => modal.querySelector(`[data-act="${a}"]`);
    video.srcObject = stream;
    let shot = "";
    const setShot = (url) => {
      shot = url; still.src = url || ""; still.hidden = !url; video.hidden = Boolean(url);
      btn("shoot").hidden = Boolean(url); btn("keep").hidden = !url; btn("retake").hidden = !url;
    };
    modal.addEventListener("click", async (e) => {
      if (e.target === modal) return closeCamera();
      const a = e.target.closest("[data-act]") && e.target.closest("[data-act]").dataset.act;
      if (a === "cancel") closeCamera();
      else if (a === "retake") setShot("");
      else if (a === "shoot") {
        if (!video.videoWidth) return;
        const c = document.createElement("canvas");
        c.width = video.videoWidth; c.height = video.videoHeight;
        c.getContext("2d").drawImage(video, 0, 0);
        try { setShot(await shrink(c.toDataURL("image/jpeg", 0.92))); } catch (_) { flash("Ce fichier n'a pas pu être lu."); }
      } else if (a === "keep" && shot) {
        const data = b64(shot);
        if (total() + bytesOf(data) > MAX_TOTAL) { closeCamera(); return flash("Les fichiers joints sont trop lourds (4 Mo au plus en tout)."); }
        items.push({ name: "photo.jpg", mime: "image/jpeg", data, size: bytesOf(data), thumb: shot, camera: true });
        closeCamera(); render();
      }
    });
    modal.addEventListener("keydown", (e) => { if (e.key === "Escape") closeCamera(); });
    btn("shoot").focus();
  }
  camBtn.addEventListener("click", openCamera);

  // ---- used by app.js ----
  window.hasAttachments = () => items.length > 0;
  // What the question carries; the bar is emptied. putBackAttachments() restores it if the question fails.
  window.takeAttachments = () => {
    taken = items; items = []; render();
    return taken.map((it) => (it.text !== undefined ? { name: it.name, mime: it.mime, text: it.text } : { name: it.name, mime: it.mime, data: it.data }));
  };
  window.putBackAttachments = () => { if (taken.length && !items.length) { items = taken; render(); } taken = []; };
  // The mention kept in the session instead of the content.
  window.attachmentsMention = (list) => {
    if (!list.length) return "";
    return list.map((a) => (a.mime === "image/jpeg" && /^photo\.jpg$/.test(a.name) ? "[photo jointe]" : `[fichier joint : ${a.name}]`)).join(" ");
  };
})();
