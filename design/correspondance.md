# Correspondance maquettes Penpot ↔ code

Fichier Penpot : **Nemos — Maquettes** (projet « Nemos » sur design.penpot.app,
file-id `7d5e2cb5-c062-80eb-8009-0c74c5328daa`).

Ce document relie chaque élément des maquettes à l'endroit du code qui le produit.
Quand une maquette change, il dit quoi modifier dans le code.

> **Dans le code**, les tokens sont un bloc `:root` en tête de `public/style.css`
> (entre « Tokens » et « Fin des tokens »). Ils ne sont pas dans un fichier à part,
> car l'installateur Windows liste un par un les fichiers de `public/`.
> Un primitif Penpot `couleur.violet.500` devient `--couleur-violet-500`, un sémantique
> `texte.principal` devient `--texte-principal`. Les sémantiques pointent vers les
> primitifs avec `var()`, comme dans Penpot.
>
> Ce qui est déjà branché : toutes les couleurs égales à un token, les espacements
> (`padding`, `margin`, `gap`) et les arrondis de l'échelle. Les anciennes variables
> (`--ink`, `--accent`, `--line`…) restent et pointent vers les tokens.
> Ce qui reste en dur : les couleurs proches de la palette sans y être exactement
> (par exemple `#4b2fc9`), les
> espacements hors échelle (10px, 14px…). `test/style-tokens.js` liste ces couleurs
> et échoue si une nouvelle couleur brute apparaît.
>
> La colonne « CSS actuel » dit où la valeur était avant la tokenisation. La
> colonne « Variable CSS proposée » est la variable qui porte le token.
>
> Le texte n'a que six tailles : `--taille-12`, `-14` (aides), `-16`, `-18`, `-24`, `-34` (#554).
> Les couleurs de texte donnent au moins 4,5:1 sur leur fond.
>
> **Quand un token change dans Penpot**, on change sa ligne dans le bloc de tokens
> de `style.css`. Toutes les règles qui l'utilisent suivent.

## 1. Tokens

Il y a deux niveaux de tokens dans Penpot (onglet « Tokens ») :

- **Primitifs** : la palette brute (`couleur.violet.500`, `espace.16`, `taille.14`…).
  Les maquettes ne s'en servent jamais directement.
- **Semantiques** : le rôle de chaque valeur (`texte.principal`, `fond.surface`…).
  Toutes les maquettes utilisent uniquement ces tokens-là.

Règle de nommage : pas d'accents (Penpot les refuse), des points pour les groupes.
La variable CSS proposée remplace les points par des tirets.

### 1.1 Couleurs

