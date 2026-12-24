// Settings > Général > Appels: offer to take notes when a call app opens the microphone (#642), and when a meeting of
// the calendar starts (#757). Both are watched by the host (calls.rs).
(() => {
  const boxes = [["call-detect", "callDetect"], ["meeting-offer", "meetingOffer"]].map(([id, key]) => [document.getElementById(id), key]).filter(([box]) => box);
  if (!boxes.length) return;
  fetch("/api/settings").then((r) => r.json()).then((s) => { for (const [box, key] of boxes) box.checked = s[key] !== false; }).catch(() => {});
  for (const [box, key] of boxes) box.addEventListener("change", async () => {
    try {
      const r = await fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ [key]: box.checked }) });
      if (!r.ok) throw new Error();
    } catch (_) { box.checked = !box.checked; }
  });
})();
