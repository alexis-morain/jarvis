// "Le saviez-vous ?" banner: one short tip every few hours (at load, or while the page stays open), to discover features little by little.
// Tips are written in French like the rest of the page: i18n.js (and the i18n-<code>.js packs) translate them.
// Not shown during the guided first launch (welcome.js) or a tutorial, and it can be turned off in Settings > General.
(() => {
  // Each tip has a stable id: votes are stored by id, so never reuse an id for another tip.
  const ALL_TIPS = [
    { id: "import-assistants", text: "Tu utilises Hermes Agent ou OpenClaw ? Dans Réglages > Réglages d'app > Code, reprends leurs connexions d'IA, agents, skills et connecteurs." },
    { id: "skills-inspiration", text: "Réglages > Skills > Inspiration propose des skills populaires sur GitHub : lis-les avant de les installer." },
    { id: "full-access", studio: "pc", text: "Fatigué de confirmer ? Dans Réglages > Créateurs et plugins > Contrôle de l'ordinateur, « Accès complet » laisse Nemos agir sans rien demander : à activer en connaissance de cause." },
    { id: "terminal-task", studio: "pc", text: "Demande à Nemos « trouve mes musiques et copie-les dans ce dossier » : il demande l'accès au dossier, puis va jusqu'au bout." },
    { id: "talk-ctrl-space", text: "Maintiens Ctrl + Espace, parle, puis relâche : Nemos te répond. Appuie deux fois sur Espace en tenant Ctrl pour le mode mains libres." },
    { id: "dictate-any-field", text: "Dans n'importe quel champ (Notion, mail, ou Focus et l'Assistant de Nemos), maintiens Ctrl + Windows : ta phrase s'écrit là où est ton curseur." },
    { id: "shared-system-speech", text: "Sur Windows et macOS, Dictée, mains libres et Assistant partagent la reconnaissance vocale du système." },
    { id: "dictate-continuous", text: "Maintiens Ctrl et appuie deux fois sur Windows pour dicter en continu ; un simple Ctrl + Windows l'arrête." },
    { id: "dictation-no-key", text: "Même sans IA branchée, la dictée marche : Nemos écrit ce que tu dis avec la reconnaissance vocale de Chrome." },
    { id: "new-session", text: "Dis « nouvelle session » pour repartir d'une conversation vierge." },
    { id: "interrupt-sphere", text: "Clique sur la sphère pendant que Nemos parle pour l'interrompre." },
    { id: "left-sessions", text: "La barre de gauche garde les sessions de l'app ouverte (réunions, dialogues, code ou focus), rangées par agent, les dernières en premier." },
    { id: "answer-length-voice", text: "Dis « fais plus court » ou « développe » pour changer la longueur de la réponse." },
    { id: "answer-length-slider", text: "Le bouton curseurs sous la barre de texte règle la longueur des réponses et le modèle d'IA." },
    { id: "pause-button", text: "Le bouton pause de la barre de texte arrête Nemos quand il parle ou réfléchit." },
    { id: "wake-word", text: "Dans Réglages > Voix, coche « Appeler Nemos par son nom » pour lui parler sans rien toucher : « Nemos, … »." },
    { id: "floating-sphere", text: "Quand tu fermes la fenêtre, une petite sphère reste en bas à droite : clique dessus pour rouvrir Nemos, glisse-la pour la déplacer." },
    { id: "sphere-voice", text: "Quand seule la petite sphère reste, maintiens Ctrl + Espace : Nemos écoute et répond en haut de l'écran, sans ouvrir de fenêtre, en voyant celle où tu es." },
    { id: "attach-files", text: "Dans le Dialogue, le trombone joint un fichier (image, PDF, texte) à ta question, et l'appareil photo prend une photo : glisse aussi un fichier dans la fenêtre." },
    { id: "sphere-assistant", text: "Ctrl + clic sur la petite sphère : l'Assistant lit la fenêtre où tu es, défilement compris, et te rédige un brouillon à copier ou à écrire dedans, après ta confirmation." },
    { id: "screen-look", text: "Demande « qu'est-ce que tu vois ? » : Nemos regarde la dernière fenêtre que tu utilisais et te répond." },
    { id: "telegram-bot", text: "Réglages > Connecteurs > Telegram : pose tes questions à Nemos depuis ton téléphone, quand l'ordinateur est allumé." },
    { id: "browser-live", studio: "navigateur", text: "Demande à Nemos d'ouvrir un site : la page s'affiche à droite du Dialogue, et « Prendre la main » te laisse continuer dans Chrome." },
    { id: "home-artefacts", text: "Épingle une maquette du Dialogue, ou importe un artefact de Claude : ils restent sous tes agents, dans la barre de gauche, et peuvent s'installer comme app." },
    { id: "design-window", text: "Barre de gauche, onglet Agents, Design : règle tes couleurs, tes textes, ton logo, tes boutons et tes cartes. Nemos les suit dans ses documents et ses maquettes." },
    { id: "theme", text: "Réglages > Général > Apparence : passe Nemos en sombre et choisis sa couleur principale." },
    { id: "docs-book", text: "Le livre ouvert, en haut de la barre de gauche et des réglages, ouvre la documentation de Nemos." },
    { id: "agents-foot", text: "En bas de l'onglet Agents, quatre boutons mènent à ta mémoire, tes connecteurs, tes skills et ton design." },
    { id: "skills-settings", text: "Un skill est une expertise que Nemos prend au besoin : crée les tiens dans Réglages > Skills." },
    { id: "assistant-selection", text: "Sélectionne un texte dans une autre appli, puis fais le raccourci « Demander sur le texte sélectionné » (Réglages > Voix et raccourcis) : l'Assistant le corrige, le traduit, le résume ou l'explique." },
    { id: "assistant-model", text: "En haut de l'Assistant (Ctrl + clic sur la sphère), choisis son modèle d'IA et la casquette qu'il porte." },
    { id: "clarify-question", text: "Quand ta demande est ambiguë, Nemos te pose une question avec des réponses à cliquer, plutôt que de deviner." },
    { id: "mcp-connect", text: "Quand Nemos a besoin d'un service qui n'est pas connecté, il te montre une carte « Un service manque » : le bouton ouvre les réglages pour le brancher." },
    { id: "agent-project", text: "Un agent dirige un projet : il a son âme, son dossier et ses sessions. Ouvre l'onglet Agents de la barre de gauche pour en ajouter un." },
    { id: "timer-pomodoro", text: "Dis « Lance un minuteur de 10 minutes » ou « Lance un Pomodoro » : le temps restant s'affiche en haut à droite." },
    { id: "sent-tokens", text: "Sous une réponse, « Ce qui a été envoyé » montre ce que l'IA a lu, et les jetons envoyés, relus du cache et reçus." },
    { id: "rich-box", text: "Dans les champs écrits à l'IA, « - » commence une liste, « # » un titre, Ctrl + B met en gras et Ctrl + U souligne ; Maj + Entrée va à la ligne." },
    { id: "improve-request", text: "L'étoile à côté du champ réécrit ta demande plus clairement avant de l'envoyer ; un second clic remet ton texte." },
    { id: "focus-own-steps", text: "Dans Focus, écris « tâche : étape 1, étape 2 » ou une liste : Nemos garde tes étapes telles quelles." },
    { id: "calc", text: "Nemos sait calculer : « Combien font 18 % de 2 450 ? » ou « 5 miles en kilomètres ? »." },
    { id: "quick-note", text: "Dis « Nemos, note que je suis en congé jusqu'au 3 janvier » : il le retient, et l'archive tout seul une fois la date passée." },
    { id: "memory", text: "Nemos retient ce que tu lui confies d'important ; dis « oublie que… » ou efface un souvenir dans les Réglages." },
    { id: "dialog-search", text: "Dans Dialogue, « Chercher dans le texte, trier par tag » en bas de la barre de gauche retrouve une ancienne conversation." },
    { id: "past-by-date", text: "Demande « on parlait de quoi hier ? » ou « qu'est-ce qu'on a retenu pour le devis ? » : Nemos cherche par date dans vos conversations, et dans tout ce qui s'est dit en réunion." },
    { id: "skills", text: "Explique une tâche à Nemos puis dis « retiens comment on fait » : il en fait un savoir-faire qu'il suivra la prochaine fois. Retrouve-les dans Réglages > Profil et mémoire." },
    { id: "learn-ask", text: "Quand Nemos veut retenir quelque chose, il te le propose d'abord : « Garder » ou « Ignorer ». Décoche « Demander avant d'enregistrer l'apprentissage » pour qu'il le fasse seul." },
    { id: "profile", text: "Dans Réglages > Ton profil, dis qui tu es : Nemos adaptera ses réponses." },
    { id: "dialog-tags", text: "Donne des tags à tes conversations : la recherche du Dialogue les trie d'un clic." },
    { id: "apps-settings-menu", text: "Réglages > Réglages d'app : la consigne et les réglages de chaque app, de Réunion à Dictée, et ce qui l'a inspirée." },
    { id: "agent-plus", text: "Dans la barre de gauche, le + d'un agent ouvre avec lui un dialogue, une réunion ou une session de code." },
    { id: "agents-examples", text: "« Ajouter un agent-projet », dans la barre de gauche, part d'un exemple pensé pour ton ordinateur : explique ma fenêtre, presse-papiers, rangement des Téléchargements…" },
    { id: "agents-import", text: "« Ajouter un agent-projet » permet aussi d'importer des agents Claude Code et des projets claude.ai." },
    { id: "code-context", text: "Dans l'app Code, le bouton Contexte montre ce que suit l'outil de code : instructions, mémoire, connecteurs et fichiers créés pendant la session." },
    { id: "code-conversation", text: "Dans l'app Code, « Conversation » montre la même session que le terminal, comme un chat ; « / » liste les commandes disponibles." },
    { id: "code-timeline", text: "Dans le menu GitHub de l'app Code, « Frise des issues » range les issues ouvertes et montre ce qui bloque quoi." },
    { id: "code-github", text: "Dans l'app Code, le bouton GitHub ouvre les issues et les PR du dépôt de la session ; celle de la session est en gras." },
    { id: "code-left-sessions", text: "Dans l'app Code, choisis un dossier et un outil de code (Claude Code, Codex…) : il s'ouvre dans un vrai terminal, sans quitter Nemos, et tes sessions t'attendent dans la barre de gauche." },
    { id: "skill-keep-answer", text: "Sous une réponse de Nemos, « → Skill » la garde comme un skill réutilisable ; Réglages > Skills reprend aussi tes fichiers .md de Claude." },
    { id: "files-tidy", studio: "pc", text: "Dans Réglages > Créateurs et plugins > Contrôle de l'ordinateur, coche « Gérer les fichiers » et tes dossiers, puis dis « range mes téléchargements » : Nemos montre tout le plan avant de déplacer quoi que ce soit, et tu peux l'annuler." },
    { id: "notes-mode", text: "L'onglet Réunions (le premier en haut, ouvert au lancement) sert à prendre des notes de réunion." },
    { id: "meetings-split", text: "Dans Réunions, les rendez-vous à venir sont en haut et tes réunions passées juste en dessous, séparés par un titre." },
    { id: "meeting-recall", text: "Demande « qu'est-ce qu'on s'était dit avec Paul ? » : Nemos retrouve la bonne note de réunion et te répond." },
    { id: "new-note", text: "« + Nouvelle note » ouvre une note et lance l'enregistrement : ton micro et le son de ton PC sont enregistrés à part." },
    { id: "consent", text: "Pense à prévenir les participants avant d'enregistrer une réunion." },
    { id: "agenda-start", text: "Dans Réunion, tes rendez-vous du jour ont un bouton « Démarrer » : il ouvre la note et lance l'enregistrement." },
    { id: "agenda-prepare", text: "« Préparer » ouvre la note d'un rendez-vous sans enregistrer : idéal pour écrire ton ordre du jour à l'avance." },
    { id: "notes-markdown", text: "Tes notes se mettent en forme en direct : « # » pour un titre, « - » pour une liste, « > » pour une citation." },
    { id: "mic-low", text: "Micro très faible ? Un message apparaît sous la pastille d'enregistrement : vérifie le niveau d'entrée de ton PC." },
    { id: "transcript-delay", text: "La transcription apparaît 15 à 30 secondes après les paroles, avec « Moi » et les autres séparés." },
    { id: "speakers-gemini", text: "Avec Gemini, la transcription distingue chaque voix : « Interlocuteur 1 », « Interlocuteur 2 »…" },
    { id: "transcript-search", text: "Dans le panneau de transcription, la recherche ignore les accents et Entrée passe au résultat suivant." },
    { id: "enhance-notes", text: "« Améliorer mes notes » complète tes notes avec la transcription une fois la réunion terminée." },
    { id: "notes-toggle", text: "« Mes notes / Améliorées » bascule entre tes notes et la version améliorée : ce qui vient de la transcription est en gris." },
    { id: "enhance-model", text: "Survole le bouton « Améliorer mes notes » vers la droite pour changer de modèle de synthèse ou le modifier." },
    { id: "summary-templates", text: "Réglages > Réglages d'app > Réunion te permet de modifier les modèles de synthèse de Nemos ou de créer les tiens." },
    { id: "note-ask", text: "Dans une note, « Pose une question sur cette réunion… » interroge l'IA à partir de tes notes et de la transcription." },
    { id: "dialog-meetings", text: "En mode Dialogue, demande « qu'est-ce qu'on a décidé à ma dernière réunion avec… ? » : Nemos connaît tes notes." },
    { id: "copy-notion", text: "L'icône « copier » d'une note garde la mise en forme : colle-la directement dans Notion." },
    { id: "send-to", text: "« Envoyer vers » publie tes notes dans Notion, Slack, Teams, Discord, Google Chat, par e-mail ou vers un webhook." },
    { id: "agenda-providers", text: "Relie tes agendas Google, Outlook, Yahoo, iCloud ou Nextcloud dans Réglages > Agenda : leurs rendez-vous s'affichent ensemble dans Réunions." },
    { id: "meeting-tasks-apps", text: "Réunion > Envoyer vers : crée les tâches de la réunion dans Notion, Todoist ou Things (sur Mac). Un webhook les reçoit aussi, pour n8n, Make ou Zapier." },
    { id: "meeting-tasks-mcp", text: "Réunion > Envoyer vers : un service MCP connecté qui sait créer une tâche ou une issue (Linear, GitHub…) apparaît aussi dans la liste." },
    { id: "agenda-ask", text: "Demande « qu'est-ce que j'ai demain ? » : Nemos connaît tes rendez-vous des 7 prochains jours." },
    { id: "meeting-banner", text: "Quand un rendez-vous commence, un bandeau te propose de prendre des notes ou de rejoindre la visio." },
    { id: "meeting-transcript-fix", text: "À la fin d'une réunion, Nemos corrige la transcription avec l'IA (mots mal entendus, phrases coupées, doublons) ; la transcription brute reste disponible, et la consigne se règle dans les réglages de l'app Réunion." },
    { id: "focus-page", text: "L'onglet Focus découpe ta tâche en petites étapes et garde le chrono au-dessus de tes fenêtres." },
    { id: "focus-distraction", text: "En mode focus, Nemos te rappelle ta tâche quand un site qui distrait (YouTube, Instagram…) passe devant." },
    { id: "tools", text: "Réglages > Connecteurs : connecte Notion, Linear, Slack, Gmail… une seule fois, et toutes les apps de Nemos s'en servent." },
    { id: "confirm-actions", text: "Nemos ne fait jamais partir une action tout seul : rien n'est envoyé avant que tu cliques « Confirmer »." },
    { id: "ai-chains", text: "Range tes IA par usage : Nemos passe tout seul à la suivante quand l'une atteint sa limite." },
    { id: "data-flow", text: "Le cadre « Où vont tes données » te dit, pour chaque usage, où part ce que tu dis." },
    { id: "languages", text: "Nemos parle douze langues : change-la dans Réglages > Général, l'interface, la voix et les réponses suivent." },
    { id: "right-bar-computer", text: "La barre de droite montre la mémoire, le processeur et le disque de ton ordinateur, et si le moteur local tourne." },
    { id: "notes-folder", text: "Tu peux choisir le dossier où sont rangées tes notes dans Réglages > Données et sauvegarde > Dossier de tes notes." },
    { id: "notes-markdown", text: "Tes notes peuvent aussi s'écrire en fichiers Markdown, dans un coffre Obsidian par exemple : Réglages > Données et sauvegarde > Notes en Markdown." },
    { id: "backup", text: "Réglages > Données et sauvegarde > Sauvegarder et restaurer : un seul fichier .zip pour retrouver tes réunions, souvenirs et agents sur un autre ordinateur." },
    { id: "transcript-blocked", text: "Bandeau orange « La transcription est bloquée » ? Corrige la cause puis clique « Réessayer les morceaux en échec »." },
    { id: "update-chip", text: "Un petit bouton « Mises à jour » apparaît en haut à droite quand une nouvelle version sort : « Mettre à jour » garde ta clé, tes réglages et tes notes." },
    { id: "update-check", text: "Réglages > Général > Mises à jour : « Vérifier maintenant » te dit si Nemos est à jour, et affiche la version installée." },
    { id: "live-transcript", text: "Dans une réunion, le bouton « Afficher le texte en direct » de la transcription fait apparaître le texte quelques secondes après avoir été dit. Si l'IA ne suit pas, Nemos revient tout seul aux morceaux de 15 à 30 secondes." },
    { id: "live-stream", text: "Réglages > Réglages d'app > Réunion : active « Live pour mes réunions » pour voir le texte s'afficher pendant que les gens parlent." },
    { id: "live-whisper", text: "Whisper, installé sur ton ordinateur, sert aussi au Live : le texte s'affiche pendant que tu parles, sans internet et sans clé." },
    { id: "dictionary-bar", text: "Le bouton Dictionnaire (le livre, en bas de la barre de droite) retient tes noms et sigles, et des raccourcis : dis « mon lien » en dictée et Nemos écrit l'URL enregistrée." },
    { id: "whats-new", text: "Après une mise à jour, Nemos te montre une fois les nouveautés de la version à la place de l'astuce : ferme-les quand tu les as lues." },
    { id: "ai-paid-whisper", text: "Réglages > Intelligence artificielle : les modèles marqués « Payant » ne sont pas inclus dans l'offre gratuite de ta clé. Et « Ajouter une IA > Whisper (installer en local) » transcrit ta voix sur ce PC, sans internet." },
    { id: "ai-provider-info", text: "Réglages > Usage des modèles : survole une IA pour voir ce qu'elle sait faire (texte, images, réflexion, écoute, parole), son offre gratuite et ses prix." },
    { id: "connectors-many", text: "Tu as plusieurs comptes ? Ouvre un service dans Réglages > Connecteurs, puis « Ajouter un autre compte »." },
    { id: "computer-studio", studio: "pc", text: "Demande à Nemos d'ouvrir une appli, de télécharger ou d'imprimer un document : il te demande avant d'agir. Réglages > Créateurs et plugins > Contrôle de l'ordinateur." },
    { id: "studios", text: "Réglages > Créateurs et plugins : recherche web, maquettes, documents, tableurs, présentations, contrôle de l'ordinateur. Éteins ce qui ne te sert pas." },
    { id: "search-inside-files", studio: "pc", text: "Demande à Nemos « dans quel fichier je parle du loyer ? » : il cherche dans le texte de tes documents, dans les dossiers que tu autorises (pas dans les PDF)." },
    { id: "show-me", text: "Nemos peut te montrer où cliquer : demande « montre-moi comment créer un dossier », il entoure le bon bouton et tu cliques toi-même." },
    { id: "phone-notify", text: "Reçois sur ton téléphone un message court quand un compte rendu est prêt, qu'une tâche est terminée ou qu'une action t'attend : Réglages > Notifications (ntfy, sans compte)." },
    { id: "sphere-mood", text: "La sphère prend la couleur de l'humeur de Nemos : calme, content, curieux, désolé ou alerte (Réglages > Général, « Assistant »)." },
    { id: "mission", text: "En mode « Autonome », donne un objectif dans l'Assistant : Nemos agit sur la fenêtre, la relit et vérifie ; touche la souris pour mettre en pause, double Échap pour arrêter." },
    { id: "never-list", studio: "pc", text: "Réglages > Créateurs et plugins > Contrôle de l'ordinateur > « Jamais autorisé » : les sites, applis et dossiers que Nemos ne touchera jamais, même si tu as coché « Toujours autoriser »." },
    { id: "handsfree-stop", text: "En mode mains libres, dis seulement « stop » (ou « c'est tout ») pour fermer l'écoute sans rien envoyer à Nemos." },
    { id: "mcp-plugins", text: "Réglages > Connecteurs > Personnalisés : « Récupérer d'une autre appli » reprend les outils déjà branchés dans Claude, ChatGPT ou Vibe." },
    { id: "ai-prompts", text: "Réglages > Réglages d'app : la consigne de Nemos est dans Dialogue, celle de nettoyage de la dictée dans Dictée ; « Revenir au texte par défaut » remet l'original." },
    { id: "mute-voice", text: "Le bouton haut-parleur en haut à droite de la sphère coupe la voix de Nemos : il répond alors seulement par écrit." },
    { id: "right-bar-shortcuts", text: "La barre de droite (engrenage en haut) rappelle tes raccourcis clavier : le crayon permet de les changer." },
    { id: "feedback-faces", text: "Nemos te plaît, ou pas ? Dans la barre de droite, clique sur une tête et écris ton message : il arrive à l'équipe par e-mail." },
    { id: "welcome-again", text: "Tu peux revoir le guide de démarrage à tout moment dans Réglages > Général." },
    { id: "other-tools-skills", text: "Réglages > Réglages d'app > Code : Nemos peut lire les skills de Claude Code, Codex ou Hermes là où ils sont, sans rien copier." },
    { id: "notion-relations", text: "Réunion > Envoyer vers > Notion : cherche et coche un ou plusieurs clients ou projets, la réunion est rangée avec eux." },
    { id: "mcp-server-share", text: "Réglages > Connecteurs > Utiliser Nemos dans d'autres IA : Claude, Cursor ou VS Code peuvent lire et chercher tes réunions, même quand Nemos est fermé." },
    { id: "code-turn-undo", text: "Code : « Contexte » montre ce que la dernière demande a changé dans le dépôt, fichier par fichier, et permet de l'annuler." },
    { id: "code-worktree", text: "Code : coche « Travailler dans une copie séparée » pour lancer deux sessions sur le même projet sans qu'elles se marchent dessus." },
    { id: "mcp-lend-skills", text: "Réglages > Connecteurs > Utiliser Nemos dans d'autres IA : coche « Prêter aussi mes skills » pour que Claude Code ou Cursor se servent des skills écrits dans Nemos." },
    { id: "import-recording", text: "Réunions > « Importer un enregistrement », ou glisse un fichier audio sur la liste : un mémo vocal ou une réunion passée devient une note transcrite." },
    { id: "note-download", text: "Réunion > Télécharger : la note en Markdown, en sous-titres SRT ou WebVTT avec le nom de chaque locuteur, ou en PDF par la fenêtre d'impression." },
    { id: "speaker-names", text: "Dans la transcription d'une réunion, clique sur un nom comme « Les autres » pour mettre le vrai nom, partout dans la note, la synthèse et les envois." },
    { id: "meeting-consent", text: "Quand tu enregistres une réunion, « Copier le message » te donne une phrase à coller dans le chat de la visio pour prévenir les participants. Le texte se change dans les réglages de l'app Réunions." },
    { id: "dialogue-files", text: "Dialogue : demande un document Word, un tableur ou une présentation, il s'ouvre à droite et tu peux le faire modifier." },
    { id: "live-mockup", studio: "maquettes", text: "Dialogue : demande la maquette d'un écran ou d'un petit outil, elle s'affiche sous la réponse et tu peux cliquer dedans." },
    { id: "compare-models", text: "Dialogue : sous la dernière réponse, « Comparer avec… » pose la même question à un autre modèle et montre les deux réponses côte à côte. Garde celle que tu préfères." },
    { id: "plan-mode", text: "Dialogue : le bouton « Plan » près du champ fait proposer les étapes sans rien faire ; « Passer à l'action » lance le plan, coché au fur et à mesure." },
    { id: "meeting-cites", text: "Quand Nemos cite une réunion avec une heure, comme [Point budget, 12:34], clique dessus : la note s'ouvre à ce moment de la transcription." },
  ];
  // Nemos.exe tips (keys from any window, dictation into other apps, the screen, the floating sphere) are Windows only (#177).
  const WIN_ONLY = ["dictate-any-field", "talk-ctrl-space", "sphere-assistant", "dictate-continuous", "screen-look", "floating-sphere"];
  const TIPS = !window.NEMOS_OS || window.NEMOS_OS === "win" ? ALL_TIPS : ALL_TIPS.filter((t) => !WIN_ONLY.includes(t.id) || (window.NEMOS_KEYS && t.id !== "dictate-continuous"));
  const $ = (id) => document.getElementById(id);
  const box = $("tip-banner");
  if (!box) return;
  const OFF_KEY = "nemos.tips";           // "0" = tips turned off
  const SEEN_KEY = "nemos.tipsSeen";      // ids of the tips shown lately, oldest first
  const VOTES_KEY = "nemos.tipsVotes";    // { tipId: 1 | -1 }, local only, never sent anywhere
  const LAST_KEY = "nemos.tipLastAt";     // ms timestamp of the last tip shown (what's-new does not count)
  const MIN_GAP = 4 * 3600 * 1000;         // minimum delay between two tips
  const CHECK_EVERY = 10 * 60 * 1000;      // how often an open page looks for a due tip
  const UP_WEIGHT = 3;                     // a liked tip is drawn this many times more often
  const on = () => localStorage.getItem(OFF_KEY) !== "0";
  const busy = () => {
    const h = document.documentElement.classList;
    return h.contains("welcoming") || h.contains("tutoring") || localStorage.getItem("nemos.welcome") !== "done";
  };
  let current = null;

  function votes() {
    try { const o = JSON.parse(localStorage.getItem(VOTES_KEY) || "{}"); return o && typeof o === "object" && !Array.isArray(o) ? o : {}; } catch (_) { return {}; }
  }
  function vote(id, v) {
    const o = votes();
    if (o[id] === v) delete o[id]; else o[id] = v;
    localStorage.setItem(VOTES_KEY, JSON.stringify(o));
  }
  function seen() {
    try { const a = JSON.parse(localStorage.getItem(SEEN_KEY) || "[]"); return Array.isArray(a) ? a.filter((id) => TIPS.some((t) => t.id === id)) : []; } catch (_) { return []; }
  }
  // random tip: never a disliked one, never one of the last ones shown (the memory covers two thirds of the list), liked ones weigh more
  function pick() {
    const v = votes();
    const off = (t) => t.studio && window.Studios && !window.Studios.on(t.studio);
    const pool = TIPS.filter((t) => v[t.id] !== -1 && !off(t));
    if (!pool.length) return null;
    const recent = seen();
    let fresh = pool.filter((t) => !recent.includes(t.id));
    if (!fresh.length) fresh = pool;
    const w = (t) => (v[t.id] === 1 ? UP_WEIGHT : 1);
    let r = Math.random() * fresh.reduce((n, t) => n + w(t), 0);
    const tip = fresh.find((t) => (r -= w(t)) < 0) || fresh[fresh.length - 1];
    localStorage.setItem(SEEN_KEY, JSON.stringify([...recent, tip.id].slice(-Math.floor(pool.length * 2 / 3))));
    return tip;
  }
  function paint() {
    const v = current ? votes()[current.id] : 0;
    $("tip-up").setAttribute("aria-pressed", v === 1 ? "true" : "false");
    $("tip-down").setAttribute("aria-pressed", v === -1 ? "true" : "false");
  }
  function hide() { box.hidden = true; box.classList.remove("whatsnew"); }

  // Release notes shown once after an update, in place of a tip (issue #118). Rendered as text only, never as HTML.
  const SEEN_VERSION_KEY = "nemos.seenVersion";
  let noteVersion = "";
  function cleanNotes(md) {
    // GitHub's generated notes: keep only the user-facing PR titles
    return String(md || "").replace(/\r/g, "").split("\n")
      .filter((l) => !/^\s*(#+\s*What's Changed|\*\*Full Changelog\*\*|#+\s*New Contributors)/i.test(l))
      .filter((l) => !/^\s*[-*+]\s+(chore: release|Release \d+\.\d+\.\d+)/i.test(l))
      .map((l) => l.replace(/ by @[\w-]+ in https:\/\/\S+$/, "").replace(/^(\s*[-*+]\s+)\w+(\([^)]*\))?!?:\s*/, "$1"))
      .join("\n")
      .replace(/^\s{0,3}#{1,6}\s*(.*?)\s*#*\s*$/gm, "$1")   // headings -> plain line
      .replace(/^(\s*)[-*+]\s+/gm, "$1• ")                      // bullets
      .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")             // links -> their text
      .replace(/(\*\*|__|`)/g, "")
      .replace(/\n{3,}/g, "\n\n").trim();
  }
  async function showWhatsNew() {
    const done = localStorage.getItem("nemos.welcome") === "done";
    let info = null;
    try { const r = await fetch("/api/whatsnew"); if (r.ok) info = await r.json(); } catch (_) {}
    if (!info || !info.version) return false;
    const seenV = localStorage.getItem(SEEN_VERSION_KEY);
    if (seenV === info.version) return false;
    const notes = cleanNotes(info.notes);
    // first install (guide not done yet) or nothing to tell: just remember the version
    if ((seenV === null && !done) || !notes) { localStorage.setItem(SEEN_VERSION_KEY, info.version); return false; }
    if (busy()) return false;
    noteVersion = info.version;
    $("wn-title").textContent = "Nouveautés de la version " + info.version;
    // Release notes are written in French: outside French, show a translated pointer instead of the raw text (#595)
    if (typeof LANG !== "undefined" && LANG !== "fr") {
      const p = $("wn-text");
      p.textContent = window.tr("Nemos a été mis à jour. Les notes de version sont rédigées en français : tu peux les lire sur") + " ";
      const a = document.createElement("a");
      a.href = "https://github.com/nemos-suite/nemos-desktop/releases/tag/v" + info.version;
      a.target = "_blank"; a.rel = "noopener"; a.textContent = "GitHub";
      p.appendChild(a);
    } else $("wn-text").textContent = notes;
    box.classList.add("whatsnew");
    box.hidden = false;
    return true;
  }
  const wnClose = $("wn-close");
  if (wnClose) wnClose.addEventListener("click", () => {
    if (noteVersion) localStorage.setItem(SEEN_VERSION_KEY, noteVersion);
    hide();
  });

  // Nemos is listening/thinking/speaking: app.js puts "·" in the window title (the launcher reads it too)
  const active = () => document.title.includes("·");
  const due = () => {
    const last = Number(localStorage.getItem(LAST_KEY));
    return !last || last > Date.now() || Date.now() - last >= MIN_GAP;   // a clock set back counts as due
  };
  // show a tip only if one is due, the window is visible and nothing else is going on
  function maybeShow() {
    const dn = $("donate-banner");   // one call at a time: no tip while the donation bar (donate.js) is shown
    if (document.hidden || !box.hidden || (dn && !dn.hidden) || active() || !due()) return;
    show();
  }

  function show() {
    if (!on() || busy()) return;
    current = pick();
    if (!current) return;
    localStorage.setItem(LAST_KEY, String(Date.now()));
    $("tip-text").textContent = current.text;
    paint();
    box.hidden = false;
  }

  $("tip-x").addEventListener("click", hide);
  $("tip-up").addEventListener("click", () => { if (current) { vote(current.id, 1); paint(); } });
  // a dislike closes the banner and the tip never comes back
  $("tip-down").addEventListener("click", () => { if (current) { vote(current.id, -1); hide(); } });
  const reset = $("tips-reset");
  if (reset) reset.addEventListener("click", () => {
    localStorage.removeItem(VOTES_KEY);
    localStorage.removeItem(SEEN_KEY);
    paint();
    const msg = $("tips-reset-msg");
    if (msg) msg.textContent = "Tes notes d'astuces sont effacées.";
  });
  $("tip-off").addEventListener("click", () => {
    localStorage.setItem(OFF_KEY, "0");
    if ($("tips-check")) $("tips-check").checked = false;
    hide();
  });
  const check = $("tips-check");
  if (check) {
    check.checked = on();
    check.addEventListener("change", () => {
      if (check.checked) localStorage.removeItem(OFF_KEY); else { localStorage.setItem(OFF_KEY, "0"); hide(); }
    });
  }
  // the welcome guide decides asynchronously (it asks the server first): wait for it before showing anything
  setTimeout(async () => { if (!(await showWhatsNew())) maybeShow(); }, 2500);
  setInterval(maybeShow, CHECK_EVERY);
  document.addEventListener("visibilitychange", () => { if (!document.hidden) maybeShow(); });
})();