| Token sémantique | Primitif | Valeur | CSS actuel | Variable CSS proposée |
|---|---|---|---|---|
| `fond.page` | gris.50 | #FDFCFF | `body` (fond) | `--fond-page` |
| `fond.surface` | gris.0 | #FFFFFF | `#fff` (cartes, modales, boutons) | `--fond-surface` |
| `fond.surface-douce` | violet.50 | #FAF8FF | `--bg1`, `#faf8ff`, `#fbfaff` (tiroirs, champs, menu Réglages) | `--fond-surface-douce` |
| `fond.lavande` | violet.100 | #F3EFFF | `--lav` | `--fond-lavande` |
| `fond.accent-doux` | violet.150 | #EFE8FF | `--soft`, `#f1edfc` | `--fond-accent-doux` |
| `fond.neutre` | gris.100 | #F4F2F8 | `--lav-2` | `--fond-neutre` |
| `fond.bulle-utilisateur` | violet.100 | #F3EFFF | `.msg.user` | `--fond-bulle-utilisateur` |
| `fond.bulle-nemos` | gris.100 | #F4F2F8 | `.msg.nemos` | `--fond-bulle-nemos` |
| `fond.champ-creux` | gris.100 | #F4F2F8 | champ de recherche | `--fond-champ-creux` |
| `fond.creux` | encre-voile | rgba(40,30,80,.06) | fonds en creux | `--fond-creux` |
| `fond.voile-modale` | encre-voile-25 | rgba(42,33,64,.25) | `.modal` (voile derrière les modales) | `--fond-voile-modale` |
| `fond.navigation` | violet.50 | #FAF8FF | `.set-nav` | `--fond-navigation` |
| `texte.principal` | gris.900 | #1F1835 | `--ink` | `--texte-principal` |
| `texte.secondaire` | gris.600 | #6B6585 | `--muted` | `--texte-secondaire` |
| `texte.discret` | gris.600 | #6B6585 | textes d'aide, placeholders | `--texte-discret` |
| `texte.attenue` | gris.600 | #6B6585 | `#6b6585`, `#5d5775` | `--texte-attenue` |
| `texte.desactive` | gris.300 | #C9C1D9 | états désactivés | `--texte-desactive` |
| `texte.accent` | violet.600 | #6C3FE8 | `#6c3fe8` (liens, boutons secondaires) | `--texte-accent` |
| `texte.accent-vif` | violet.500 | #7C4DFF | `--accent` en texte | `--texte-accent-vif` |
| `texte.accent-fort` | violet.700 | #5A2FD6 | `--deep` (titres de tiroir et de modale) | `--texte-accent-fort` |
| `texte.accent-sombre` | violet.900 | #3A2A72 | `#3a2a72` (éléments actifs) | `--texte-accent-sombre` |
| `texte.bulle-utilisateur` | violet.900 | #3A2A72 | `.msg.user` | `--texte-bulle-utilisateur` |
| `texte.sur-accent` | gris.0 | #FFFFFF | texte sur dégradé | `--texte-sur-accent` |
| `icone.defaut` | gris.900 | #1F1835 | icônes | `--icone-defaut` |
| `icone.attenue` | gris.600 | #6B6585 | icônes secondaires | `--icone-attenue` |
| `icone.discret` | gris.500 | #8B84A0 | `#9a92b6` (menu Réglages) | `--icone-discret` |
| `icone.accent` | violet.500 | #7C4DFF | icônes actives | `--icone-accent` |
| `icone.accent-fort` | violet.600 | #6C3FE8 | | `--icone-accent-fort` |
| `icone.sur-accent` | gris.0 | #FFFFFF | icône du bouton Envoyer | `--icone-sur-accent` |
| `bordure.discrete` | gris.200 | #ECE8F4 | `--line` | `--bordure-discrete` |
| `bordure.accent` | violet.200 | #E2D9FB | | `--bordure-accent` |
| `bordure.accent-forte` | violet.300 | #CDBDF9 | `#b9a6f5` (durée choisie) | `--bordure-accent-forte` |
| `bordure.focus` | violet.500 | #7C4DFF | `--accent` en bordure (survol, focus) | `--bordure-focus` |
| `action.principale` | violet.500 | #7C4DFF | `--accent` | `--action-principale` |
| `action.principale-survol` | violet.600 | #6C3FE8 | | `--action-principale-survol` |
| `action.secondaire` | orange.500 | #FF9240 | `--accent-2` | `--action-secondaire` |
| `anneau.focus` | violet.500-voile | rgba(124,77,255,.14) | anneau de focus | `--anneau-focus` |
| `etat.danger` / `-fond` / `-vif` | rouge.700 / 50 / 500 | #B93549… | `--danger` | `--etat-danger…` |
| `etat.succes` / `-fond` / `-vif` | vert.800 / 50 / 500 | #17734B… | `#1d8a5a`, `#2fb36d` | `--etat-succes…` |
| `etat.avertissement` / `-fond` | ambre.900 / 50 | | `--amber` | `--etat-avertissement…` |
| `etat.erreur-texte` / `-fond` / `-bordure` | orange.800 / 50 / 200 | | bulle d'erreur | `--etat-erreur…` |
| `etat.memo-texte` / `-fond` / `-bordure` | orange.700 / 50 / 200 | | bulle mémo | `--etat-memo…` |
| `etat.info` / `-fond` | bleu.700 / 50 | | | `--etat-info…` |
| `etat.reflexion` | orange.700 | #B0541C | statut « je réfléchis » | `--etat-reflexion` |
| `etat.en-cours` | orange.400 | #FF8A5C | `--coral` | `--etat-en-cours` |
| `etat.surlignage` | ambre.300 | #FDE68A | `.tseg-text mark` | `--etat-surlignage` |
| `degrade.debut` → `degrade.fin` | violet.500, magenta.500, rose.500, orange.500 | | `--grad` | `--degrade` |
| `degrade.texte` (à créer dans Penpot) | violet.500, magenta.600, rose.700, orange.650 | | fond des boutons à texte blanc, 4,5:1 partout (#554) | `--degrade-texte` |

Le dégradé (`--grad`) ne peut pas être un token Penpot : les quatre couleurs le sont,
mais le dégradé lui-même est posé à la main sur les boutons principaux.

### 1.2 Espacements, arrondis, traits

| Token sémantique | Valeur | Usage (CSS actuel) |
|---|---|---|
| `espace.micro` | 2 | entre titre et méta d'une ligne |
| `espace.icone` | 6 | entre icône et libellé |
| `espace.liste` | 8 | entre lignes d'une liste |
| `espace.groupe` | 12 | entre éléments d'un groupe |
| `espace.bloc` | 16 | entre blocs |
| `espace.section` | 24 | entre sections |
| `espace.page` / `espace.tiroir` | 16 | marge intérieure de la page, des tiroirs (`.drawer` padding 16px) |
| `espace.modale` | 24 | marge intérieure des modales (`.modal-box` 20px 24px) |
| `espace.carte-v` / `-h` | 8 / 12 | `.sess`, `.agenda-item` (10px 12px) |
| `espace.bouton-v` / `-h` | 8 / 16 | `.btn-ghost` |
| `espace.bouton-principal-v` / `-h` | 12 / 20 | `.btn-primary` |
| `espace.champ-v` / `-h` | 12 / 16 | champs de saisie |
| `espace.bulle-v` / `-h` | 12 / 20 | `.msg` (12px 18px) |
| `espace.chip-v` / `-h` | 6 / 12 | `.chip` |
| `espace.ligne-v` / `-h` | 16 / 24 | `.home-row` |
| `espace.navigation-v` / `-h` | 8 / 12 | `.set-nav button` (9px 12px) |
| `arrondi.mini` / `arrondi.touche` | 4 | `kbd` |
| `arrondi.petit` / `arrondi.champ-creux` / `arrondi.navigation` | 8 | petits champs, menu Réglages |
| `arrondi.carte` / `arrondi.menu` | 12 | `.sess`, `.agenda-item`, menus |
| `arrondi.bulle` / `arrondi.liste` / `arrondi.modale` | 20 | `.msg`, `.list-card`, `.modal-box` (18px) |
| `arrondi.bouton` / `arrondi.champ` / `arrondi.chip` | pilule (999) | boutons, champs, chips |
| `trait.1` / `2` / `3` | 1 / 2 / 3 | bordures |
| `trait.icone-16` / `-18` / `-20` | épaisseur du trait des icônes selon leur taille |

### 1.3 Ombres

| Token | Usage |
|---|---|
| `ombre.xs` → `ombre.xl` | de la plus légère (boutons) à la plus forte (modales, `0 30px 80px`) |
| `ombre.tiroir` | `.drawer` (`10px 0 40px`) |
| `ombre.accent` | bouton principal, bouton Envoyer |
| `ombre.anneau-focus` | anneau de focus, événement en cours (`.agenda-item.now`) |

### 1.4 Typographie

Police : **Inter** dans Penpot (`police.texte`), à la place de Segoe UI utilisée par
l'application Windows (Segoe UI n'existe pas dans Penpot). Mono : JetBrains Mono.

