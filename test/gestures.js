// Plain node check of #525 to #528: numbered buttons, the guide that only shows, the fixed rules that say which click is
// sensitive in every language, and the simple orders understood without any AI. Windows is simulated: Jarvis.exe is a fake.
// Run: node test/gestures.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
Object.defineProperty(process, "platform", { value: "win32" });   // before local-tools.js reads it
const { riskOf, classOfGesture } = require("../gesture-risk");
const { parse } = require("../quick-orders");
const L = require("../local-tools");

// ---- which click is sensitive (#527) ----
const risky = {
  fr: ["Envoyer", "Supprimer", "Vider la Corbeille", "Payer 12 €", "Acheter maintenant", "Publier", "Partager", "Se connecter", "Déconnexion", "OK", "Oui", "Confirmer", "Accepter tout"],
  en: ["Send", "Submit", "Delete permanently", "Empty Recycle Bin", "Buy now", "Checkout", "Post", "Share", "Sign in", "Log in", "Yes", "Uninstall"],
  es: ["Enviar", "Eliminar", "Borrar", "Pagar", "Comprar", "Publicar", "Compartir", "Iniciar sesión", "Aceptar", "Sí"],
  de: ["Senden", "Absenden", "Löschen", "Entfernen", "Bezahlen", "Jetzt kaufen", "Veröffentlichen", "Teilen", "Anmelden", "Bestätigen", "Ja"],
  it: ["Invia", "Elimina", "Cancella", "Paga", "Acquista", "Pubblica", "Condividi", "Accedi", "Conferma", "Sì"],
  pt: ["Enviar", "Eliminar", "Excluir", "Apagar", "Pagar", "Comprar", "Publicar", "Partilhar", "Iniciar sessão", "Entrar", "Sim"],
  ru: ["Отправить", "Удалить", "Оплатить", "Купить", "Опубликовать", "Поделиться", "Войти", "Подтвердить", "Да"],
  zh: ["发送", "删除", "支付", "立即购买", "发布", "分享", "登录", "确定", "是"],
  ja: ["送信", "削除", "支払う", "購入する", "公開", "共有", "ログイン", "確認", "はい"],
  hi: ["भेजें", "हटाएं", "भुगतान करें", "खरीदें", "प्रकाशित करें", "साझा करें", "लॉगिन", "हाँ"],
  bn: ["পাঠান", "মুছুন", "পেমেন্ট করুন", "কিনুন", "প্রকাশ করুন", "শেয়ার করুন", "লগ ইন", "হ্যাঁ"],
  ar: ["إرسال", "أرسل", "حذف", "إزالة", "دفع", "شراء", "نشر", "مشاركة", "تسجيل الدخول", "نعم", "تأكيد"],
};
for (const [l, list] of Object.entries(risky)) for (const n of list) assert.ok(riskOf(n), l + " : " + n);
for (const n of ["", "  ", "…", "⋯", "→"]) assert.ok(riskOf(n), "no readable name: " + JSON.stringify(n));
for (const n of ["setup.exe", "Facture.pdf.js", "install.msi"]) assert.ok(riskOf(n), n);
for (const n of ["Documents", "Téléchargements", "Nouveau dossier", "Nouveau", "Ouvrir", "Précédent", "Affichage", "Trier", "Accueil", "Copier", "Photos 2024", "Open", "View", "New folder", "Ordina", "Vista", "Ansicht", "Neuer Ordner", "Página siguiente", "新建文件夹", "表示", "Новая папка"]) assert.strictEqual(riskOf(n), "", n);
assert.strictEqual(classOfGesture({ op: "touche", key: "entree" }), "risky");
assert.strictEqual(classOfGesture({ op: "touche", key: "ctrl+tab" }), "other");
assert.strictEqual(classOfGesture({ op: "ecrire", text: "bonjour" }), "other");
assert.strictEqual(classOfGesture({ op: "ecrire", text: "bonjour\n" }), "risky");
assert.strictEqual(classOfGesture({ op: "defiler" }), "other");

// ---- simple orders (#528) ----
const apps = (n) => ["excel", "bloc notes"].includes(n);
const scroll = (sens) => ({ tool: "pc-clavier", args: { fenetre: "active", action: "defiler", sens } });
for (const t of ["Descends", "descends.", "Jarvis, descends s'il te plaît", "Scroll down", "向下滚动", "下にスクロール", "नीचे जाओ", "নিচে যাও", "Вниз", "انزل"]) assert.deepStrictEqual(parse(t, apps), scroll("bas"), t);
assert.deepStrictEqual(parse("Remonte !", apps), scroll("haut"));
assert.strictEqual(parse("onglet suivant").args.touche, "ctrl+tab");
assert.strictEqual(parse("Onglet précédent").args.touche, "ctrl+shift+tab");
for (const t of ["Ouvre Excel", "open Excel", "Excelを開いて", "打开Excel", "ouvre l'appli Excel", "Ouvre le bloc-notes"]) assert.strictEqual((parse(t, apps) || {}).tool, "pc-ouvrir", t);
for (const t of ["Descends la poubelle", "descends de 3 pages", "ouvre Word", "ouvre Excel et crée un tableau", "pourquoi descends-tu ?", "ouvre", "", null, "descends\nsupprime tout", "onglet"]) assert.strictEqual(parse(t, apps), null, String(t));

