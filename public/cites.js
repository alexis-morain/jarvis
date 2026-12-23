// Meeting citations in an answer (#645): the server writes "[title, mm:ss]" and lists, in `cites`, the labels
// it can open ({ label, id, t }). Only those become links; everything stays text, never HTML.
(() => {
  // -> [string | cite], in order. A label that is not in `cites` stays text.
  function parts(text, cites) {
    let out = [String(text || "")];
    for (const c of cites || []) {
      if (!c || !c.label) continue;
      out = out.flatMap((p) => (typeof p === "string" ? p.split(c.label).flatMap((s, i) => (i ? [c, s] : [s])) : [p]));
    }
    return out.filter((p) => p !== "");
  }

  // The answer without its references: what is read aloud or typed elsewhere.
  function unspoken(text, cites) {
    let out = String(text || "");
    for (const c of cites || []) if (c && c.label) out = out.split(" " + c.label).join("").split(c.label).join("");
    return out;
  }

  // Turns the labels found in `el`'s text into buttons calling open(id, seconds).
  function link(el, cites, open) {
    if (!cites || !cites.length) return;
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    const texts = [];
    while (walker.nextNode()) texts.push(walker.currentNode);
    for (const node of texts) {
      const found = parts(node.data, cites);
      if (!found.some((p) => typeof p !== "string")) continue;
      node.replaceWith(...found.map((p) => {
        if (typeof p === "string") return document.createTextNode(p);
        const b = document.createElement("button");
        b.type = "button";
        b.className = "link-btn cite";
        b.dataset.noi18n = "";
        b.textContent = p.label;
        b.addEventListener("click", () => open(p.id, p.t));
        return b;
      }));
    }
  }

  window.Cites = { parts, unspoken, link };
})();