| Token | Taille / graisse | Usage |
|---|---|---|
| `typo.display` | 34 regular | grands titres |
| `typo.titre-page` / `typo.titre-note` | 34 semi-gras | titre des pages Notes, titre d'une note |
| `typo.titre-l` / `-m` / `-s` | 24 / 22 / 18 semi-gras | titres de section |
| `typo.titre-modale` | 24 regular, espacé | `.modal-box h2` |
| `typo.titre-tiroir` | 18 regular, espacé | `.drawer-head h2` |
| `typo.titre-champ` | 14 semi-gras | `.field-label`, `.f-label` |
| `typo.corps` / `typo.corps-fort` | 16 | texte courant |
| `typo.lecture` / `typo.lecture-titre` | 16 | synthèse d'une note |
| `typo.ui` | 15 | boutons, champs, bulles |
| `typo.ui-compact` / `typo.ui-fort` | 14 | boutons secondaires, menus |
| `typo.petit` / `typo.petit-fort` | 13 | méta, heures |
| `typo.legende` | 12 | légendes |
| `typo.etiquette` | 12 semi-gras, majuscules | titres de liste (`.day`) |
| `typo.touche` | 12 | `kbd` |
| `typo.marque` | 16, très espacé, majuscules | logo NEMOS |
| `typo.ligne-titre` | 16 medium | titre d'une ligne de liste |
| `typo.heure` | 16 semi-gras | heures (transcription) |
| `typo.transcription` | 15 | texte de la transcription |

