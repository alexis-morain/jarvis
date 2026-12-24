# CLAUDE.md

Nemos Desktop : assistant IA personnel et gratuit, sur l'ordinateur (hôte desktop Tauri `rust/crates/nemos-tauri`, serveur Rust `rust/`, page `public/`). Plus de Node ni de C# depuis #608. S'appelait Nemos jusqu'à la 1.63 : les noms techniques gardés exprès (crates, `NEMOS_*`, `X-Nemos`, identifiant `nemos`, dossier de données) sont listés dans CONTRIBUTING.md, ne les renomme pas sans migration.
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
2. Release : version changée dans **3 fichiers** (`package.json`, `rust/Cargo.toml` (`[workspace.package]`) et `rust/crates/nemos-tauri/tauri.conf.json`), par un commit direct sur `dev` : le workflow ci-dessous s'en charge.
3. PR `dev` → `main` intitulée « Release X.Y.Z : … », qui liste les PR incluses.
4. Tag annoté `vX.Y.Z` sur le commit de fusion dans `main`, puis push du tag : `release.yml` construit et publie les installateurs (~6 min ; la signature SignPath peut attendre mon approbation).
- Pour les releases suivantes, lancer **Actions → Release dev to main** et saisir `release` en confirmation. Le workflow incrémente par défaut le numéro mineur, écrit la version sur `dev`, attend sa CI, ouvre la PR de release, fusionne, tague, puis attend la publication. La PR part d'une branche `release/X.Y.Z` posée sur le commit testé (#760) : dès que le commit « chore(release) » est sur `dev` et que sa CI a démarré, on peut de nouveau fusionner dans `dev`, ce sera pour la version suivante.
- Depuis le CLI : `gh workflow run release-dev.yml --ref main -f confirm=release`. Pour choisir la version : ajouter `-f release_version=2.3.4` (le préfixe `v` est accepté).
- Patch = corrections seules, mineure = nouveautés.
- En CI, un job `macos` « annulé » est souvent un doublon (push + pull_request) : vérifie l'autre exécution avant de croire à un échec.
- Mac en CI : une machine Intel (`macos-26-intel`, moins demandée que les Mac ARM), seulement pour la release et pour les PR qui touchent au code Mac (`.github/scripts/needs-macos.sh`). Les autres PR et les push sur `dev` : Windows et Linux. À la demande : `gh workflow run ci.yml --ref <branche> -f macos=true`. Une PR ne construit que l'app Intel (`NEMOS_MAC_NATIVE=true`), la release construit l'app universelle ; sa moitié ARM est construite mais pas lancée en CI.
- Une release ne demande qu'une machine macOS (#487) : la CI de `dev` juste avant la fusion dans `main`. `release.yml` publie les installateurs construits et testés là (`.github/scripts/reuse-installers.js`, même arbre git), sinon il les construit lui-même. Une PR vers `main` ne lance pas la CI : `dev` vient de la passer.
- Pénurie de machines macOS (job `macos` annulé après 15 min, sans runner ni étape) : « Release dev to main » l'ignore pour les CI de test, avec un avertissement (`.github/scripts/ci-verdict.js`). La release publie Windows et Linux sans attendre macOS : sans `.dmg` de la CI, elle porte d'abord le `.dmg` de la version d'avant, puis `publish-macos` le remplace (`.github/scripts/publish-release.sh`). Si la machine a manqué, rouvrir le run « Release » et cliquer **Re-run failed jobs**, sans relancer « Release dev to main ».
- Mise à jour en un clic sur Mac (#651) : `publish-release.sh` signe le `.dmg` avec les secrets `NEMOS_UPDATE_KEY` et `NEMOS_UPDATE_KEY_PASSWORD`, et publie `Nemos-Desktop-macOS.dmg.sig`. Sans ce fichier, les Mac ouvrent la page de téléchargement. Ne change pas la clé : sa moitié publique est dans `mac_update.rs`, et les apps déjà installées refuseraient les versions suivantes.

## Vérifier

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --all-targets --locked` (dans `rust/`)
- `cargo build --workspace --locked`, et `cargo build --manifest-path crates/nemos-tauri/Cargo.toml` dès que `rust/crates/nemos-tauri` change (l'hôte n'est pas dans le workspace de l'API)
- `npm run build:installer` (ou `installer/build-app.ps1`) pour produire `dist\Nemos-Desktop-Setup.exe`
- macOS et Linux : `installer/build-app.sh` (sur Mac, il compile d'abord `installer/macos/nemos-audio.swift` avec `build-audio.sh` : micro, son du système, reconnaissance vocale). La CI installe le `.dmg` et le `.deb`, lance l'app et la vérifie avec `installer/smoke-test.sh`
- Dis clairement ce qui n'a pas été essayé dans l'app réelle (ex. une vraie réunion).

## Diagnostiquer chez moi

L'app installée tourne depuis `%LOCALAPPDATA%\Nemos` (`%LOCALAPPDATA%\Nemos Desktop` si elle date d'avant la 1.65) ; ses données sont dans `%APPDATA%\Nemos` :
`nemos.log` (journal de l'hôte), `actions.log` (actions sur l'ordinateur, `local-tools.js`), `activite.log` (fenêtre Activité, Réglages > Données et sauvegarde, `activity.js` : une ligne JSON par action de Nemos ou d'un agent, sans contenu ni clé, 90 jours), `agents.log` (agents, `agents.js` : une ligne par création, modification, appel et limite, sans le contenu), `transcription.log` (serveur : chaque morceau de réunion mis en file, appel, retour avec durée `ms`, moteur et nombre de segments, ou échec avec code ; `switch` quand la chaîne quitte un modèle (code HTTP, raison), `paused`/`resumed`, `fix-done`/`fix-failed` pour la correction IA de fin de réunion), `consommation-ia.json` (requêtes et jetons envoyés à chaque IA, par modèle et par jour ; secondes d'audio par jour et par heure ; reste annoncé par le service jusqu'à sa remise à zéro, `usage-counter.js`), `profil-source.json` (cache du profil externe, `profile-source.js`), `reglages.json` (les clés `chain` et `transcriptionChain` gardent les listes de modèles choisies, migrées par `chain.js` ; `codeHarnesses`, `codeFolders`, `codeSessions` = harnais, dossiers connus et fiches de session de l'App Code, `app-code.js` ; la discussion reste chez le harnais, relue par `code-sessions.js` ; `harnais` = dossier commun des harnais, `harnais-store.js` ; `prompts.cleanMeeting` = correction IA des transcriptions), `fichiers-annulation.json` (journal d'annulation de `local-files.js`), `reunions/<id>/reunion.json` (`chunks` avec `micPeak`/`sysPeak`/`transcribed`/`transcribedAt`/`transcribeMs`/`overlap` (secondes déjà dans le morceau précédent), `transcript`, et `transcriptRaw` = la transcription avant la correction IA), `harnais-backups/` (archives datées faites avant chaque migration de harnais ou retour en arrière : rien n'est jamais supprimé ; au démarrage, `harnais.repair()` remet le lien de Claude Code et reprend dans `~/.claude.json` ce qu'un ancien Nemos avait écrit dans le dossier déplacé, #518), `instructions-anciennes/` (100 dernières versions remplacées ou supprimées depuis la barre Contexte de l'App Code, `code_side.rs`, #567 ; pas dans la sauvegarde), `harnais-dossier.txt` (dossier des harnais choisi à l'installation ; `NEMOS_HARNAIS_DIR` le remplace, lu au premier lancement seulement).
Commence par là. Ne montre jamais le contenu de `MES_CLES.txt` (masque les valeurs).
Gemini (fournisseur par défaut) est parfois surchargé (503) : mesure avant d'accuser le code.

## Conventions qui reviennent

- Textes affichés et messages d'erreur en **français** ; chaque nouvelle chaîne visible va dans `public/i18n.js` (anglais, et motifs regex pour les phrases variables) **et** dans les 10 fichiers `public/i18n-*.js`. `test/i18n-complete.js` échoue s'il en manque une dans une langue (ou si un fichier est vide) : la CI le lance (job « page »). En résolvant un conflit sur ces fichiers (deux PR qui ajoutent chacune un bloc à la fin), garder les deux blocs, chacun fermé par `});`, puis `node --check` et ce test.
- Commentaires du code en anglais, courts, qui expliquent le pourquoi.
- Scripts de `public/` : jamais de bloc nu `{ ... }` au niveau global (ses `function` fuient sur `window` en mode non strict et écrasent celles d'un autre script, #249) ; envelopper dans `(() => { ... })();`. `test/page-globals.js` le vérifie (job « page »).
- Pas de dépendance npm : Rust seul, `reqwest` (feature `multipart` pour les transcriptions). Tout appel réseau a un délai limite.
- Contrôle de l'ordinateur : un bouton qui envoie, supprime, paie… doit être reconnu par `gesture-risk.js` dans les 12 langues ; au doute, ajouter le mot.
- Nouveau fichier de données dans `%APPDATA%\Nemos` : l'ajouter à une des listes de `backup.js` (`SECRET_FILES` s'il peut contenir une clé ou un accès), sinon il manque dans la sauvegarde (#512). L'état d'avant chaque restauration est dans `sauvegardes/` (3 derniers, clés comprises).
- Hôte desktop (`rust/crates/nemos-tauri/src`) : une même API par système, un fichier chacun. `win` = `win.rs` / `mac.rs` / `linux.rs` (+ `unix.rs`, commun aux deux derniers), `keys` = `hook.rs` (Windows) / `grab.rs`, `speech` = `speech.rs` / `speech_mac.rs`. Une fonction ajoutée à l'un va dans les autres ; pas de `cfg(windows)` dans le code commun (`actions.rs`, `caret.rs`, `focus.rs`, `hotkeys.rs`, `screen.rs`, `ui.rs`).
- Nouveau module Rust : l'ajouter à `pub mod` dans `rust/crates/nemos-core/src/lib.rs` (ou au routeur de `nemos-http`). Un nouveau fichier de `public/` est embarqué automatiquement : Tauri empaquette tout `public/` (plus de liste à tenir).
- Fichiers souvent touchés en même temps, à donner à une seule session : `transcribe.rs` + `stt.rs` + `recorder.rs` + `meetings.rs` + `public/notes.js` (réunions) ; `chat.rs` + `dialogue.rs` + `providers.rs` (appels IA) ; `app_code.rs` + `code_sessions.rs` + `code_terminal.rs` + `harnais.rs` + `public/code.js` + `public/harnais-ui.js` (App Code et harnais) ; `public/assistant-ui.js` + `public/proposal-card.js` + `public/app.js` (Assistant = Dialogue réduit, cartes de confirmation communes).
- `CLAUDE_CONFIG_DIR` (comme `OPENCODE_CONFIG_DIR` et `VIBE_HOME`) désigne le dossier lui-même, qui contient alors `.claude.json` ; sans elle, c'est `~/.claude` et `~/.claude.json` à côté. Nemos ne la pose pas quand le lien de `~/.claude` est en place (#518).
- Les tests Rust tournent sur les trois OS en CI (macOS : release et PR qui touchent au code Mac) : pas de chemin Linux en dur, pas de nom de fichier dont seule la casse diffère.
