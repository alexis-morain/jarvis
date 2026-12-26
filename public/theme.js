// The look of Nemos (#776): light, dark or the computer's, and a main colour. Loaded in the <head> of every window, right
// after style.css, so nothing is ever painted in the wrong colours. Kept in this page's storage, like the language.
(() => {
  const root = document.documentElement, dark = matchMedia("(prefers-color-scheme: dark)");
  const PRESETS = [["", "Violet"], ["#2563eb", "Bleu"], ["#1d8a5a", "Vert"], ["#d6336c", "Rose"], ["#c2571a", "Orange"], ["#64748b", "Gris"]];
  const ORIGIN = "#7c4dff";
  // every violet of the palette (style.css): the chosen colour takes their place
  const SHADES = ["50", "100", "150", "200", "300", "400", "500", "600", "700", "900", "clair", "pale", "500-voile", "500-ombre"].map((n) => "--couleur-violet-" + n);
  const GRADIENT = {
    "--degrade-texte": "linear-gradient(135deg, var(--couleur-violet-600), var(--couleur-violet-500))",
    "--degrade-milieu-1": "var(--couleur-violet-500)", "--degrade-milieu-2": "var(--couleur-violet-500)", "--degrade-fin": "var(--couleur-violet-400)",
    "--degrade-bouton-1": "var(--couleur-violet-500)", "--degrade-bouton-2": "var(--couleur-violet-500)",
  };
  const isColor = (c) => /^#[0-9a-f]{6}$/i.test(c || "");
  const mode = () => { const m = localStorage.getItem("nemos.theme"); return m === "dark" || m === "auto" ? m : "light"; };
  const accent = () => { const c = localStorage.getItem("nemos.accent"); return isColor(c) ? c.toLowerCase() : ""; };

  const parse = (c) => {
    if (c[0] === "#") return [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
    return (c.match(/[\d.]+/g) || []).map(Number);
  };
  const luminance = (rgb) => rgb.slice(0, 3).map((v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; })
    .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  function hueOf([r, g, b]) {
    const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min, l = (max + min) / 510;
    if (!d) return [0, 0];
    const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return [h * 60, d / 255 / (1 - Math.abs(2 * l - 1))];
  }
  function fromHsl(h, s, l) {
    const a = s * Math.min(l, 1 - l);
    return [0, 8, 4].map((n) => { const k = (n + h / 30) % 12; return 255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))); });
  }
  // the hue of the chosen colour with the luminance of the violet it replaces: every contrast of the palette is kept,
  // and the quiet shades stay quiet
  function shade(value, [h, strength]) {
    const from = parse(value), wanted = luminance(from), s = strength * hueOf(from)[1];
    let low = 0, high = 1;
    for (let i = 0; i < 20; i++) { const mid = (low + high) / 2; if (luminance(fromHsl(h, s, mid)) < wanted) low = mid; else high = mid; }
    const rgb = fromHsl(h, s, low).map(Math.floor).join(", ");
    return from.length > 3 ? `rgba(${rgb}, ${from[3]})` : `rgb(${rgb})`;
  }

  function apply() {
    const isDark = mode() === "dark" || (mode() === "auto" && dark.matches), color = accent();
    if (isDark) root.dataset.theme = "dark"; else delete root.dataset.theme;
    for (const name of [...SHADES, ...Object.keys(GRADIENT)]) root.style.removeProperty(name);
    if (color) {
      const css = getComputedStyle(root), hue = hueOf(parse(color));
      const own = SHADES.map((name) => [name, css.getPropertyValue(name).trim()]).filter(([, v]) => v).map(([name, v]) => [name, shade(v, hue)]);
      for (const [name, v] of [...own, ...Object.entries(GRADIENT)]) root.style.setProperty(name, v);
    }
    const bar = document.querySelector('meta[name="theme-color"]');
    if (bar) bar.content = isDark ? "#14111d" : "#fcfbff";
  }
  apply();
  dark.addEventListener("change", apply);
  // paper is white: a note is printed with the light colours
  addEventListener("beforeprint", () => { delete root.dataset.theme; });
  addEventListener("afterprint", apply);

  function settings() {
    const box = document.getElementById("theme-accents");
    const show = () => {
      for (const r of document.querySelectorAll('input[name="theme-mode"]')) r.checked = r.value === mode();
      if (!box) return;
      for (const b of box.querySelectorAll(".theme-dot")) b.setAttribute("aria-pressed", String(b.dataset.color === accent()));
      document.getElementById("theme-own").value = accent() || ORIGIN;
    };
    // the choice made in another window
    addEventListener("storage", (e) => { if (e.key === null || e.key === "nemos.theme" || e.key === "nemos.accent") { apply(); show(); } });
    if (!box) return;
    const choose = (key, value) => { localStorage.setItem(key, value); apply(); show(); };
    document.getElementById("theme-mode").addEventListener("change", (e) => choose("nemos.theme", e.target.value));
    const own = document.getElementById("theme-own");
    own.addEventListener("input", () => choose("nemos.accent", own.value));
    document.getElementById("theme-reset").addEventListener("click", () => choose("nemos.accent", ""));
    own.parentElement.before(...PRESETS.map(([color, name]) => {
      const b = document.createElement("button");
      b.type = "button"; b.className = "theme-dot"; b.dataset.color = color; b.title = name; b.setAttribute("aria-label", name);
      b.style.background = color || ORIGIN;
      b.addEventListener("click", () => choose("nemos.accent", color));
      return b;
    }));
    show();
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", settings); else settings();
})();