## 2. Composants

| Composant Penpot | Variantes | Classe CSS | Fichier qui le produit |
|---|---|---|---|
| Icône 16 / 18 / 20 / … | 33 icônes par taille | `<svg>` en ligne | `public/index.html`, `public/app.js` |
| Bouton / Icône rond | Défaut, Survol, Désactivé | `.icon-btn` | `public/index.html` |
| Bouton / Icône carré | | `.icon-btn` (carré) | `public/index.html` |
| Bouton / Icône de barre | | boutons de la barre de saisie | `public/index.html` |
| Bouton / Envoyer | | `#send` | `public/index.html` |
| Bouton / Micro | | `#mic` | `public/index.html` |
| Bouton / Pilule | Défaut, Survol, Principal, Danger | `.pill-btn` | `public/index.html`, `public/tools-ui.js`, `public/templates-ui.js` |
| Bouton / Pilule secondaire | Défaut, Survol, Désactivé | `.btn-ghost.small` | `public/notes.js` |
| Bouton / Principal | Défaut, Survol | `.btn-primary`, `.pill-btn.primary` | `public/index.html`, `public/notes.js` |
| Bouton / Secondaire | Défaut, Survol | `.btn-ghost` | `public/app.js` (bouton « Préparer ») |
| Bouton / Lien | Défaut, Survol | `.link-btn` | `public/index.html` (« Actualiser ») |
| Onglet / Vue | | `.view-switch button` | `public/index.html` |
| Onglet / Affichage | | `.tseg` (bascule d'affichage) | `public/notes.js` |
| Navigation / Sélecteur de vue | Vue : Réunions, Dialogue, Accueil | `.view-switch` | `public/index.html` |
| Navigation / Bascule d'affichage | | bascule Notes améliorées / Transcription | `public/notes.js` |
| Navigation / Barre du haut | Vue : Réunions, Dialogue, Accueil | `.topbar` ; Accueil (`#home-btn`) et Historique à gauche ; Réduire (Dialogue) et réglages à droite ; « + Nouvelle session » et la dernière question sous le sélecteur (`.brand`) ; « Mises à jour » (`#update-chip`), masquée par défaut. Fenêtre étroite : la pastille passe à gauche de ☰, puis se réduit au rond (`placeUpdateChip`, classes `chip-left` / `chip-dot`) | `public/index.html`, `public/app.js` |
| Contenu / Chip | | `.chip` | `public/app.js`, `public/notes.js` |
| Contenu / Touche | | `kbd` | `public/index.html` |
| Contenu / Raccourcis | | aide aux raccourcis sous la barre | `public/index.html` |
| Contenu / Durée | Défaut, Actif | `.f-durations button` | `public/index.html`, `public/focus-ui.js` |
| Contenu / Pastille | Succès, Erreur | coche verte des Réglages IA | `public/ai-setup.js` |
| Synthèse / Titre de section | | `.summary-body h2` | `public/notes.js` |
| Synthèse / Paragraphe | Source : Mes notes, Ajouté | paragraphes de synthèse | `public/notes.js` |
| Note / Carte synthèse | | `.summary-card` | `public/notes.js` |
| Note / En-tête | | en-tête de `.note-view` | `public/index.html`, `public/notes.js` |
| Saisie / Menu transcription | Défaut, Survol, Ouvert | menu « Transcription » | `public/notes.js` |
| Saisie / Barre de question | | barre « Pose une question sur cette réunion » (`#note-ask`), avec le choix de l'agent | `public/notes.js` |
| Saisie / Barre de dialogue | | `.composer` (micro, trombone, photo, écran, réglages, envoyer) | `public/index.html`, `public/app.js` |
| Contenu / Choix d'agent | | `.agent-picker` (`#agent-picker-bar`) | `public/agent-picker.js` |
| Réglages / App | | `#apps-list .tool-item` | `public/app-settings.js` |
| Réglages / Skill | | liste des skills des réglages | `public/casquettes-ui.js` (`refreshCasquettes`) |
| Orbe / Commandes | | `.orb-tool` (aide, `#mute-btn`) | `public/index.html` |
| Saisie / Recherche | | recherche dans la transcription | `public/notes.js` |
| Champ / Zone de texte | Défaut, Focus | `.modal-box textarea` | `public/index.html` |
| Champ / Texte | Pilule, Compact | `input[type=text]` | `public/index.html`, `public/ai-setup.js` |
| Champ / Liste déroulante | Défaut, Ouvert | `.rich-select-label` | `public/rich-select.js` |
| Orbe / Miniature, Avatar, Grande | | `.orb`, sphère animée | `public/sphere.js`, `public/app.js` |
| Message / Bulle | Type : Utilisateur, Nemos, Système, Erreur, Mémo | `.msg` | `public/app.js` |
| Liste / Ligne | Maintenant, À venir, En cours, Note | `.home-row` | `public/notes.js` |
| Liste / Séparateur | | séparateur de `.list-card` | `public/notes.js` |
| Liste / Titre de section | | `.day` | `public/app.js`, `public/notes.js` |
| Transcription / Segment | Locuteur : Moi, Autre | `.tseg` | `public/notes.js` |
| Agenda / Événement | Défaut, En cours, Passé | `.agenda-item` (`.now`, `.past`) | `public/app.js` |
| Historique / Session | Défaut, Actuelle | `.sess` (`.current`) | `public/app.js` |
| Tiroir / En-tête | Type : Agenda, Historique | `.drawer-head` | `public/index.html` |
| Modale / En-tête | | `.modal-box h2` + `.modal-x` | `public/index.html` |
| Réglages / Entrée | Défaut, Survol, Actif | `.set-nav button` (`.on`) | `public/index.html`, `public/app.js` |
| Contenu / Étapes | Étape : 1, 2, 3, 4 | `.wel-dots` | `public/index.html`, `public/welcome.js` |
| Contenu / Mises à jour | Défaut, Survol | `.update-chip` | `public/index.html`, `public/app.js` |
| Focus / Session | | `#focus-history` (liste « Mes sessions » de la modale Focus) | `public/index.html`, `public/focus-ui.js` |
| Réglages IA / Logos | Gemini, OpenAI, Claude, Mistral, Groq, OpenRouter, Ollama, Autre, Ce PC, Chrome | `.ai-logo` (`<img>` de `/logos/*.svg`) | `public/logos/` (Lobe Icons, voir `CREDITS.md`), `logoUrl` dans `public/ai-setup.js` |
| Réglages IA / IA ajoutée | Clé enregistrée, Clé refusée, Reconnu sur ce PC, Retirer → Confirmer | `.ai-card` | `public/chain-ui.js` |
| Réglages IA / Option d'IA | Défaut, Survol, Focus | `.ai-option` dans `.ai-menu` (`role=menu`) | `AIS` dans `public/ai-setup.js`, `public/chain-ui.js` |
| Réglages IA / Modèle rangé | Disponible, En pause, Clé refusée, Modèle introuvable, Clé manquante, Dernier recours ; En glissement | `.ai-row` (`.ai-handle`, `.ai-state.ok/.wait/.bad/.last`, `.ai-row-del`) | `public/chain-ui.js` |
| Réglages IA / Où vont tes données | | `.ai-summary` (`.ai-recap`, `.ai-tag`) | `renderRecap` dans `public/ai-setup.js` |
| Réglages / Outil | Défaut, En attente | `.tool-item` | `public/tools-ui.js` |
| Contenu / Étiquette | Couleur : Orange, Vert, Bleu, Lavande | étiquettes « En cours », « Traitée chez Google » des lignes | `public/notes.js` |
| Contenu / Chip statut | | chip « Traitée chez Google » de l'en-tête de note | `public/notes.js` |
| Panneau / En-tête | | `.side-head` (`.side-settings`, `.side-close`) | `public/index.html` |
| Panneau / Jauge | Type : Avec détail, Simple | `.side-gauge` (`.gauge-bar`, `.gauge-fill`) | `public/index.html`, `public/app.js` |

## 3. Écrans

Page « 03 · Écrans », à jour de la version 1.51.0. Il y a deux sortes de planches :

- les **écrans** (1280 de large), seuls visibles en mode Visualisation ;
- les **superpositions** (panneaux, menus, modales), dessinées une seule fois et ouvertes
  par-dessus n'importe quel écran par le prototype.

Les noms, réunions et clients affichés sont fictifs.

### 3.1 Écrans

| Écran Penpot | Vue dans l'application | Où dans le code |
|---|---|---|
| Accueil (retiré) | agents dans la barre de gauche, Apps et Skills dans les réglages | `public/left-panel.js`, `public/app-settings.js`, `public/casquettes-ui.js` |
| Dialogue / Vide | vue Dialogue au démarrage | `<main class="stage">`, `public/app.js` |
| Dialogue / Conversation | vue Dialogue avec messages | `<main class="stage">`, `public/app.js` |
| Assistant / Réduit | la fenêtre Nemos réduite en bas à droite ; elle remplace la grande fenêtre (Agrandir / Réduire) | `public/assistant.html`, `public/assistant-ui.js`, `installer/Assistant.cs` |
| Réunions / Liste | vue Réunions, à venir et passées | `#notes-home`, `public/notes.js` |
| Réunion / Notes améliorées | une réunion, onglet Améliorées | `#note-view`, `public/notes.js` |
| Réunion / Mes notes | une réunion, onglet Mes notes | `#note-view`, `public/notes.js` |
| Code / Nouvelle session | **proposition** : premier message, choix du dossier, du harnais, de l'agent et du modèle | à développer ; aujourd'hui `#code`, `public/code.js`, `app-code.js` |
| Code / Session | **proposition** : discussion avec le harnais, sessions groupées par dossier à gauche | à développer ; aujourd'hui `#code`, `public/code.js`, `app-code.js` |

### 3.2 Superpositions

| Planche Penpot | Dans l'application | Où dans le code |
|---|---|---|
| Panneau / Historique | tiroir Historique, glisse depuis la gauche | `#drawer`, `public/app.js` |
| Panneau / Mon ordinateur | panneau latéral ; en fenêtre large l'application pousse le contenu, le prototype le recouvre | `#side-panel`, `setSidePanel` dans `public/app.js` |
| Panneau / Mon ordinateur · Retour | le même, formulaire « Un problème, une envie ? » ouvert | `#feedback-form` |
| Panneau / Transcription | transcription au-dessus de la barre de question | `#tr-q`, `#tr-copy`, `#tr-close`, `public/notes.js` |
| Panneau / Réponse de Nemos | réponse à une question sur la réunion | `#note-ask`, `public/notes.js` |
| Menu / Copier | bouton Copier d'une réunion | `#copy-pop`, `public/notes.js` |
| Menu / Envoyer vers | bouton Envoyer d'une réunion | `public/notes.js` |
| Modale / Focus | Mode focus | `#focus`, `public/focus-ui.js` |
| Modale / Dictionnaire | mots à reconnaître et raccourcis texte | `#dictionary` |
| Modale / Bienvenue | premier lancement, étape 1 | `#welcome`, `public/welcome.js` |
| Modale / Réglages IA · Réunion, Dialogue, Focus, Assistant, Dictée | Réglages > Apps, « Régler » | `#app-settings`, `openAppSettings` dans `public/app-settings.js` |
| Modale / Réglages IA · Code | crayon de la carte Code | `#code-settings`, `openCodeSettings` |
| Modale / Réglages · Profil et mémoire, Général | modale Réglages | `#setup`, `section[data-sec="profil"]`, `section[data-sec="general"]` |
| Modale / Réglages · IA · Parcours, Ajouter une IA, Dictée, Transcription de réunion | modale Réglages, section IA | `#set-ai`, `public/chain-ui.js` |
| Modale / Réglages · Connecteurs et outils | modale Réglages, section Connecteurs et outils | `section[data-sec="connecteurs"]`, `public/connectors.js`, `public/tools-ui.js` |
| Modale / Réglages · Voix | modale Réglages, section Voix | `section[data-sec="voix"]`, `public/shortcuts-ui.js` |
| Modale / Réglages · Mode focus, Agenda | modale Réglages, sections du même nom | `section[data-sec="focus"]`, `section[data-sec="agenda"]` |
| Modale / Réglages · Dossier des harnais | modale Réglages, section Dossier des harnais | `section[data-sec="harnais"]`, `public/harnais-ui.js` |
| Modale / Réglages · Contrôle de l'ordinateur | modale Réglages, section Contrôle de l'ordinateur | `section[data-sec="pc"]`, `public/actions.js` |
| Modale / Réglages · Modèles de synthèse | modale Réglages, section Modèles de synthèse | `section[data-sec="syntheses"]`, `public/templates-ui.js` |
| Modale / Agent · Nemos | crayon d'une carte Agent de l'Accueil | `#agents-form`, `public/agents-ui.js` |
| Menu / Code · Dossier, Harnais, Agent, Modèle | **proposition** : menus de l'écran Code | à développer |
| Modale / Choisir un dossier (Windows) | **proposition** : fenêtre de Windows, ouverte par « Choisir un autre dossier… » | à développer ; sélecteur existant : `POST /api/actions/pick-folder` |

Les planches marquées « proposition » montrent l'app Code voulue, pas celle de la 1.51.0 :
l'application n'enregistre pas encore de sessions et ouvre le harnais dans un terminal.

### 3.3 Prototype

Flux unique « Nemos 1.51 », qui part de l'Accueil. Pour ajouter une superposition :

- mettre la fenêtre dans une planche transparente, contenu rogné, avec 48 px de marge pour
  l'ombre (sinon elle se décale dès que l'aperçu n'est pas à 100 %) ;
- pour une modale, intégrer la marge du haut à cette planche et l'ouvrir en « haut centré » ;
- une position manuelle se compte depuis la planche du bouton cliqué, pas depuis l'écran ;
- donner au bouton de fermeture la superposition comme destination.

L'aperçu ne fait pas défiler une superposition : le bas d'une modale plus haute que l'écran est coupé.

L'application n'a pas de routes : chaque « écran » est une vue ou un panneau
affiché par JavaScript dans la même page (`public/index.html`).
