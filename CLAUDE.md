# CLAUDE.md

Jarvis : assistant vocal gratuit (serveur Node `server.js`, page `public/`, lanceur Windows C# `installer/Launcher.cs`, alias Jarvis.exe).
L'architecture, les fichiers et l'emplacement des données sont décrits dans [CONTRIBUTING.md](CONTRIBUTING.md) : lis-le plutôt que de redécouvrir le code.

## Comment je travaille

- J'écris en français, souvent en peu de mots. Réponds en français, en allant droit au but.
- Pour un problème, je veux d'abord **comprendre la cause** (preuves : journal, fichiers de données, mesures), puis la liste des corrections. Pas de code avant que j'aie validé.
- Les études et comparatifs vont dans une **discussion GitHub** (catégorie Ideas), liée depuis l'issue, jamais dans un fichier `docs/`.
- Les constats deviennent des **issues GitHub** (`bug` / `enhancement`, avec fichiers:lignes et des cases à cocher), puis je dis « orchestre » : tu découpes le travail en sessions parallèles qui ne touchent **pas les mêmes fichiers**, une PR par groupe d'issues.
- Une fois que j'ai demandé une release, tu enchaînes sans me redemander : fusion vers `dev`, puis `dev` → `main`, puis tag.
- Sur `main`, ma copie de travail contient souvent des fichiers modifiés que je n'ai pas encore commités (ex. `README.fr.md`) : n'y touche pas, travaille dans un worktree.

## Branches et release

1. PR de fonctionnalité → `dev` (jamais directement vers `main`). Description selon `.github/pull_request_template.md`, avec `Closes #n`.
2. Release : branche `claude/release-X.Y.Z` depuis `dev`, version changée dans **4 fichiers** : `package.json`, `server.js` (`const VERSION`), `installer/Launcher.cs` et `installer/Setup.cs` (`AssemblyVersion("X.Y.Z.0")`, `Version = "X.Y.Z"`). PR → `dev`.
3. PR `dev` → `main` intitulée « Release X.Y.Z : … », qui liste les PR incluses.
4. Tag annoté `vX.Y.Z` sur le commit de fusion dans `main`, puis push du tag : `release.yml` construit et publie les installateurs (~6 min ; la signature SignPath peut attendre mon approbation).
- Pour les releases suivantes, lancer **Actions → Release dev to main** et saisir `release` en confirmation. Le workflow incrémente par défaut le numéro mineur, ouvre et vérifie les PR de version et de release, fusionne, tague, puis attend la publication.
- Depuis le CLI : `gh workflow run release-dev.yml --ref main -f confirm=release`. Pour choisir la version : ajouter `-f release_version=2.3.4` (le préfixe `v` est accepté).
- Patch = corrections seules, mineure = nouveautés.
- En CI, un job `macos` « annulé » est souvent un doublon (push + pull_request) : vérifie l'autre exécution avant de croire à un échec.
- Une release ne demande qu'une machine macOS (#487) : la CI de `dev` juste avant la fusion dans `main`. `release.yml` publie le `.dmg` construit et testé là (`.github/scripts/reuse-dmg.js`, même arbre git), sinon il le construit lui-même. Les jobs `macos` « skipped » sur la branche de version et la PR `dev` → `main` sont normaux.
- Pénurie de machines macOS (job `macos` annulé après 15 min, sans runner ni étape) : « Release dev to main » l'ignore pour les CI de test, avec un avertissement (`.github/scripts/ci-verdict.js`). La release publie Windows et Linux sans attendre macOS : sans `.dmg` de la CI, elle porte d'abord le `.dmg` de la version d'avant, puis `publish-macos` le remplace (`.github/scripts/publish-release.sh`). Si la machine a manqué, rouvrir le run « Release » et cliquer **Re-run failed jobs**, sans relancer « Release dev to main ».

## Vérifier

- `npm run check` (syntaxe de tous les JS + `VERSION` de `server.js` = `package.json`)
- `for t in test/*.js; do node $t; done` (tests node simples, sans framework)
- `npm run build:installer` dès que `installer/*.cs` change (compile Jarvis.exe ; une modif C# n'arrive chez l'utilisateur qu'avec un nouvel installeur)
- Dis clairement ce qui n'a pas été essayé dans l'app réelle (ex. une vraie réunion).

## Diagnostiquer chez moi

L'app installée tourne depuis `%LOCALAPPDATA%\Programs\Jarvis` ; ses données sont dans `%APPDATA%\Jarvis` :
`jarvis.log` (journal de Jarvis.exe), `actions.log` (actions sur l'ordinateur, `local-tools.js`), `activite.log` (fenêtre Activité de l'accueil, `activity.js` : une ligne JSON par action de Jarvis ou d'un agent, sans contenu ni clé, 90 jours), `agents.log` (agents, `agents.js` : une ligne par création, modification, appel et limite, sans le contenu), `transcription.log` (serveur : chaque morceau de réunion mis en file, appel, retour avec durée `ms`, moteur et nombre de segments, ou échec avec code ; `switch` quand la chaîne quitte un modèle (code HTTP, raison), `paused`/`resumed`, `fix-done`/`fix-failed` pour la correction IA de fin de réunion), `consommation-ia.json` (requêtes et jetons envoyés à chaque IA, par modèle et par jour ; secondes d'audio par jour et par heure ; reste annoncé par le service jusqu'à sa remise à zéro, `usage-counter.js`), `profil-source.json` (cache du profil externe, `profile-source.js`), `reglages.json` (les clés `chain` et `transcriptionChain` gardent les listes de modèles choisies, migrées par `chain.js` ; `codeHarnesses`, `codeFolders`, `codeSessions` = harnais, dossiers connus et fiches de session de l'App Code, `app-code.js` ; la discussion reste chez le harnais, relue par `code-sessions.js` ; `harnais` = dossier commun des harnais, `harnais-store.js` ; `prompts.cleanMeeting` = correction IA des transcriptions), `fichiers-annulation.json` (journal d'annulation de `local-files.js`), `reunions/<id>/reunion.json` (`chunks` avec `micPeak`/`sysPeak`/`transcribed`/`transcribedAt`/`transcribeMs`/`overlap` (secondes déjà dans le morceau précédent), `transcript`, et `transcriptRaw` = la transcription avant la correction IA), `harnais-backups/` (archives datées faites avant chaque migration de harnais ou retour en arrière : rien n'est jamais supprimé ; au démarrage, `harnais.repair()` remet le lien de Claude Code et reprend dans `~/.claude.json` ce qu'un ancien Jarvis avait écrit dans le dossier déplacé, #518), `harnais-dossier.txt` (dossier des harnais choisi à l'installation ; `JARVIS_HARNAIS_DIR` le remplace, lu au premier lancement seulement).
Commence par là. Ne montre jamais le contenu de `MES_CLES.txt` (masque les valeurs).
Gemini (fournisseur par défaut) est parfois surchargé (503) : mesure avant d'accuser le code.

## Conventions qui reviennent

- Textes affichés et messages d'erreur en **français** ; chaque nouvelle chaîne visible va dans `public/i18n.js` (anglais, et motifs regex pour les phrases variables) **et** dans les 10 fichiers `public/i18n-*.js`. `test/i18n-complete.js` échoue s'il en manque une dans une langue (ou si un fichier est vide). En résolvant un conflit sur ces fichiers (deux PR qui ajoutent chacune un bloc à la fin), garder les deux blocs, chacun fermé par `});`, puis `node --check` et ce test.
- Commentaires du code en anglais, courts, qui expliquent le pourquoi.
- Scripts de `public/` : jamais de bloc nu `{ ... }` au niveau global (ses `function` fuient sur `window` en mode non strict et écrasent celles d'un autre script, #249) ; envelopper dans `(() => { ... })();`. `test/page-globals.js` le vérifie.
- Pas de dépendance npm : Node seul, `fetch` natif (seule exception : xterm.js, copié dans `public/`, #549). Tout appel réseau a un délai limite (`AbortSignal.timeout`).
- Contrôle de l'ordinateur : un bouton qui envoie, supprime, paie… doit être reconnu par `gesture-risk.js` dans les 12 langues ; au doute, ajouter le mot. C# de `installer/` compilé par csc v4 (C# 5 : ni `?.`, ni `$""`, ni `out var`), seulement sous Windows (CI).
- Nouveau fichier de données dans `%APPDATA%\Jarvis` : l'ajouter à une des listes de `backup.js` (`SECRET_FILES` s'il peut contenir une clé ou un accès), sinon il manque dans la sauvegarde (#512). L'état d'avant chaque restauration est dans `sauvegardes/` (3 derniers, clés comprises).
- Nouveau fichier `.js` (serveur à la racine **ou** page dans `public/`) : l'ajouter à la liste de `installer/Setup.cs` **et** à celle de `installer/build-installer.ps1` (CRLF), sinon il manque dans l'installeur Windows. La CI (étape « Every interface file ships in the installer ») le vérifie pour `public/` et les `.js` de la racine ; c'est l'oubli le plus fréquent des PR.
- Fichiers souvent touchés en même temps, à donner à une seule session : `transcribe.js` + `meetings.js` + `public/notes.js` (réunions) ; `server.js` + `stt.js` (appels Gemini) ; `app-code.js` + `code-sessions.js` + `code-terminal.js` + `installer/Pty.cs` + `harnais-store.js` + `public/code.js` + `public/harnais-ui.js` (App Code et harnais) ; `public/assistant-ui.js` + `public/proposal-card.js` + `public/app.js` (Assistant = Dialogue réduit, cartes de confirmation communes).
- `CLAUDE_CONFIG_DIR` (comme `OPENCODE_CONFIG_DIR` et `VIBE_HOME`) désigne le dossier lui-même, qui contient alors `.claude.json` ; sans elle, c'est `~/.claude` et `~/.claude.json` à côté. Jarvis ne la pose pas quand le lien de `~/.claude` est en place (#518).
- Les tests tournent sur un runner **Windows** en CI : pas de chemin Linux en dur (`/home/...` découpé sur `:`), pas de nom de fichier dont seule la casse diffère.
