// Settings > Général > Appels: offer to take notes when a call app opens the microphone (calls.rs, #642).
(() => {
  const box = document.getElementById("call-detect");
  if (!box) return;
  fetch("/api/settings").then((r) => r.json()).then((s) => { box.checked = s.callDetect !== false; }).catch(() => {});
  box.addEventListener("change", async () => {
    try {
      const r = await fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ callDetect: box.checked }) });
      if (!r.ok) throw new Error();
    } catch (_) { box.checked = !box.checked; }
  });
})();