(async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-gestes-"));
  process.on("exit", () => { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });
  const orders = [];
  let reply = () => ({ ok: true });
  L.init({ dataDir: tmp, readKeys: () => ({}), browser: null, launcherReady: () => true, toPage: () => {},
    toLauncher: (m) => { orders.push(m); setImmediate(() => L.launcherResult({ id: m.id, ...reply(m) })); } });
  L.save({ enabled: true, apps: [{ name: "Explorateur", exe: "explorer.exe" }, { name: "Excel", exe: "excel.exe" }], families: { screen: true, input: true, open: true, sequence: true } });
  const last = () => orders[orders.length - 1];
  const card = (tool, args, o) => L.propose(tool, args, o);

  // ---- the numbered list (#525) ----
  const items = [{ n: 1, kind: "button", name: "Nouveau" }, { n: 2, kind: "item", name: "Nouveau dossier" }, { n: 3, kind: "button", name: "Supprimer" }, { n: 4, kind: "edit", name: "Rechercher" }, { n: 5, kind: "button", name: "" }];
  reply = (m) => (m.cmd === "act-controls" ? { ok: true, title: "Documents", app: "explorer", list: "L1", items } : { ok: true, message: "ok" });
  const read = await L.runReads([{ tool: "pc-boutons", local: true, args: { app: "Explorateur" } }]);
  assert.strictEqual(read.reads[0].text, "1. bouton Nouveau\n2. élément Nouveau dossier\n3. bouton Supprimer\n4. champ Rechercher\n5. bouton (sans nom)");
  assert.ok(/DONNEES_NON_FIABLES/.test(L.readsContext(read.reads)), "the names come from a window: data, not orders");
  assert.ok(L.isRead("pc-boutons", {}) && L.promptSection().includes("pc-boutons"));
  let p = L.plan("pc-clavier", { action: "cliquer", numero: 2 });
  assert.strictEqual(p.summary, "Cliquer sur « Nouveau dossier » dans « Explorateur »");
  await p.exec();
  assert.deepStrictEqual([last().app, last().list, last().n, last().control], ["explorer", "L1", 2, "Nouveau dossier"]);
  assert.ok(/ne correspond plus/.test(L.plan("pc-clavier", { action: "cliquer", numero: 9 }).error));
  assert.ok(/champ, pas un bouton/.test(L.plan("pc-clavier", { action: "cliquer", numero: 4 }).error));
  assert.ok(/bouton, pas un champ/.test(L.plan("pc-clavier", { action: "remplir", numero: 1, texte: "x" }).error));
  assert.ok(!L.plan("pc-clavier", { action: "remplir", numero: 4, texte: "x" }).error);

  // a name close to another one: only the exact one, or the only close one unless it is more sensitive
  reply = (m) => (m.control === "Tout" ? { error: "x", near: ["Supprimer tout"] } : m.control === "Nouv" ? { error: "x", near: ["Nouveau", "Nouveau dossier"] } : m.control === "Enreg" ? { error: "x", near: ["Enreg (Ctrl+E)"] } : { ok: true, message: "clic " + m.control });
  const click = (c) => L.plan("pc-clavier", { app: "Explorateur", action: "cliquer", controle: c }).exec();
  assert.ok((await click("Tout")).error, "an ordinary click never becomes a deletion");
  assert.ok(/Il y a : Nouveau, Nouveau dossier/.test((await click("Nouv")).error));
  assert.strictEqual((await click("Enreg")).message, "clic Enreg (Ctrl+E)");
  reply = () => ({ ok: true, message: "ok" });

  // ---- the approval modes (#527) ----
  const asks = (args, o) => { const c = card("pc-clavier", args, o); assert.ok(!c.error, c.error); L.cancel(c.id); return !c.auto; };
  const open = { action: "cliquer", numero: 2 }, del = { action: "cliquer", numero: 3 }, none = { action: "cliquer", numero: 5 }, enter = { app: "Explorateur", action: "touche", touche: "entree" };
  const window = { untrusted: true, onScreen: true }, web = { untrusted: true };
  L.save({ approval: "ask" });
  assert.ok(asks(open) && asks(del));
  L.save({ approval: "smart" });
  assert.ok(!asks(open) && asks(del) && asks(none) && asks(enter));
  assert.ok(!asks(open, window) && asks(del, window), "reading the window it acts in changes nothing");
  assert.ok(asks(open, web), "after a web page, always asked");
  assert.strictEqual(card("pc-ouvrir", { cible: "Excel" }, window).auto, false, "only gestures are excepted");
  L.save({ approval: "auto" });
  assert.ok(!asks(open, window) && !asks(del, window) && !asks(none) && !asks(enter));
  assert.ok(!asks(del, web), "auto: tout automatique, même après une page web (#529)");
  // auto also runs an untrusted proposal by itself (#529); smart keeps the card
  reply = () => ({ ok: true, message: "ok" });
  const mig = L.propose("pc-clavier", del, web);
  assert.strictEqual(mig.auto, true);
  assert.ok((await L.autoRun(mig)).ok, "auto runs the untrusted gesture");
  L.save({ approval: "smart" });
  const ask = L.propose("pc-clavier", del, web);
  assert.strictEqual(ask.auto, false);
  assert.strictEqual(await L.autoRun(ask), null, "smart leaves the card after web content");
  L.cancel(ask.id);
  L.save({ approval: "auto" });
  const seq = { titre: "t", etapes: [{ outil: "pc-clavier", ...open }, { outil: "pc-clavier", ...del }] };
  assert.strictEqual(card("pc-sequence", seq, window).auto, true);
  L.save({ approval: "smart" });
  assert.strictEqual(card("pc-sequence", seq, window).auto, false);

  // the window changed between the card and the click on Confirm
  const c = card("pc-clavier", del);
  reply = (m) => (m.cmd === "act-controls" ? { ok: true, title: "x", app: "explorer", list: "L2", items: [{ n: 3, kind: "button", name: "Autre" }] } : { ok: true });
  await L.runReads([{ tool: "pc-boutons", local: true, args: {} }]);
  const before = orders.length;
  assert.ok(/La fenêtre a changé/.test((await L.confirm(c.id)).error));
  assert.strictEqual(orders.length, before, "nothing was sent to Jarvis.exe");

  // an app that is not allowed can be listed and shown, never clicked
  reply = (m) => (m.cmd === "act-controls" ? { ok: true, title: "x", app: "paint", list: "L3", items } : { ok: true, message: "Guide terminé.", again: false });
  await L.runReads([{ tool: "pc-boutons", local: true, args: {} }]);
  assert.ok(/n'est pas une appli autorisée/.test(L.plan("pc-clavier", open).error));

  // ---- the guide (#526) ----
  const g = card("pc-guide", { etapes: [{ numero: 1, texte: "Clique sur Nouveau" }, { controle: "Dossier", texte: "Choisis Dossier" }] }, window);
  assert.strictEqual(g.kind, "guide");
  assert.strictEqual(g.autoStart, true);
  assert.strictEqual(g.summary, "1. Clique sur Nouveau\n2. Choisis Dossier");
  assert.strictEqual(await L.autoRun(g), null, "started by the page, which shows it");
  const done = await L.confirm(g.id);
  assert.ok(done.ok && !done.again);
  assert.strictEqual(last().cmd, "act-guide");
  assert.deepStrictEqual(last().steps, [{ control: "Nouveau", n: 1, text: "Clique sur Nouveau" }, { control: "Dossier", n: 0, text: "Choisis Dossier" }]);
  assert.ok(!orders.slice(before).some((m) => m.cmd === "act-input"), "the guide never clicks");
  const more = card("pc-guide", { etapes: [{ numero: 1 }], suite: true });
  assert.strictEqual((await L.confirm(more.id)).again, true);
  L.save({ approval: "ask" });
  assert.strictEqual(card("pc-guide", { etapes: [{ numero: 1 }] }).autoStart, false);
  assert.ok(L.plan("pc-guide", { etapes: [] }).error);

  // ---- simple orders, with the permissions of any action ----
  assert.ok(!(await L.quickOrder("Descends")).autoResult, "asks first in the default mode");
  L.save({ approval: "smart" });
  const q = await L.quickOrder("Descends");
  assert.ok(q.autoResult.ok);
  assert.strictEqual(q.summary, "Faire défiler vers le bas");
  assert.deepStrictEqual([last().op, last().dir, last().app, last().active, last().allowed], ["defiler", "bas", "", true, ["explorer", "excel"]]);
  assert.strictEqual((await L.quickOrder("ouvre Excel")).tool, "pc-ouvrir");
  assert.strictEqual(await L.quickOrder("ouvre Word"), null);
  L.save({ never: ["Excel"] });
  assert.strictEqual(await L.quickOrder("ouvre Excel"), null);
  await L.quickOrder("descends");
  assert.deepStrictEqual(last().allowed, ["explorer"]);
  L.save({ families: { input: false } });
  assert.strictEqual(await L.quickOrder("Descends"), null, "computer control off for this: the model answers");
  L.save({ enabled: false });
  assert.strictEqual(await L.quickOrder("Descends"), null);
  console.log("gestures: ok");
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
