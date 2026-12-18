(() => {
  const listeners = new Set();
  let source = null;
  let activeId = "";

  function connect() {
    if (source) return;
    source = new EventSource("/api/native-speech/events");
    source.onmessage = (e) => {
      let data;
      try { data = JSON.parse(e.data); } catch (_) { return; }
      if (data.action !== "speech") return;
      for (const fn of listeners) fn(data);
    };
    source.onerror = () => { source.close(); source = null; setTimeout(connect, 1500); };
  }

  async function engine() {
    try {
      const r = await fetch("/api/ai");
      if (!r.ok) return "chrome";
      const ai = await r.json();
      const first = (ai.chains && ai.chains.dictation || []).find((x) => x.ready);
      return first ? first.provider : "chrome";
    } catch (_) { return "chrome"; }
  }

  async function start(mode) {
    connect();
    const r = await fetch("/api/native-speech/start", {
      method: "POST", headers: { "Content-Type": "application/json", "X-Jarvis": "1" },
      body: JSON.stringify({ mode, language: window.SPEECH_LOCALE || "fr-FR" }),
    });
    const result = await r.json().catch(() => ({}));
    if (r.ok) activeId = result.id;
    return r.ok ? result : { error: result.error || "nativeSpeechUnavailable", code: result.code || "nativeSpeechUnavailable" };
  }

  function message(code) {
    if (code === "languageUnavailable") return "Aucun moteur vocal Windows n'est installé pour cette langue. Installe sa reconnaissance vocale dans les paramètres Windows.";
    if (code === "microphonePermission" || code === "permission-microphone") return "L'accès au micro est refusé. Autorise-le dans les réglages de confidentialité de ton système.";
    if (code === "speech-permission") return "L'accès à la reconnaissance vocale est refusé. Autorise-le dans les réglages de confidentialité de ton système.";
    return "La reconnaissance vocale du système n'a pas marché. Vérifie le micro et réessaie.";
  }

  function stop(id) {
    if (!id) return Promise.resolve();
    if (activeId === id) activeId = "";
    return fetch("/api/native-speech/stop", { method: "POST", keepalive: true, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: JSON.stringify({ id }) }).catch(() => {});
  }

  connect();
  window.addEventListener("pagehide", () => { if (activeId) stop(activeId); });
  window.JarvisSpeech = {
    engine,
    start,
    stop,
    message,
    subscribe(fn) { listeners.add(fn); return () => listeners.delete(fn); },
  };
})();
