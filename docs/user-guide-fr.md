# Guide d'utilisation de Nemos

Assistant vocal personnel, gratuit : la voix passe par ton moteur de dictée, la réflexion par Gemini (clé gratuite Google AI Studio) ou l'IA de ton choix, sur ton ordinateur, hébergée en France ou ailleurs.
Tes notes et tes réglages sont enregistrés sur ton ordinateur ; ce qui part en ligne, et où, est détaillé dans [Où vont tes données](#où-vont-tes-données).

[Read in English](user-guide.md)

## Installer Nemos
Nemos apporte tout ce dont il a besoin : il n'y a rien d'autre à installer à la main.
Pour la voix, il utilise le moteur de dictée que tu as choisitre, Nemos te le dit et te donne le lien.

**Windows**
1. Télécharge **[`Nemos-Desktop-Setup.exe`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Setup.exe)**, puis double-clique dessus.
   - Si Windows affiche « Windows a protégé votre ordinateur » : **Informations complémentaires** > **Exécuter quand même**.
   - Si ton antivirus (Avast…) réagit : c'est parce que le programme est fait maison et non signé. Autorise-le.
   - Si l'installeur affiche « Accès refusé » ou que ton antivirus met Nemos en analyse ou en quarantaine (Avast : CyberCapture, `IDP.ALEXA.54`) : c'est un faux positif. L'installation a en général abouti ; attends la fin de l'analyse (une à deux minutes), puis ouvre Nemos depuis le menu Démarrer. S'il est en quarantaine, restaure-le depuis l'antivirus, ajoute une exception pour `%LOCALAPPDATA%\Nemos`, puis relance `Nemos-Desktop-Setup.exe`.
2. Clique sur **Installer**. Nemos s'installe pour toi seul, sans droits administrateur.
3. Nemos apparaît sur le **Bureau** et dans le **menu Démarrer**.

**Mac** (macOS 12 ou plus récent, Apple silicon ou Intel) : voir [macOS et Linux](#macos-et-linux).
**Linux** : voir [macOS et Linux](#macos-et-linux).

**Vérifier le téléchargement** : chaque release publie un fichier [`SHA256SUMS.txt`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/SHA256SUMS.txt) avec l'empreinte SHA-256 de chaque installateur. Compare-la à celle de ton fichier : Windows, `certutil -hashfile Nemos-Desktop-Setup.exe SHA256` ; Mac et Linux, `shasum -a 256 Nemos-Desktop-Setup.exe`. Si les deux diffèrent, le téléchargement est incomplet ou altéré : télécharge à nouveau.

## Première utilisation
Lance **Nemos** : une fenêtre Nemos s'ouvre avec un petit guide en neuf étapes au plus (sans modèle live ou sans autre outil d'IA sur ton ordinateur, l'étape correspondante n'apparaît pas). Au premier lancement, il se ferme seulement à la dernière étape ; **Plus tard** passe celles que tu veux.
1. **Bienvenue** : Nemos prend la langue de ton ordinateur ; change-la ici si besoin. Ses écrans, sa voix, ses réponses et tes notes suivent.
2. **Tes autres outils d'IA** : Nemos liste ceux de ton ordinateur (Claude Code, OpenCode, Vibe, Antigravity, Codex, Hermes Agent, OpenClaw, Goose, Cline). **Lire leurs skills, sans rien modifier** : il s'en sert là où ils sont. **Tout réunir dans un dossier** : il copie le dossier de Claude Code, OpenCode, Vibe et Antigravity, vérifie la copie et règle ces outils pour qu'ils l'utilisent ; l'original est archivé. **J'ai déjà un dossier commun** : montre-le, rien n'est copié. Leurs connexions d'IA, agents, skills et connecteurs s'affichent dessous : coche pour importer, décoche pour retirer. Tout se retrouve dans **Réglages > Réglages d'app > Code**.
3. **LLM** : le modèle qui te répond et résume tes réunions. Sans modèle, Nemos affiche « Aucun modèle disponible » et la liste des fournisseurs : choisis-en un, colle sa clé (Google AI Studio est gratuit : https://aistudio.google.com/apikey), ou branche un abonnement Claude ou ChatGPT déjà connecté sur ton ordinateur.
4. **Transcription** puis **Texte vers parole** : les modèles qui transcrivent ta voix et tes réunions, puis ceux qui te parlent. Sous Windows et macOS, l'interrupteur **Dicter avec l'outil de Windows/macOS** fait passer la dictée, le Dialogue et l'Assistant par la reconnaissance vocale du système : gratuite et sans internet. Il est grisé si la langue n'est pas installée (un lien mène aux paramètres) et absent sous Linux.
5. **Live** : le modèle qui écrit pendant qu'on parle, sans attendre la fin, pour tes réunions et l'Assistant. Sans service en ligne, **Whisper (installer en local)** marche aussi : le texte est relu toutes les secondes environ, et rien ne quitte ton ordinateur.
6. **Agenda** : relie ton agenda (Google, Outlook, Yahoo, iCloud, Nextcloud ou un autre) pour voir tes rendez-vous à l'arrivée. **Continuer sans agenda** passe l'étape : tu pourras le relier depuis Réunions.
7. **Autorisations** : active le **Micro** ; parle, la barre bouge et Nemos affiche « Je t'entends bien ». En cas de refus, le guide dit où le réactiver. **Accès à l'ordinateur** est activé au départ : Nemos peut ouvrir tes applis et tes fichiers ou remplir un champ. Éteins-le si tu n'en veux pas, ou choisis ce qu'il peut faire sans te demander (« Demander à chaque fois » au départ).
8. **Raccourcis** : les quatre raccourcis clavier, chacun avec ce qu'il fait, un exemple et un essai des touches. **Changer les touches** en choisit d'autres.

Dans chaque liste, Nemos essaie les modèles dans l'ordre : si le premier est en panne ou a atteint sa limite, il passe tout seul au suivant. **+ Ajouter un modèle supplémentaire** en ajoute un, **Ajouter une IA** ouvre la liste des fournisseurs. **Plus tard** passe une étape sans modèle : tu la retrouves dans **Réglages > Usage des modèles**.

Clique enfin sur **C'est parti !**. Tu peux revoir le guide depuis **Réglages > Général > Revoir le guide de démarrage**.

Juste après, un **mini-tuto** en 6 étapes éclaire les vraies zones de la fenêtre (rendez-vous, Nouvelle note, barre de gauche, Dialogue, Focus, engrenage), avec une carte qui se place à côté. Clique sur la zone montrée ou sur **Suivant**. **Suivant** ou les flèches droite et gauche du clavier font avancer, **Passer** ou Échap le ferment. Tu peux le revoir depuis **Réglages > Général > Revoir le mini-tuto**.
Si ton système demande l'accès au micro, accepte.

## Utilisation
Nemos démarre avec Windows et attend discrètement (icône près de l'horloge).

| Pour… | Faites… |
|---|---|
| Parler à Nemos | **Maintiens Ctrl + Espace**, parle, puis relâche : Nemos ouvre Dialogue, écoute, et répond quand tu relâches. |
| Dictée en mode mains libres | **Maintiens Ctrl et appuie deux fois sur Windows**, dans une autre appli ou dans Nemos : le texte s'écrit phrase par phrase dans le champ où tu es (appli, note ouverte, Focus, Dialogue…), jusqu'à ce que tu appuies à nouveau sur Ctrl + Windows. Elle n'ouvre jamais Dialogue. Tu peux taper ou corriger pendant qu'elle écoute : seul un nouvel appui sur Ctrl + Windows l'arrête. Tant qu'elle est active, la petite sphère devient verte avec un anneau qui pulse. |
| Parler à Nemos en mode mains libres | **Maintiens Ctrl et appuie deux fois sur Espace**, depuis n'importe quelle fenêtre, ou dis « Nemos » si tu l'as activé : Dialogue s'ouvre et Nemos écoute en continu. |
| Arrêter le mode mains libres | **Ctrl + Espace** (un simple appui). |
| Arrêter la dictée en mode mains libres | **Ctrl + Windows** (un simple appui). |
| Repartir de zéro | Dites **« nouvelle session »** (ou le **+** à côté d'un agent, dans la barre de gauche). |
| Interrompre Nemos | Clique sur la sphère pendant qu'il parle (ou maintiens Ctrl + Espace pour lui répondre). |
| Revoir une conversation | Dans Dialogue, la **barre de gauche** garde tes sessions, rangées par agent : clique sur l'une d'elles. « Chercher dans le texte, trier par tag », en bas, ouvre l'historique complet. |
| Corriger ta dernière question | Sous la question : **Modifier** la remet dans la barre de texte (l'ancienne est retirée à l'envoi), **Annuler l'échange** la retire avec sa réponse. Une action déjà faite n'est pas annulée, Nemos te le rappelle. |
| Avoir une autre réponse | Sous la dernière réponse : **Refaire**, ou **Refaire avec…** pour choisir un autre modèle. |
| Comprendre une mauvaise réponse | Sous la réponse, **Ce qui a été envoyé** : le modèle, ton profil, les souvenirs, les réunions et les résultats que l'IA avait sous les yeux, avec leur taille, et les jetons envoyés, relus du cache et reçus (si le service les compte). Gardé en mémoire seulement, pour les 30 dernières réponses, clés masquées. |
| Écrire pendant que Nemos parle ou réfléchit | S'il parle, ton message lui coupe la voix et part. S'il réfléchit, ton texte reste dans la barre. Après une erreur, **Réessayer** repose la question. Un brouillon survit au rechargement de la page. |
| Changer de clé ou de voix | Bouton **réglages** en haut à droite. |
| Dicter dans une autre appli (Notion, mail…) | Clique dans l'appli, **maintiens Ctrl + Windows**, parle, relâche : le texte s'écrit là où est ton curseur. Sinon, **maintiens Ctrl et appuie deux fois sur Windows** pour dicter en continu. |
| Dicter dans Nemos | **Maintiens Ctrl + Windows** dans un champ de Nemos (Focus, Assistant, la barre de Dialogue…) : le texte s'y écrit quand tu relâches, sans être envoyé. Dans Notes ou Réunion, avec une note ouverte, il s'insère au curseur (ou à la place du texte sélectionné). Sans champ où écrire, Nemos te le dit et ne fait rien. |
| Arrêter Nemos qui parle ou réfléchit | Bouton **pause** dans la barre de texte (ou clic sur la sphère). |
| Longueur des réponses, modèle d'IA | Bouton **curseurs** dans la barre de texte. |

**Personnaliser Nemos** (bouton réglages en haut à droite) :
- **Ton profil** : qui tu es (prénom, métier, projets, proches, habitudes…).
  - **Source du profil** : au lieu de recopier ton profil à la main, indique un fichier `.md`/`.txt` de ton ordinateur ou une adresse web (fichier brut GitHub, Gist, page publique). Nemos le relit (le fichier à chaque question, la page toutes les 15 minutes, en gardant la dernière version si elle ne répond plus), le limite à 20 000 caractères et l'ajoute à ton texte. « Tester / Actualiser » montre un aperçu, la taille et l'heure de lecture, ou l'erreur. Son contenu est envoyé à l'IA à chaque question.
- **Tes préférences** : comment il doit te répondre.
- **Intelligence artificielle** : une carte par compte, avec son état (Disponible, Payant, En pause jusqu'à…), sa consommation du jour et les listes où il sert. **Changer la clé** et **Retirer** sont sur la carte ; **Ajouter une IA** en ajoute un ; **Fixer des plafonds** limite les requêtes par jour (remis à zéro à minuit ; vide = pas de plafond). La carte Windows (ou macOS) rappelle ce que le système fait déjà : la reconnaissance vocale pour la dictée et sa voix.
- **Usage des modèles** : un onglet par type d'IA, **LLM**, **Transcription** (avec l'interrupteur de dictée du système), **Texte vers parole** (avec **Écouter la voix**) et **Live**. Chaque liste se trie en glissant les lignes (ou avec les flèches) ; **Ajouter une IA** mène à **Intelligence artificielle**. Nemos passe au modèle suivant quand un modèle est surchargé, a épuisé son quota, répond trop lentement ou a atteint son plafond. Chaque réponse indique en petit, dessous, l'IA et le modèle qui l'ont écrite.
- **Réglages d'app** : Réunion (message de consentement, envoi, langue parlée en réunion, live, correction de la transcription), Dialogue (consigne de Nemos), Code (outils de code), Focus (durées et distractions), Assistant (live) et Dictée (nettoyage). En bas de chaque app, **Inspiré de** cite les projets qui l'ont inspirée.
  - **Pour te parler** : Nemos lit ses réponses avec le premier modèle de la liste (Gemini, Mistral, un service compatible OpenAI ou la voix du système). Si ce modèle ne répond pas, il passe au suivant ; si aucun ne répond, il reprend la voix du système, sans couper la réponse. **Écouter la voix** lit une phrase d'essai avec la liste choisie.
  - **Live > L'Assistant** : activé, tes paroles s'écrivent dans l'Assistant pendant que tu parles (clic sur le micro) ; la question part après une courte pause, ou au second clic. Un échec garde le texte dans la case, à envoyer ou corriger. Désactivé, l'Assistant écoute comme avant.
- **Connecteurs** (Réglages > Connecteurs) : là où Nemos peut envoyer tes notes. Quatre types : **E-mail**, **Notion**, **Slack** et **Webhook** (n8n, Make, Zapier…). Tu peux en brancher plusieurs du même type, chacun avec son nom (par exemple « Notion · Asso A » et « Notion · Asso B », « Slack · #direction ») : ce sont eux que propose le bouton « Envoyer vers » d'une note.
  - En haut, la liste de tes connecteurs (« Aucun connecteur » tant que tu n'en as pas). Clique sur une ligne pour déplier tous ses réglages d'un coup ; le petit crayon qui apparaît à droite du nom quand tu le survoles sert à le renommer. Dessous, « Ajouter un connecteur » : les types disponibles en cartes, chacune avec un bouton **Connecter**. La mise en page est la même sur écran large et étroit. Dans les réglages d'un connecteur : « Débrancher », et selon le type :
  - **E-mail** : le serveur d'envoi de ta boîte mail. Choisis ta messagerie dans la liste pour pré-remplir, indique ton adresse et ton mot de passe, puis « Envoyer un test ». Pour **Gmail**, il faut un « mot de passe d'application » (myaccount.google.com/apppasswords, avec la validation en deux étapes activée), pas ton mot de passe habituel. Si ton antivirus analyse les e-mails (Avast, AVG…), garde **STARTTLS, port 587**.
  - **Notion** (une clé par connecteur, deux associations peuvent avoir deux espaces) :
    1. Sur notion.so/profile/integrations, crée une intégration interne « Nemos » et copie son Secret (`ntn_…`).
    2. Colle-le dans Nemos et clique « Brancher ».
    3. Dans Notion, sur la page qui contient tes bases : ⋯ > Connexions > ajoute « Nemos ».
    4. Dans Nemos, choisis ta base de réunions et ta base de tâches (facultative), puis coche les champs à proposer à l'envoi (Nemos les lit dans ta base : client, projet, type de réunion…).
  - **Slack** : l'adresse du webhook entrant du canal (`https://hooks.slack.com/…`), puis « Envoyer un test ».
  - **Webhook** : l'adresse (https, ou une adresse locale), la méthode POST ou GET, puis « Envoyer un test ». Nemos y envoie le titre, la date, les participants, les notes améliorées, tes notes et la transcription.
  - Les clés, mots de passe et adresses restent dans `MES_CLES.txt` : la page ne les revoit jamais.
  - Le mot de passe reste dans `MES_CLES.txt` et n'est jamais réaffiché.
- **Langue** (Réglages > Général) : français, English, español, português, русский, 中文, 日本語, हिन्दी, বাংলা ou العربية (l'arabe s'affiche de droite à gauche). Ça change l'interface, la voix de Nemos, la reconnaissance vocale, ses réponses et les notes améliorées. Pour une voix naturelle, installe la voix de la langue dans Windows (Paramètres > Heure et langue > Voix). Le menu de l'icône près de l'horloge et la petite fenêtre du mode focus existent en français et en anglais : pour les autres langues ils s'affichent en anglais, au prochain lancement de Nemos.
- **Démarrage** : lancer Nemos au démarrage de Windows.
- La **longueur des réponses** (Court, Normal, Détaillé) se règle désormais sous la barre de texte (bouton curseurs). Tu peux aussi lui dire « fais plus court » ou « développe ».
- **Ce que Nemos a retenu** : quand tu lui confies quelque chose d'important, il s'en souvient tout seul (un petit message « Retenu : … » s'affiche). « Retiens que… » et « note que… » font la même chose : il le garde aussitôt. « Oublie que… » le retire (il te demande lequel s'il hésite).
  - Les souvenirs sont rangés par **catégorie** (identité, proches, travail, projets, goûts). Tu peux changer la catégorie, **épingler** un souvenir (jamais archivé pour faire de la place), l'**archiver**, le remettre ou le supprimer pour de bon.
  - Sa mémoire a une taille fixe. Quand elle est pleine, Nemos propose sur une carte ce qu'il archiverait. Un souvenir remplacé, oublié ou périmé est archivé, pas effacé.
  - Un fait **temporaire** (« je suis en congé jusqu'au 3 janvier ») est archivé tout seul après sa date. Une fois par mois, Nemos propose un **ménage** : doublons à fusionner, souvenirs périmés à archiver (réglable).
  - Un souvenir peut servir à **tous les agents ou à un seul**. Dis à un agent « retiens que… » : une carte te demande pour qui.
  - **Corriger un skill** : si Nemos suivait un skill ou un savoir-faire et que tu lui dis que c'est faux, il propose d'en corriger le texte, avec l'avant et l'après sur la carte. **Version précédente**, dans la liste des skills ou des savoir-faire, revient au texte d'avant (et inversement).
  - Après la lecture d'une réunion, d'une page web, de ta fenêtre ou d'un serveur MCP, rien n'est retenu sans une carte qui cite la source.

Ces informations sont enregistrées sur ton PC (`%APPDATA%\Nemos`), mais elles sont envoyées à l'IA choisie (Gemini par défaut) avec chaque question pour qu'il puisse s'en servir (voir [Où vont tes données](#où-vont-tes-données)).

**La petite sphère** : quand tu fermes la fenêtre, une petite sphère apparaît en bas à droite de l'écran, toujours visible par-dessus tes fenêtres (sauf devant une vidéo, un jeu ou une présentation en plein écran).
- Clique dessus pour rouvrir Nemos, glisse-la pour la déplacer (sa position est retenue).
- Clic droit : la masquer, ou quitter Nemos. Pour la réafficher : clic droit sur l'icône Nemos près de l'horloge > « Afficher la petite sphère ».

**La sphère près du curseur** : pendant une dictée dans une autre appli (maintien de Ctrl + Windows ou dictée continue), une petite sphère suit le curseur de texte. Elle réagit à ta voix, tourne pendant la transcription, puis disparaît dès que le texte est écrit. Elle ne prend jamais le focus : tu continues à écrire dans ton appli. Si l'appli n'indique pas où est son curseur, la sphère se place près de la souris. Si la dictée échoue, elle affiche un court message : clique dessus pour ouvrir les réglages de l'IA. Pour la désactiver : clic droit sur l'icône Nemos près de l'horloge > « Sphère près du curseur pendant la dictée ».

**La barre de gauche** (ouverte au départ ; la croix la ferme, le bouton en haut à gauche la rouvre) a deux onglets :
- **Agents** : chaque agent dirige un projet, avec sa consigne, son dossier et ses sessions. Le **+** ouvre avec lui un dialogue, une réunion ou une session de code ; le crayon ouvre sa page. Sous les agents, **Artefacts** liste les maquettes épinglées dans le Dialogue et les artefacts importés de Claude. En bas, **Mémoire**, **Connecteurs** et **Skills** mènent aux réglages, et **Design** ouvre ta charte.
- Les **sessions de l'app ouverte** (réunions, dialogues, code ou focus), rangées par agent, les dernières en premier. Dans Code, elles sont aussi rangées par dossier.

**Design** (barre de gauche, onglet Agents, en bas) : le style que Nemos suit dans ses documents et ses maquettes. Au départ, seulement tes **couleurs** (nommées, avec un palettier) et tes **textes** (Titre, Titre 1 à 5, Sous-titre, Texte…). **+ Ajouter un élément** propose le reste : logo (500 Ko au plus), ton, arrondi, ombre, bordure, bouton, navigation, section, pastille, carte, bloc de mise en avant, bandeau, tableau, formulaire, ou un composant HTML à importer. Chaque changement est enregistré aussitôt.

**Maquettes** : demande au Dialogue la maquette d'un écran ou d'un petit outil. Elle s'affiche sous la réponse et tu peux cliquer dedans. **Agrandir** l'ouvre dans le panneau de droite, **Garder en artefact** la range sous les agents. Si Nemos a lu un contenu extérieur (page web, e-mail…) avant de l'écrire, elle reste figée jusqu'à ce que tu cliques sur **Lancer la maquette**.

**Contexte d'une session de code** (bouton **Contexte** au-dessus du terminal) : un panneau à droite montre ce que suit l'outil de code de la session, et ce qu'il a produit.
- **Instructions** : les fichiers `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`… lus par l'outil pour ce dossier. Clic pour le texte complet (les fichiers importés par `@` ne sont pas suivis).
- **Mémoire** : ce que Claude Code a retenu du projet. Pas disponible pour les autres outils.
- **Connecteurs** : les serveurs MCP inscrits dans les fichiers de configuration, avec leur nom et leur type seulement. Nemos ne sait pas s'ils sont connectés.
- **Fichiers créés** : les fichiers apparus dans le dossier depuis le début de la session (dans un dépôt git, ceux qu'il ne suit pas encore ni n'ignore). Les images ont une vignette ; une page HTML a un aperçu sans script, et s'ouvre dans ton navigateur ; les programmes et scripts ne sont jamais lancés, seul leur dossier s'ouvre.

Les instructions et les entrées de mémoire se modifient dans le panneau ; une entrée de mémoire peut aussi être supprimée, avec sa ligne dans `MEMORY.md`. Nemos garde la version d'avant dans `instructions-anciennes` (dossier de données, les 100 dernières) et n'écrit rien si le fichier a changé depuis que tu l'as ouvert. Un texte non enregistré est retrouvé en rouvrant l'élément, tant que Nemos n'est pas rechargé.

La liste est relue à l'ouverture du panneau, à la fin d'un tour et par le bouton « Actualiser ».

**Agenda** (ses rendez-vous apparaissent dans l'app Réunions) :
- Relie un ou plusieurs agendas depuis **Mes agendas**, dans Réunions, ou **Réglages > Agenda**. Nemos les lit, il ne les modifie pas.
  - **Google** et **Outlook** : colle le lien privé de ton agenda (Google Agenda > Paramètres > ton agenda > « Intégrer l'agenda » > adresse secrète au format iCal ; Outlook > calendriers partagés > « Publier un calendrier » > lien ICS). Ne partage pas ce lien.
  - **Yahoo**, **iCloud**, **Nextcloud** et les autres serveurs CalDAV : ton identifiant et un **mot de passe d'application**, créé dans la page de sécurité de ton compte. Ce n'est pas le mot de passe de ton compte, et il reste sur ton ordinateur.
- Quand un rendez-vous commence, une notification s'affiche près de l'horloge et un bandeau apparaît dans Nemos.
- Tu peux demander à Nemos « qu'est-ce que j'ai demain ? » : il connaît tes rendez-vous des 7 prochains jours (ils sont envoyés à l'IA choisie avec tes questions).

**Onglet Réunions** (le premier en haut, ouvert au lancement) : la prise de notes de réunion.
- **+ Nouvelle note** : ouvre une note et lance l'enregistrement. Nemos enregistre deux pistes séparées : ton micro (toi) et le son de ton PC (les autres participants de la visio). Pense à les prévenir.
- Tes rendez-vous du jour et du lendemain apparaissent en haut : « Démarrer » (rendez-vous en cours ou qui commence dans 15 min) ouvre la note et enregistre ; « Préparer » ouvre la note sans enregistrer. Le bandeau « ton rendez-vous commence » propose aussi « Prendre des notes ».
- Dans une note liée à un rendez-vous avec visio, « Rejoindre la visio » apparaît au-dessus de la barre d'écriture tant que la réunion n'est pas finie.
- Les notes s'écrivent en markdown, mis en forme en direct : `# ` titre, `## ` sous-titre, `- ` liste, `1. ` liste numérotée, `> ` citation, `**gras**`, `*italique*`, `` `code` ``. Tab / Maj+Tab pour décaler un point de liste. Tout est enregistré automatiquement.
- En bas : la pastille d'enregistrement (les points bougent avec le son ; la flèche montre les niveaux « Toi » et « Les autres » ; le carré arrête ; le micro relance), et « Pose une question sur cette réunion… » (l'IA choisie répond à partir de tes notes).
- Sous Windows, l'enregistrement est fait par Nemos.exe (icône près de l'horloge), même si la fenêtre est fermée : la petite sphère tourne tant que ça enregistre. Sur Mac et Linux, c'est le moteur de Nemos qui enregistre (voir [macOS et Linux](#macos-et-linux)).
- **Transcription en direct** : chaque minute d'audio est transcrite par le moteur choisi (Gemini par défaut, ton ordinateur ou un service en ligne), en séparant « Moi » (ton micro) et les autres. Gemini distingue aussi chaque voix (« Interlocuteur 1 », « Interlocuteur 2 »…). Le texte apparaît 15 à 30 secondes après avoir été dit (environ une minute sur Mac et Linux), dans le panneau de la pastille (clic sur la flèche). Les morceaux qui se suivent d'une même personne sont regroupés dans une seule bulle. L'audio de chaque minute est effacé dès qu'elle est transcrite : seul le texte reste. Si la limite gratuite de Gemini est atteinte, l'audio est gardé et la transcription reprend toute seule plus tard.
- **En direct** : avec **Réglages > Réglages d'app > Réunion > Live pour mes réunions** activé (ou le bouton « Afficher le texte en direct », en haut du panneau de transcription), le texte s'écrit pendant que les gens parlent, avec le premier modèle de la liste Live (Gemini, OpenAI, Mistral, ou Whisper sur ton ordinateur) ; s'il échoue, Nemos passe au suivant. Sans modèle Live disponible, l'audio est découpé en morceaux de 5 à 10 secondes (10 secondes sur Mac et Linux) : le texte suit la conversation de plus près. Cela demande plus d'appels à l'IA : si elle n'arrive plus à suivre (trop de morceaux en attente, IA surchargée ou limite atteinte), Nemos revient tout seul aux morceaux habituels pour la fin de l'enregistrement, et le dit sous la transcription. Le choix est gardé pour les réunions suivantes ; il s'applique aussi tout de suite à l'enregistrement en cours.
- **Langue de la réunion** : Nemos reconnaît la langue parlée à chaque morceau, quelle que soit la langue de son interface (une réunion en anglais reste en anglais). Pour les passages faibles ou bruités, il reprend la langue qui domine la réunion. Si la détection se trompe, choisis la langue dans **Réglages > Réglages d'app > Réunion > Langue parlée en réunion**. Les notes améliorées restent dans la langue de Nemos.
- **Si la transcription se bloque** (limite gratuite ou crédit épuisé, mauvaise clé, moteur injoignable) : un bandeau orange apparaît en haut, dans Dialogue comme dans Réunion, avec la raison, le nombre de morceaux en attente, puis **Ouvrir les réglages de l'IA** et **Réessayer les morceaux en échec** en dessous. C'est le seul message : la transcription ne le répète pas. L'audio de ces minutes est gardé, jamais effacé avant d'être transcrit, et un repère « ⚠ 2 min non transcrite » montre où se trouve chaque passage manquant (les morceaux qui se suivent forment un seul repère). Une fois la clé ou le crédit réglé, clique sur réessayer : le texte remplace les repères, sans relancer la réunion. Les notes améliorées ne sont rédigées que lorsqu'il ne manque plus rien.
- Les questions posées depuis une note utilisent aussi la transcription.
- Survole un bloc de la transcription : la petite poubelle le retire (deux clics pour confirmer).
- Dans le panneau de transcription : une **recherche** (Entrée pour passer au résultat suivant, accents ignorés), un bouton pour **copier** la transcription et une croix pour **fermer** le panneau. Le panneau est fermé par défaut quand tu ouvres une note.
- **Notes améliorées** : quand la transcription est finie, le bouton « Améliorer mes notes » apparaît au-dessus de la barre d'écriture. Nemos complète tes notes avec la transcription. Survole le bouton (vers la droite) pour changer de modèle ou le modifier.
- En haut des notes, « Mes notes » / « Améliorées » bascule entre tes notes (modifiables) et la version améliorée : les lignes qui viennent de tes notes sont foncées, ce qui vient de la transcription est en gris.
- **Modèles** : Réglages > Applications > Réunion, « Modèles de synthèse ». Modifie le plan des modèles de Nemos (« Rétablir l'original » pour revenir en arrière) ou crée les tiens.
- Les icônes à droite de la date et des participants : **copier** (notes améliorées, transcription, tes notes ou tout : la mise en forme se garde en collant dans Notion), **envoyer vers**, **supprimer** (avec confirmation).
- **E-mail** (dans « Envoyer vers ») : ouvre une petite fenêtre déplaçable avec les destinataires (tape une adresse puis Entrée ou virgule), l'objet et le texte déjà rédigé à partir de tes notes améliorées. Tu peux le retoucher (gras, titres, listes, liens) et choisir d'envoyer les notes améliorées, tes notes ou les deux. Si tu fermes la fenêtre, le brouillon est gardé.
- **Envoyer vers** : une entrée par connecteur branché, avec son nom : E-mail (fenêtre d'envoi aux participants ; si tu as plusieurs connecteurs E-mail, choisis l'expéditeur en haut), Notion (« Ranger la réunion » et, s'il a une base de tâches, « Créer les tâches »), Slack (les notes améliorées sont publiées dans le canal) et Webhook. Les outils (réglés plus bas dans la même page) n'y figurent pas. Rien ne part avant que tu cliques « Envoyer ».
- **Tâches Notion** : Nemos relit la réunion et propose les actions à faire ; décoche ou corrige, puis « Créer les tâches ». Elles arrivent dans la base de tâches du connecteur Notion choisi, liées aux mêmes pages que la réunion quand ta base de tâches a un champ qui s'y prête (un enjeu, un projet…).
- **Tâches dans un service MCP** : un serveur MCP connecté et activé qui déclare un outil créant une tâche ou une issue (Linear, GitHub, Asana…) apparaît aussi dans « Envoyer vers ». L'écran montre la destination, l'outil appelé et les tâches, et demande les champs que seul toi connais (équipe, dépôt…) ; le dernier choix est repris la fois suivante. Rien ne part sans un clic (un « oui » à la voix ne suffit pas). Les tâches sont créées une par une : celles déjà créées ne sont pas renvoyées, et une tâche restée sans réponse est à vérifier dans le service avant de la recocher. Avec un outil qui crée ou modifie (GitHub, Linear), Nemos ne demande que la création et n'envoie jamais d'identifiant : il ne peut pas modifier une issue existante. Un champ « facultatif » peut rester vide. Un outil qui attend une liste de tâches n'est pas proposé.
- **Notion** : « Nouvelle page » crée la réunion dans ta base Réunions ; « Réunion déjà préparée » complète une réunion qui existe déjà (choisis-la dans la liste ou colle son lien Notion) : Nemos y ajoute le compte rendu à la fin et remplit les champs choisis. Les champs proposés viennent de ta base de réunions ; choisir un client réduit les listes suivantes (ses projets, ses enjeux…). À brancher d'abord dans les réglages.
- En mode Dialogue, Nemos connaît tes notes : demande-lui « qu'est-ce qu'on a décidé à ma dernière réunion avec … ? », ou simplement « qu'est-ce qu'on a retenu pour le devis ? ». Il cherche dans les synthèses, les notes et les transcriptions entières, par mots et par date, et te dit de quelle réunion vient la réponse. S'il ne trouve pas, il regarde dans un service branché en MCP (Notion, Drive…). Toutes les réunions sont fouillées, même les plus anciennes. Quand la réponse vient de la transcription, elle porte un lien comme `[Point budget, 12:34]` (`1:02:03` au-delà d'une heure) : un clic ouvre la note à ce moment et surligne le passage, depuis Dialogue comme depuis l'Assistant. La synthèse et les notes n'ont pas d'heure, donc pas de lien.
- Dans Réunion et dans Notes, le mode mains libres se coupe (sinon Nemos répondrait à la réunion ou à ta dictée). Maintenir Ctrl + Windows dans Notes ou dans Réunion, note ouverte, dicte dans la note (au curseur, ou à la fin si le curseur n'y est pas) ; Ctrl + Espace, lui, ouvre Dialogue pour parler à Nemos.

**Appeler Nemos par son nom** : Réglages > Voix > coche « Appeler Nemos par son nom ». Fenêtre ouverte, dis « Nemos, … » suivi de ta question (ou « Nemos », puis ta question). Une petite pastille « Dis « Nemos » » montre qu'il écoute. Pause automatique pendant l'enregistrement d'une réunion.

**Lire l'écran** : demande « qu'est-ce que tu vois ? », « regarde mon écran », « résume cette page »… ou clique sur l'icône écran dans la barre d'écriture (avec ou sans question). Nemos regarde la dernière fenêtre que tu utilisais avant lui (même cachée derrière sa fenêtre) et te répond.

**Outils** : Réglages > Connecteurs > Outils > « + Ajouter un outil ». Choisis ce que Nemos doit pouvoir faire ; chaque type explique en quelques étapes comment le brancher :

- **Slack, Microsoft Teams, Discord, Google Chat** : publier un message dans un canal (colle l'adresse du webhook ou du workflow du canal).
- **E-mail (ta messagerie)** : envoyer un e-mail depuis ta propre boîte, avec le premier connecteur E-mail prêt.
- **Notion : créer une tâche** : ajouter une tâche (titre, échéance, détail) dans la base de tâches du premier connecteur Notion qui en a une.
- **Webhook (n8n, Make, Zapier…)** : lancer n'importe quel scénario, en expliquant quand t'en servir et quelles informations envoyer.
- **Brevo** : envoyer un e-mail ou ajouter un contact.

Quand tu lui demandes, Nemos **propose** l'action dans la discussion avec ce qu'il va envoyer : rien ne part avant que tu cliques « Confirmer » (ou que tu dises « oui, confirme »).

**Petites actions à la voix** (tant que la fenêtre de Nemos est ouverte) :
- « Lance un minuteur de 10 minutes pour les pâtes », « lance un Pomodoro » (4 × 25 min, 5 min de pause, modifiable) : une pastille en haut à droite montre le temps restant ; × pour annuler.
- « Combien font 18 % de 2 450 ? », « 5 miles en kilomètres ? » : Nemos calcule et te dit le résultat.
- « Nemos, note que je suis en congé jusqu'au 3 janvier » : il le retient (voir « Ce que Nemos a retenu »).
- « Crée les tâches de ma réunion avec Marc » : Nemos affiche les tâches à confirmer avant de les créer dans Notion.

**Mode focus** (onglet **Focus**, le dernier des onglets en haut) : dis sur quoi tu veux travailler et combien de temps. Nemos découpe la tâche en 3 à 5 étapes. Les durées proposées (ajoute ou retire-en, ★ = celle par défaut) et la liste des sites qui distraient se règlent dans Réglages > Réglages d'app > Focus.
- Une petite fenêtre liée à la petite sphère (elle la suit quand tu la déplaces, et tu peux la déplacer elle aussi) avec le chrono et l'étape en cours : ✓ pour la cocher, ■ deux fois pour terminer, › pour la réduire en pastille (le + la rouvre), survole le texte pour lire l'étape en entier, clic sur le texte pour ouvrir Nemos.
- Si un site ou une appli qui distrait passe devant (YouTube, Instagram, X, TikTok… liste modifiable), un rappel s'affiche en grand avec ta tâche : « Retourner à ma tâche » réduit l'appli qui distrait (rien n'est fermé). Dans un navigateur, il ferme seulement le rappel : tu as 20 secondes pour changer d'onglet, et tes autres onglets restent accessibles. « J'en ai besoin 5 minutes » autorise ce site ou cette appli pendant 5 minutes. Un décrochage n'est compté qu'une fois tant que tu restes sur le même onglet.
- À la fin (temps écoulé, toutes les étapes cochées ou arrêt), Nemos fait un petit bilan : ce que tu as fini, combien de fois tu as décroché. Tes anciens focus sont dans la barre de gauche, quand l'app Focus est ouverte.

**Réduction automatique** : quand une autre fenêtre passe par-dessus Nemos, il se réduit tout seul et la petite sphère prend le relais. S'il est en train d'écouter, de réfléchir ou de parler, il attend d'avoir fini (en mode mains libres, il reste donc ouvert : coupe le mode mains libres avec Ctrl + Windows).

**Quitter complètement** : clic droit sur l'icône Nemos près de l'horloge > « Quitter Nemos ». Le même menu permet d'empêcher Nemos de démarrer avec Windows.

Les raccourcis Windows habituels (Ctrl + Windows + flèche, Ctrl + Windows + D…) continuent de marcher : Nemos les ignore.

**Changer les raccourcis** : Réglages > Voix > Raccourcis clavier. Clique sur un raccourci, appuie sur les touches de ton choix et relâche-les ; pour un double appui (comme Ctrl + Windows + Windows), garde les autres touches enfoncées et appuie deux fois sur la dernière. Nemos refuse une combinaison déjà prise par un autre raccourci, ou qui gênerait la frappe (Ctrl + C, une lettre seule…). « Par défaut » remet la combinaison d'origine, « Désactiver » coupe le raccourci (sauf « Dicter »). Le changement marche tout de suite, sans redémarrer. Les raccourcis sont gardés dans `raccourcis.json`. Les textes d'aide de Nemos citent toujours les raccourcis d'origine.

**L'assistant** : la capture ne concerne que la fenêtre où tu es (ou, si c'est Nemos, la dernière que tu utilisais), prise au moment où tu appuies. Elle part avec ta question à l'IA de « Conversation et synthèses », qui doit savoir lire les images (Gemini, Claude, GPT-4o…) : sinon Nemos te le dit. Elle n'est jamais enregistrée, et si tu ne dis rien elle est oubliée. Nemos refuse les gestionnaires de mots de passe (KeePass, Bitwarden, 1Password…) et la navigation privée, comme pour « Lire l'écran ».

## Dictionnaire
Le bouton **Dictionnaire** (le livre, en bas du panneau de droite ouvert par l'engrenage, juste au-dessus de **Paramètres**) a deux parties :
- **Mots à reconnaître** : noms, outils et acronymes que Nemos doit toujours bien écrire. Ils sont ajoutés à la consigne envoyée au moteur de transcription, pour la dictée et pour les réunions (un mot par ligne).
- **Raccourcis texte** : ce que tu ne devrais pas avoir à dire deux fois. Choisis un mot déclencheur (par exemple « mon lien ») et le texte à écrire (une URL, une intro, une signature, un prompt). Quand tu dictes et que tu prononces le déclencheur, Nemos écrit le texte enregistré à la place. La casse, les accents et la ponctuation n'ont pas d'importance, et un déclencheur plus long l'emporte sur un plus court. Rien n'est remplacé dans les transcriptions de réunion ni dans le dialogue avec Nemos.

Les deux sont enregistrés dans `%APPDATA%\Nemos\dictionnaire.json`, sur ton ordinateur.

## Studios
**Réglages > Studios** : un interrupteur pour chaque chose que Nemos sait faire (recherche web, maquettes, documents, tableurs, présentations, contrôle de l'ordinateur). Tout est activé au départ. Un studio éteint n'est plus proposé ; si tu en as besoin dans une conversation, Nemos affiche une carte pour l'**activer**. Tes fichiers et tes réglages sont gardés. **Régler** ouvre le choix du moteur de recherche, ou la page Contrôle de l'ordinateur.

## Contrôle de l'ordinateur
Nemos peut **agir sur ton ordinateur**, après ton accord : **Réglages > Studios > Contrôle de l'ordinateur** (activé par défaut, un interrupteur l'éteint). Il lit sans te demander la fenêtre active, le presse-papiers et les dossiers autorisés quand ta demande en a besoin ; ce qu'il lit part à l'IA que tu utilises.
- **Ouvrir** une appli de ta liste (« ouvre le tableur »), un dossier ou un fichier de tes dossiers autorisés, ou un site.
- **Chercher sur le web** (« trouve la notice du lave-linge X ») : Google par défaut (la recherche passe par ta clé Gemini), ou DuckDuckGo, ou Brave Search (clé `BRAVE_API_KEY` dans `MES_CLES.txt`). Nemos lit les résultats et te répond avec les liens ; il peut aussi lire une page.
- **Télécharger** un document (PDF, Word, Excel, images… jamais un programme) dans `Documents\Nemos\Téléchargements`, 50 Mo au plus ; Windows le marque comme venu d'Internet.
- **Imprimer** un document de tes dossiers autorisés, sur l'imprimante par défaut ou celle que tu nommes, 1 à 5 exemplaires. L'impression passe par l'appli qui ouvre ce type de fichier : si elle ne sait pas imprimer directement, Nemos te le dit.
- **Lire la fenêtre active** ou le **presse-papiers** (texte seulement) et l'envoyer à l'IA pour te répondre.
- **Clavier et clics** dans une appli de ta liste : écrire un texte, appuyer sur une touche d'une liste fermée (Ctrl + S, Tab, Entrée…), faire défiler, cliquer sur un bouton ou remplir un champ par son nom.
  Nemos lit d'abord la liste numérotée des boutons et des champs de la fenêtre (jamais les champs de mot de passe, ni ce que contiennent les autres), puis clique par numéro ; si le bouton a changé entre-temps, il ne clique pas. Envoyer, supprimer, payer, publier, se connecter, confirmer ou appuyer sur Entrée comptent comme **sensibles**, de même qu'un bouton sans nom : le mode **Intelligent** les redemande, et laisse partir le reste. En mode **Autonome**, rien n'est demandé.
- **Montrer où cliquer** : « montre-moi comment créer un dossier ». Nemos entoure le bouton à l'écran, attend que **tu** cliques, puis passe au suivant. Il ne clique jamais dans ce mode.
- **Ordres simples**, sans appel à l'IA : « descends », « remonte », « onglet suivant », « onglet précédent », « nouvel onglet » (dans une appli de ta liste) et « ouvre Excel » (une appli de ta liste). Toute autre phrase passe par l'IA.
- **Séquences** : un plan d'étapes numérotées (jusqu'à 15) que tu valides en une fois ; Nemos s'arrête à la première étape qui échoue.
- **Navigateur piloté** : un Chrome à part, avec son propre profil vide (aucun de tes comptes ni mots de passe), pour ouvrir une page, la lire, cliquer, remplir un champ et envoyer un formulaire. S'il faut se connecter ou passer un captcha, Nemos te passe la main : il ne lit plus rien dans ce navigateur jusqu'à ce que tu cliques sur **C'est fait, continue** (ou que tu le dises), puis reprend où il en était.

**Rien ne se fait sans toi** : chaque action s'affiche dans la discussion (« Nemos veut agir sur l'ordinateur ») avec **Confirmer** / **Annuler** ; tu peux aussi répondre « oui » à la voix. Pour les actions sensibles (clavier, formulaires, ou tout ce qui est proposé après la lecture d'une page web), dis « je confirme ».
**Toujours autoriser** : sur une proposition d'ouverture ou de téléchargement, coche la case pour ne plus avoir à confirmer ce type d'action sur cette cible (cette appli, ce site, ce dossier). La liste est dans les réglages, où tu peux tout retirer. Jamais pour le clavier, l'impression, les séquences ni ce qui vient d'une page web.
**Garde-fous** : seules tes applis et tes dossiers autorisés sont accessibles ; une commande du terminal attend ton accord ; jamais d'installation, de mot de passe ni de paiement ; Nemos refuse les fenêtres sensibles (gestionnaires de mots de passe, banques, contrôle de compte) et les adresses du réseau local. Le texte d'une page web est traité comme une simple donnée, jamais comme un ordre.
**Arrêt d'urgence** : **Ctrl + Alt + Échap**, le bouton **Arrêter** du bandeau orange qui s'affiche pendant une action, ou « stop Nemos » à la voix.
**Journal** : chaque action (proposée, confirmée, refusée, arrêtée) est notée dans `%APPDATA%\Nemos\actions.log` ; **Afficher le journal** dans les réglages.
**Activité** : **Réglages > Données et sauvegarde > Voir l'activité** montre ce que Nemos et les agents ont fait ces 90 derniers jours (ordinateur, fichiers, commandes, web, outils MCP, envois), qui l'a fait, sur quoi, et si tu l'avais validé. Le contenu des messages et les clés n'y sont jamais.
Sur Mac et Linux, certaines de ces actions ont des limites : voir [macOS et Linux](#macos-et-linux).

## Plugins MCP
Un **serveur MCP** (Model Context Protocol) apporte de nouveaux outils à Nemos : lire tes fichiers, chercher dans GitHub, interroger une base de données… Ce sont les mêmes « plugins » que dans Claude, ChatGPT ou Vibe.
Tout se règle dans **Réglages > Connecteurs > Serveurs MCP (plugins)** :
- **+ Ajouter un serveur MCP** : donne-lui un nom, puis soit une **commande sur cet ordinateur** (par exemple `npx` avec les arguments `-y @modelcontextprotocol/server-filesystem C:\Users\moi\Documents`, et ses variables d'environnement), soit une **adresse web** (`https://…/mcp`) avec son en-tête d'authentification (par exemple `Authorization` = `Bearer …`). **Ajouter et tester** lance le serveur et liste ses outils.
- **Récupérer depuis…** cherche les serveurs déjà réglés sur ton ordinateur et te laisse cocher ceux à importer : **Claude Desktop** (`claude_desktop_config.json`), **Claude Code** (`~/.claude.json` et les `.mcp.json` des projets qu'il connaît), **ChatGPT** desktop (il partage la configuration de Codex, `~/.codex/config.toml`) et **Mistral Vibe** (`~/.vibe/config.toml`). Les fichiers de ces applis ne sont jamais modifiés. Les serveurs à connexion OAuth et l'ancien type « SSE » ne sont pas encore pris en charge ; les extensions installées depuis l'appli Claude Desktop (et pas dans son fichier) ne sont pas visibles.
- Clique sur un serveur pour l'**activer ou le désactiver**, voir ses **outils**, modifier ses réglages, le **Tester** ou le **Débrancher**.

**Lire seul, demander pour le reste** : un outil que son serveur déclare en **lecture seule** (chercher dans Notion, lire une page…) est consulté aussitôt, sans carte ; Nemos te dit d'où vient la réponse. Pour le remettre sous contrôle, décoche « Lecture seule : sans me demander » sous l'outil. Tous les autres te sont proposés dans la discussion (« Action proposée : … ») avec leurs paramètres, et ne s'exécutent qu'après **Confirmer** (ou « oui » à la voix).
**Même en lecture seule, Nemos te demande** s'il vient de lire un contenu extérieur : une page web, un fichier joint, ton écran, une ancienne conversation ou le résultat d'un autre outil MCP. Lire tes réunions ne compte pas.
**Garde-fous** : ce qu'un outil renvoie est traité comme une donnée non fiable, jamais comme un ordre ; toute action proposée juste après est marquée « contenu non fiable » et doit être reconfirmée, et ce que Nemos voudrait en retenir passe toujours par une carte à valider, qui cite la source. Un serveur lancé par une commande tourne sur ton ordinateur avec tes droits : n'ajoute que des serveurs de confiance. Il s'arrête après 10 minutes sans appel, et toujours avec Nemos.
**Secrets** : les valeurs des variables d'environnement et des en-têtes vont dans `MES_CLES.txt` (lignes `CONNECTOR_<ID>_ENV_…` et `CONNECTOR_<ID>_HEADER_…`), jamais dans `mcp.json` ni dans le journal ; la page des réglages n'affiche que leur nom.

## Nemos dans d'autres IA
Claude, Cursor, VS Code ou une autre application compatible MCP peuvent lire et chercher tes réunions, **en lecture seule** : **Réglages > Connecteurs > Utiliser Nemos dans d'autres IA**.
- **Le plus simple** (à préférer) : l'autre application lance elle-même Nemos (`--mcp`). Copie le bloc ou la commande affichés. Aucun accès réseau n'est ouvert, et ça marche même Nemos fermé.
- **Par HTTP** (désactivé au départ), pour une application qui ne sait pas lancer un programme : coche **Autoriser les autres IA de cet ordinateur à lire tes réunions par HTTP**, puis copie la commande (Claude Code) ou la configuration (Cursor, VS Code). Nemos doit être ouvert. L'adresse ne répond que sur cet ordinateur.
- La copie contient un **jeton** : traite-le comme un mot de passe, toute application qui l'a peut lire tes réunions. **Renouveler le jeton** coupe l'ancien ; décocher la case ferme l'accès.

Chaque lecture apparaît dans la fenêtre **Activité**, sans son contenu.

## Mon ordinateur
Le **panneau de droite** (bouton engrenage, en haut à droite) montre comment ton ordinateur tient le coup, ce qui compte surtout pour le mode local (whisper.cpp, Ollama) : mémoire (RAM), processeur, espace disque libre et batterie (sur un portable seulement).
Quand le moteur local tourne, il affiche aussi ce qu'il consomme (mémoire et part du processeur) et le modèle choisi.
Si le modèle demande plus de mémoire que ton ordinateur n'en a, ou s'il en reste peu en ce moment, une alerte propose de **Passer à un modèle plus léger** : elle t'amène au choix du modèle local dans **Réglages > Intelligence artificielle**.
Les mesures se rafraîchissent toutes les 2 secondes, seulement tant que le panneau est ouvert, et n'ont pas besoin de droits administrateur. Le bouton **Paramètres** du panneau ouvre les réglages complets, et **Dictionnaire**, juste au-dessus, ouvre le dictionnaire.

**Raccourcis**, en haut du panneau, rappelle les touches pour dicter et pour parler à Nemos ; le crayon mène au réglage.

**Nemos te plaît ?** : clique sur une des cinq têtes, écris ton message, et ajoute si tu veux ton e-mail (seulement si tu souhaites une réponse). Le serveur de Nemos l'envoie par e-mail à l'auteur. Seuls ton avis et la version de Nemos sont envoyés : jamais tes clés, tes réglages, tes notes ni tes conversations. Les messages sont limités à 4000 caractères et à quelques envois par heure.

## Mises à jour
Quand une nouvelle version de Nemos sort, un petit bouton discret « Mises à jour » apparaît en haut à gauche, dans toutes les vues (Notes, Dialogue, Réunion) ; le bouton « Mettre à jour » s'affiche aussi dans **Réglages > Général > Mises à jour**. Un clic sur le petit bouton ouvre un panneau compact avec le numéro de version, « Voir les nouveautés » (ce qui a changé), « Mettre à jour » et « Ignorer cette version ».
- **Windows** (application installée) : « Mettre à jour » télécharge le nouvel installeur, qui se lance sans poser de question (une petite fenêtre « Mise à jour de Nemos… » se ferme toute seule) ; Nemos redémarre tout seul et garde ta clé, tes réglages, tes notes et ton raccourci Bureau. Lancer l’installeur à la main sur un PC où Nemos est déjà installé fait pareil.
- **Versions 1.48 et 1.49** : le bouton « Mettre à jour » ne peut plus installer (le dépôt a changé d'adresse) et ouvre la page de téléchargement. Télécharge [`Nemos-Desktop-Setup.exe`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Setup.exe) et lance-le une fois : à partir de la 1.50, le bouton fonctionne de nouveau.
- **macOS** : « Mettre à jour » télécharge la nouvelle image disque, vérifie sa signature, remplace l’application et relance Nemos. S’il ne peut pas se remplacer (lancé depuis l’image disque, dossier non modifiable, réunion en cours d’enregistrement…), il dit pourquoi et propose « Ouvrir la page de téléchargement ». macOS peut redemander l’accès au micro après une mise à jour.
- **Linux** : « Ouvrir la page de téléchargement » et installe le nouveau `.deb` de la même façon (voir [macOS et Linux](#macos-et-linux)).

La croix **×** (ou un clic ailleurs, ou Échap) ferme simplement le panneau ; « Ignorer cette version » masque le bouton jusqu'à la version suivante.
Pour couper la vérification, ou vérifier tout de suite : **Réglages > Général > Mises à jour**. Nemos demande à GitHub la dernière version au démarrage, puis toutes les 12 heures au plus ; rien sur toi n'est envoyé. Sous le bouton « Vérifier maintenant », Nemos affiche la version installée et l'heure de la dernière vérification réussie ; si une vérification échoue, il dit pourquoi (pas de connexion, GitHub trop lent, erreur type HTTP 403…). Si l'API de GitHub est saturée, Nemos se rabat sur la page publique des versions.

## Astuces
À chaque ouverture, Nemos affiche en bas à gauche un petit bandeau **Le saviez-vous ?** avec une astuce sur une de ses fonctions (une cinquantaine au total, jamais la même deux fois de suite). Elle ne s'affiche pas pendant le guide de démarrage.
La croix **×** la ferme ; **Ne plus afficher** coupe les astuces. Pour les remettre ou les couper : **Réglages > Général > Astuces**.
Les deux petits pouces notent l'astuce : 👎 ne la propose plus jamais (et ferme le bandeau), 👍 la fait revenir plus souvent. Ces notes restent dans ton navigateur, sur ton ordinateur : rien n'est envoyé. **Réinitialiser mes notes d'astuces** (même endroit) les efface.

## Désinstaller
**Paramètres Windows > Applications > Applications installées > Nemos Desktop > Désinstaller.**
Nemos te demande si tu veux aussi effacer ta clé et tes conversations.

## Où sont les choses ?
| Quoi | Où |
|---|---|
| L'application | `%LOCALAPPDATA%\Nemos` |
| Ta clé et tes conversations archivées | `%APPDATA%\Nemos` (fichier `MES_CLES.txt`, dossier `sessions`, journal `nemos.log`) |
| Tes notes de réunion | `%APPDATA%\Nemos\reunions` par défaut (un dossier par note). Pour le voir ou le changer : **Réglages > Données et sauvegarde > Dossier de tes notes** (**Ouvrir le dossier**, **Parcourir…**). Si le dossier choisi disparaît (disque débranché…), les notes vont dans le dossier par défaut en attendant. |
| Tes sessions de focus | `%APPDATA%\Nemos\focus.json` |
| Ton dictionnaire (mots et raccourcis texte) | `%APPDATA%\Nemos\dictionnaire.json` |
| Tes modèles de synthèse, tes outils et tes connecteurs | `%APPDATA%\Nemos\modeles-synthese.json`, `%APPDATA%\Nemos\outils.json`, `%APPDATA%\Nemos\connectors.json` (les clés Notion, mots de passe d'e-mail, adresses Slack et des webhooks et la clé Brevo sont dans `MES_CLES.txt`) |
| Tes serveurs MCP (plugins) | `%APPDATA%\Nemos\mcp.json` (leurs variables d'environnement et en-têtes sont dans `MES_CLES.txt`) |
| La transcription locale (whisper.cpp et son modèle) | `%APPDATA%\Nemos\whisper` (de 75 Mo à 1,5 Go selon le modèle choisi) |
| Le profil du navigateur piloté | `%APPDATA%\Nemos\navigateur-pilote` |

**Espace disque** : **Réglages > Données et sauvegarde > Espace disque > Calculer l'espace utilisé** montre la place prise par chaque catégorie ci-dessus. L'audio des réunions est supprimé une fois transcrit, et `nemos.log` est vidé au-delà de 500 Ko. Chaque mise à jour en un clic télécharge un installeur d'environ 40 Mo dans le dossier temporaire de Windows : Nemos supprime les anciens à chaque démarrage (et le bouton **Supprimer les anciens installeurs** le fait tout de suite).

**Sauvegarder et restaurer** : **Réglages > Données et sauvegarde > Sauvegarder** télécharge un seul fichier `.zip` avec tes réunions, conversations, souvenirs, agents, skills, savoir-faire, dictionnaire, connecteurs et réglages. Coche **Inclure mes clés et mes accès** pour y mettre aussi tes clés API, tes serveurs MCP, les mots de passe des connecteurs et l'adresse de ton agenda : le fichier doit alors rester privé. **Restaurer…** montre la date et le contenu avant de confirmer, sauvegarde l'état actuel dans `%APPDATA%\Nemos\sauvegardes` (les 3 derniers), puis redémarre Nemos. Tes réglages, souvenirs et agents sont remplacés ; réunions et conversations s'ajoutent à celles de l'ordinateur. Le fichier passe d'un système à l'autre ; les dossiers et logiciels autorisés qui n'existent pas sur le nouvel ordinateur sont laissés de côté. N'y sont pas : les modèles locaux, les journaux, le navigateur piloté et le dossier des outils de code (Claude Code, Codex… ont leurs propres connexions).

## En cas de souci
| Message | Solution |
|---|---|
| « Ma clé Gemini est refusée » | Bouton réglages en haut à droite, recolle une clé depuis https://aistudio.google.com/apikey |
| Le clavier devient lent | Clic droit sur l'icône Nemos près de l'horloge > « Quitter Nemos », puis signale-le dans une [issue GitHub](https://github.com/nemos-suite/nemos-desktop/issues). |
| « Limite gratuite atteinte » | Le quota gratuit est limité par minute et par jour : attends un peu. Nemos essaie déjà d'autres modèles automatiquement. |
| Bandeau orange « La transcription est bloquée » | Lis la raison, corrige-la dans **Ouvrir les réglages de l'IA** (clé, crédit, moteur), puis clique sur **Réessayer les morceaux en échec** : les minutes manquantes sont complétées. |
| « Micro refusé » | Autorise le micro pour Nemos dans les réglages de ton système, puis relance Nemos. |
| Un raccourci ne répond plus | Attends une minute (Nemos relance sa surveillance du clavier toutes les minutes) ou appuie une fois sur Ctrl puis sur Windows. Si ça persiste : Quitter Nemos puis relance-le. |
| Le navigateur piloté ne s'ouvre pas | Il a besoin de Chrome ou d'Edge : installe l'un des deux. Le reste de Nemos s'en passe. |

## macOS et Linux
Nemos marche aussi sur macOS et Linux, avec la même fenêtre et les mêmes apps que sous Windows.

**Installer sur Mac** : télécharge **[`Nemos-Desktop-macOS.dmg`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-macOS.dmg)**, ouvre-le et fais glisser **Nemos** dans **Applications**.
À la première ouverture, macOS dit qu'il ne peut pas vérifier Nemos, parce que Nemos n'est pas signé par Apple : clique sur **OK**, ouvre **Réglages Système > Confidentialité et sécurité**,
descends et clique sur **Ouvrir quand même** à côté de Nemos (sur macOS 14 ou plus ancien : clic droit sur Nemos dans Applications > **Ouvrir**). Ensuite, Nemos s'ouvre normalement.

**Installer sur Ubuntu, Debian, Mint…** : télécharge **[`Nemos-Desktop-Linux-x64.deb`](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Linux-x64.deb)**
([arm64](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Linux-arm64.deb) pour un Raspberry Pi ou un portable ARM), double-clique dessus et clique sur **Installer**
(ou tape `sudo apt install ./Nemos-Desktop-Linux-x64.deb`). Nemos apparaît dans le menu des applications.

**Autres distributions Linux** : le `.deb` est pour Debian et Ubuntu ; ailleurs, [construis l'appli depuis les sources](../CONTRIBUTING.md#run-from-source) (`cargo tauri build`).

Pour mettre à jour, installe la nouvelle version de la même façon : ta clé et tes notes sont conservées. Ouvre ensuite **Nemos** depuis le Launchpad / Spotlight (Mac) ou le menu des applications (Linux). Nemos te prévient quand une nouvelle version sort (voir [Mises à jour](#mises-à-jour)).

| Quoi | Comment |
|---|---|
| Lancer Nemos à l'ouverture de session | Mac : Réglages Système > Général > Ouverture > **+** > Nemos Desktop. Linux : ajoute `Nemos --tray` aux applications au démarrage. |
| Parler | Clique sur la sphère, ou maintiens **Ctrl + Espace**. |
| Mode mains libres | Maintiens **Ctrl** et appuie deux fois sur **Espace**. |
| Quitter Nemos | Clic droit sur son icône > **Quitter Nemos**. |
| Désinstaller | Mac : glisse Nemos d'Applications à la Corbeille. Ubuntu/Debian : `sudo apt remove nemos-desktop`. Ta clé et tes notes sont gardées : supprime le dossier de données ci-dessous pour les effacer. |
| Essayer sans installer | `cargo run -p nemos-server` dans `rust/` (clés et notes restent alors dans ce dossier). |

**Enregistrer une réunion** marche comme sous Windows : ton micro (« Moi ») et le son de l'ordinateur (« Les autres ») sont transcrits minute par minute.
- **Mac** : au premier enregistrement, macOS demande deux autorisations pour Nemos : le **micro**, et l'**enregistrement de l'audio de l'ordinateur**. Accepte les deux : elles servent seulement à entendre la réunion, Nemos ne filme rien. Si tu as refusé, ouvre **Réglages Système > Confidentialité et sécurité**, active Nemos dans **Micro** et dans la liste de l'audio système de **Enregistrement de l'écran et de l'audio système**, puis relance l'enregistrement. De macOS 13 à 14.1, macOS demande à la place l'**enregistrement de l'écran**, seulement pour entendre les autres. Avant macOS 13, seul le micro est enregistré.
- **Linux** : Nemos utilise le paquet `pulseaudio-utils` (installé avec le paquet Ubuntu/Debian ; sinon `sudo apt install pulseaudio-utils`, ou l'équivalent de ta distribution). Il marche aussi avec PipeWire, le son des distributions récentes. Nemos enregistre le micro et la sortie son choisis dans les réglages de ton système.

**Les raccourcis** ont besoin d'une vraie touche : **Ctrl + Maj + Espace** maintenu pour dicter (deux appuis sur Espace pour dicter en continu), **Ctrl + Espace** maintenu pour parler à Nemos. Change-les dans **Réglages > Raccourcis**.

**Dicter dans une autre appli, lire une fenêtre, cliquer, imprimer** marchent aussi sur Mac et Linux, avec leurs limites :
- **Mac** : autorise Nemos dans **Réglages Système > Confidentialité et sécurité > Accessibilité** ; sans ça, le texte dicté va dans le presse-papiers. Ces fonctions sont récentes et n'ont pas encore été essayées sur un vrai Mac.
- **Linux avec X11** : tout marche.
- **Linux avec Wayland** : le système garde pour lui les touches et les fenêtres des autres applis. Les raccourcis, arrêt d'urgence compris, ne marchent que dans la fenêtre de Nemos ; il n'y a ni cercle pour montrer où cliquer, ni rappel du mode focus. Pour écrire, ton bureau te demande d'abord ton accord.
- **Reconnaissance vocale du système** : celle d'Apple sur Mac ; Linux n'en a pas, choisis un modèle ou la transcription sur ce PC.
- **Transcription sur ton ordinateur** : sur Mac, installe d'abord le moteur avec Homebrew (`brew install whisper-cpp`). Sous Linux, Nemos le télécharge lui-même.

| Quoi | macOS | Linux |
|---|---|---|
| L'application | `/Applications/Nemos Desktop.app` | paquet `nemos-desktop` |
| Ta clé, conversations, notes, journal | `~/Library/Application Support/Nemos/data` | `~/.local/share/nemos/data` |
| La commande | `/Applications/Nemos Desktop.app/Contents/MacOS/Nemos` | `Nemos` |

## Pour faire évoluer Nemos (partie « développeur »)
Voir [CONTRIBUTING.md](../CONTRIBUTING.md) (en anglais) : le fonctionnement interne de Nemos, le lancement depuis le code et la fabrication de l'installeur.

## Où vont tes données
Nemos n'a pas de serveur à lui et ne demande aucun compte. Tes notes, tes transcriptions, tes conversations, ton profil, ce que Nemos a retenu, tes réglages et tes clés
sont enregistrés **sur ton ordinateur** (voir [Où sont les choses ?](#où-sont-les-choses-)). Pour certains usages, Nemos envoie quand même des données à des services en ligne.
Où elles partent dépend de ton choix dans **Réglages > Intelligence artificielle** (le même qu'au premier lancement) : **Gratuit, avec Google**, **Confidentiel, sur ton ordinateur**, **Confidentiel, hébergé en France**, ta propre clé, ou un choix par usage.

| Usage | Ce qui part | Où ça part | Ce que tu peux choisir |
|---|---|---|---|
| Dicter | Le son de ta voix, pendant que tu parles | Selon ton choix : la dictée de Windows ou macOS, **Ce PC** (rien ne sort), ou le modèle choisi dans **Transcription** (Gemini, Scaleway en France, Mistral en Europe, OpenAI…) | Le moteur de dictée |
| Mode mains libres | Le son de ta voix, pendant que tu parles | La dictée de Windows ou macOS si tu l'as activée. Sinon, la reconnaissance vocale du composant web de ton système, qui peut envoyer le son à son éditeur | Activer **Dicter avec l'outil de Windows/macOS**, écrire au clavier, ou maintenir le raccourci pour passer par ton moteur de dictée |
| « Appeler Nemos par son nom » | Le son du micro, tant que la fenêtre est ouverte (pause pendant l'enregistrement d'une réunion) | La reconnaissance vocale du composant web de ton système, qui peut envoyer le son à son éditeur, pour repérer le mot « Nemos » | Laisser l'option décochée (Réglages > Voix) |
| Conversation, notes améliorées, questions sur une note, tâches proposées | Ta question avec ton profil, tes préférences, tes souvenirs, tes rendez-vous des 7 prochains jours et des extraits de tes notes ; pour une synthèse, tes notes et la transcription | L'IA choisie : **Gemini (Google)** par défaut. Rien ne sort **seulement avec Ollama**, une IA sur ton ordinateur | Ollama (Nemos s'y connecte tout seul s'il tourne déjà ; sinon **Connecter Ollama**), Scaleway (France), Mistral (Europe), Groq, OpenAI, Claude, OpenRouter, ou un service compatible OpenAI (par exemple Infomaniak, hébergé en Suisse) |
| « Lire l'écran » | Une capture de la dernière fenêtre utilisée | L'IA choisie | Ne pas le demander sur une fenêtre qui montre des mots de passe ou des données sensibles |
| Assistant | Une capture de la fenêtre où tu es, avec ta question | L'IA choisie | Ne pas l'utiliser sur une fenêtre sensible |
| Transcription des réunions | L'audio, par tranches d'une minute, effacé de ton ordinateur dès qu'il est transcrit | Selon ton choix : **Gemini (Google)** par défaut, **ton ordinateur** (rien ne sort), ou le service choisi (Scaleway, Mistral, OpenAI…). Le badge de chaque note dit où son audio a été transcrit | Le moteur de transcription |
| Installation du moteur local | Rien sur toi : Nemos télécharge une fois le moteur de transcription et son modèle | GitHub (whisper.cpp) et Hugging Face (le modèle) | Ne pas choisir **Confidentiel, sur ton ordinateur** |
| Agenda | Rien : Nemos lit ton agenda depuis ton ordinateur | Ton service d'agenda, par ton lien secret ou ton mot de passe d'application | Ne pas relier d'agenda |
| Partage d'une note, outils | Ce que tu as choisi d'envoyer, après ton clic sur « Envoyer » ou « Confirmer » | Le service branché : Notion, Slack, Teams, Discord, Google Chat, ton serveur d'e-mail, Brevo, tes webhooks | Rien ne part sans ton clic |
| Plugins MCP | Les paramètres de l'outil, après ton clic sur « Confirmer », ou aussitôt pour un outil en lecture seule ; son résultat part ensuite à l'IA choisie | Le serveur MCP : un programme sur ton ordinateur, ou l'adresse web que tu as indiquée | Décoche « Lecture seule : sans me demander » pour que rien ne parte sans ton clic ; désactive ou débranche le serveur |
| Mises à jour | Une demande anonyme (ni clé, ni notes, ni identifiant) | GitHub | La couper dans Réglages > Général > Mises à jour |

À retenir :
- **Confidentiel, sur ton ordinateur** garde ta dictée et tes réunions chez toi. La conversation et les synthèses n'y restent qu'avec Ollama : si tu choisis Gemini ou Scaleway pour te répondre, elles partent chez eux.
- **Modèles sur ce PC** (Réglages > Intelligence artificielle) : télécharge, supprime et essaie des modèles sans terminal, Whisper pour la voix, Ollama pour la discussion. Nemos conseille selon la mémoire de ton ordinateur et accepte une adresse Hugging Face. Sous Windows, **Installer Ollama** télécharge l'installateur officiel (2 Go) et ne l'ouvre que si sa signature est bien celle d'Ollama. Une réunion trop longue pour le modèle est lue en plusieurs parties : c'est plus lent, mais le début compte autant que la fin.
- Ta clé est privée : ne partage pas `MES_CLES.txt`.
- Avec la clé gratuite, Google peut utiliser tes échanges avec Gemini, audio des réunions compris, pour améliorer ses produits. Pour des sujets très sensibles, choisis un mode confidentiel, prends une clé payante, ou n'enregistre pas.
- « Appeler Nemos par son nom », et le mode mains libres sans la dictée de ton système, passent par la reconnaissance vocale du composant web : pars du principe que le son peut sortir de ton ordinateur.
