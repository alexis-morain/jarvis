<div align="center">

<img src="docs/screenshots/sphere.png" alt="Nemos" width="160">

# Nemos Desktop

### Ton IA, tes données, tes règles.

L'assistant personnel et le preneur de notes de réunion qui remplacent les apps d'IA qui n'ont aucune raison de ranger ta vie sur leur cloud.<br>
Gratuit et open source, c'est l'alternative à Granola, à Skydive (OpenAI) et à Duet. Aucun compte à créer : viens avec tes clés d'API, ton abonnement Claude ou ChatGPT, ou un modèle qui tourne chez toi.

<a href="https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Setup.exe"><img src="https://img.shields.io/badge/%E2%AC%87%20Windows-6c3fe8?style=for-the-badge" alt="Télécharger pour Windows" height="44"></a>&nbsp;<a href="https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-macOS.dmg"><img src="https://img.shields.io/badge/%E2%AC%87%20macOS-6c3fe8?style=for-the-badge" alt="Télécharger pour macOS" height="44"></a>&nbsp;<a href="https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Linux-x64.deb"><img src="https://img.shields.io/badge/%E2%AC%87%20Linux-6c3fe8?style=for-the-badge" alt="Télécharger pour Linux (Ubuntu, Debian, Mint)" height="44"></a>

<a href="https://github.com/nemos-suite/nemos-desktop/releases/latest"><img src="https://img.shields.io/github/v/release/nemos-suite/nemos-desktop?color=6c3fe8&label=version" alt="Dernière version"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-6c3fe8" alt="Licence MIT"></a>
<img src="https://img.shields.io/badge/donn%C3%A9es-sur%20ton%20disque-2ea44f" alt="Données sur ton disque">

[Les six apps](#six-apps-sur-ton-ordinateur) · [Démarrer](#démarrer) · [Où vont tes données](#où-vont-tes-données) · [La suite Nemos](#la-suite-nemos) · [Questions](#questions) · [Site](https://nemos-suite.com) · [Read in English](README.md)

</div>

<p align="center">
  <img src="docs/screenshots/fr/home.png" width="760" alt="L'accueil : les six apps (Réunion, Dialogue, Focus, Assistant, Dictée, Code) et les agents">
</p>

## Pourquoi en local ?

Avec la plupart des outils d'IA, tes réunions clients et ce que tu dictes dans la journée finissent sur les serveurs d'une poignée de grands groupes, dans un compte que tu ne contrôles pas. Le jour où l'un d'eux change ses prix ou ses conditions, ton historique est chez lui.

Nemos range tout sur ton disque et te laisse choisir qui réfléchit : un modèle sur ton PC avec Ollama, un hébergeur français comme Scaleway, Mistral, OpenAI, Anthropic, ou Gemini si tu veux commencer sans payer. Tu peux changer d'avis demain, tes notes et tes souvenirs ne bougent pas.

Depuis la version 1.61, l'application est écrite en Rust et n'a plus besoin de Chrome pour s'afficher.

## Six apps, sur ton ordinateur

| App | Ce qu'elle fait | À la place de |
|---|---|---|
| **Réunion** | Écoute ta visio depuis ton ordinateur (ou la table, en présentiel), sépare ta voix de celle des autres et complète tes notes à la fin. Aucun bot ne rejoint l'appel. | Granola, Otter, Fireflies |
| **Assistant** | Regarde la fenêtre où tu travailles pour t'aider à répondre ou à rédiger. Si tu actives le contrôle de l'ordinateur, Nemos ouvre aussi tes applis, remplit des champs et clique sur les boutons. | Skydive, Duet |
| **Dictée** | Maintiens un raccourci (Ctrl + Windows sous Windows) dans n'importe quelle appli et parle ; le texte arrive nettoyé de ses « euh ». | Wispr Flow |
| **Dialogue** | Le chat, à l'écrit ou à la voix. Il peut consulter tes réunions, ton agenda et les outils que tu as branchés. | ChatGPT, Claude |
| **Code** | Pilote Claude Code, Codex, OpenCode, Vibe ou Antigravity dans tes dossiers, avec un vrai terminal. | Jongler entre trois fenêtres |
| **Focus** | Découpe ta tâche en petites étapes et lance le chrono. | Un minuteur et un post-it |

Chaque app a son usage, et tu peux très bien n'en ouvrir qu'une. Elles partagent les services que tu branches une seule fois : Notion, Slack, Teams, Discord, Google Chat, Brevo, ta messagerie, Google Agenda. Pour tout le reste, il y a les webhooks et les plugins MCP, que Nemos sait récupérer depuis Claude Desktop, Claude Code, ChatGPT ou Mistral Vibe.

Tu peux aussi créer tes agents, chacun avec son rôle et ses outils.

## Réunion, sans bot dans l'appel

La plupart des outils de notes envoient un robot dans la visio, et tout le monde voit « Assistant de prise de notes a rejoint la réunion ». Nemos écoute ce que tu entends déjà : ton micro pour toi, le son de ton PC pour les autres. Ça marche donc avec Zoom, Meet, Teams, un appel WhatsApp, et autour d'une vraie table avec le seul micro de ton portable.

Pendant la réunion, note trois mots si tu veux. Quand tu raccroches, **Améliorer mes notes** remplit le compte rendu : ce que tu as écrit reste en foncé, ce que l'IA ajoute depuis la transcription apparaît en gris.

<p align="center">
  <img src="docs/screenshots/fr/note.png" width="760" alt="Notes de réunion améliorées : ce que tu as écrit reste foncé, ce que l'IA ajoute est en gris">
</p>

<table>
<tr>
<td width="50%"><img src="docs/screenshots/fr/transcript.png" alt="Transcription d'une réunion"><br>La transcription, à fouiller ou à interroger.</td>
<td width="50%"><img src="docs/screenshots/fr/chat.png" alt="Réponse à une question sur la réunion du matin"><br>« On a décidé quoi avec l'Atelier Lumen ? », posé dans Dialogue le lendemain.</td>
</tr>
</table>

Tu choisis le modèle de compte rendu (point client, séance de coaching, entretien découverte, ou le tien), puis tu l'envoies vers Notion, Slack, Teams ou par mail.

Comme personne ne voit de robot dans la liste des participants, c'est à toi de prévenir : dis au début que tu prends des notes avec Nemos, et demande si ça va. Dans beaucoup de pays c'est obligatoire, et partout c'est la moindre des politesses.

<details>
<summary><b>Une idée pour les coachs : réutiliser les mots de tes clients</b></summary>

<br>

Imagine Camille, coach. Son modèle de compte rendu a une rubrique « Verbatims », où Nemos relève à chaque séance les mots exacts de sa cliente. En fin de mois, elle demande dans Dialogue : « Quels mots mes clientes utilisent pour parler de leur manque de confiance ? » Elle récupère leurs formulations, et ses posts LinkedIn parlent comme ses clientes plutôt que comme un manuel de coaching.

Garde les verbatims anonymes, et demande l'accord avant de citer quelqu'un.

</details>

## Un assistant qui demande avant d'agir

Le contrôle de l'ordinateur est coupé tant que tu ne l'actives pas, et au départ Nemos te demande ton accord pour chaque action. Il ne touche qu'aux applis et aux dossiers que tu as autorisés, jamais aux mots de passe, aux paiements ni aux installations. **Ctrl + Alt + Échap** arrête tout.

Tu peux ensuite lui lâcher la bride, action par action. L'écran Activité garde 90 jours de ce qu'il a fait.

## Démarrer

Télécharge l'application avec le bouton de ton système, puis laisse-toi guider : langue (il y en a 12), modèles, micro et raccourcis. Gemini est proposé en premier parce qu'il est gratuit avec un compte Google ; un abonnement Claude ou ChatGPT déjà connecté sur ton ordinateur marche aussi. Commence ensuite par Réunion à ton prochain rendez-vous, ou par Dictée si tu veux juste essayer.

Petit avertissement : l'application n'est pas encore signée, donc Windows et macOS te mettent en garde au premier lancement.

<details>
<summary><b>Passer les avertissements, et ce qui change sur Mac et Linux</b></summary>

<br>

- **Windows** : clique sur **Installer**. Si Windows dit qu'il a protégé ton PC, clique sur **Informations complémentaires**, puis **Exécuter quand même**.
- **Mac** : glisse **Nemos Desktop** dans **Applications** et ouvre-le. Quand macOS dit qu'il ne peut pas le vérifier, clique sur **OK**, ouvre **Réglages Système > Confidentialité et sécurité** et clique sur **Ouvrir quand même** (sur macOS 14 ou avant : clic droit sur Nemos Desktop, puis **Ouvrir**).
- **Linux** (Ubuntu, Debian, Mint) : double-clique sur le fichier et clique sur **Installer**, ou tape `sudo apt install ./Nemos-Desktop-Linux-x64.deb`. Pour un Raspberry Pi ou un portable ARM, prends le [paquet arm64](https://github.com/nemos-suite/nemos-desktop/releases/latest/download/Nemos-Desktop-Linux-arm64.deb).
- **Autres Linux** (Fedora, Arch) : [construis l'application depuis les sources](CONTRIBUTING.md#run-from-source).

Windows est le système le mieux rodé. Sur Mac, les raccourcis, la dictée dans les autres applis et le contrôle de l'ordinateur sont arrivés récemment et je n'ai pas de Mac pour les essayer : [dis-moi ce qui coince](https://github.com/nemos-suite/nemos-desktop/issues/new/choose). Sous Linux avec Wayland, les raccourcis ne marchent que dans la fenêtre de l'application.

Le pas à pas complet est dans le [guide d'utilisation](docs/user-guide-fr.md).

</details>

## Où vont tes données

Tes notes, transcriptions, conversations, souvenirs et clés restent sur ton ordinateur. Nemos n'a pas de serveur qui les reçoit.

Ce qui sort, c'est ce que tu envoies à l'IA que tu as choisie. Avec une clé Gemini gratuite, Google peut s'en servir pour améliorer ses produits ; pour une réunion confidentielle, choisis autre chose.

Pour tout garder chez toi, prends **Ce PC** pour la transcription et **Ollama** pour la conversation. Il faut un ordinateur assez récent, et les réponses seront plus lentes qu'en ligne.

<details>
<summary><b>Le détail, usage par usage</b></summary>

<br>

| Quand tu… | Ce qui part | Où ça part | Pour que rien ne sorte |
|---|---|---|---|
| **Dictes** | Le son de ta voix | Le modèle choisi dans **Pour t'écouter** | **Ce PC**, ou l'outil de dictée de Windows ou macOS |
| **Enregistres une réunion** | L'audio, effacé de ton ordinateur dès qu'il est transcrit | Le modèle choisi ; chaque note indique lequel a servi | **Ce PC** |
| **Discutes, améliores tes notes, interroges une réunion** | Ta question avec ton profil, tes souvenirs, tes rendez-vous et des extraits de tes notes ; pour un compte rendu, tes notes et la transcription | L'IA choisie | **Ollama**, ou un autre modèle qui tourne sur ton ordinateur |
| **Montres une fenêtre à l'Assistant** | Une capture de cette fenêtre, avec ta question | L'IA choisie | Un modèle local capable de lire les images |
| **Utilises un plugin MCP** | Les paramètres de l'outil ; son résultat part ensuite à l'IA choisie | Le serveur MCP que tu as ajouté | Un serveur MCP local |
| **Relies ton agenda** | Rien : Nemos le lit | Google Agenda, par ton lien secret iCal | Ne pas le relier |
| **Partages une note** | Ce que tu as choisi d'envoyer | Le service que tu as branché | Ne pas cliquer sur **Envoyer** |

L'application demande aussi à GitHub, sans rien dire de toi, s'il existe une mise à jour. Tu peux couper ça dans **Réglages > Général**.

</details>

## Combien ça coûte

L'application est gratuite, sans version bridée. Tu ne paies que l'IA que tu branches, si elle est payante, et tu la paies directement à son fournisseur.

<details>
<summary><b>Le prix d'une heure de réunion, par fournisseur</b></summary>

<br>

Montants en dollars, relevés en décembre 2026 aux adresses publiques de chaque
fournisseur ([Gemini](https://ai.google.dev/gemini-api/docs/pricing), [Groq](https://console.groq.com/docs/models), [Mistral](https://mistral.ai/pricing/api/),
[OpenAI](https://developers.openai.com/api/docs/pricing), [Claude](https://claude.com/pricing), [ChatGPT](https://chatgpt.com/pricing/)) ; les tarifs bougent souvent, vérifie avant de t'y fier.

| Fournisseur | 1 h de réunion | Une journée de dialogue |
|---|---|---|
| Gemini, clé gratuite | 0 $ (dans les quotas) | 0 $ (dans les quotas) |
| Gemini, clé payante (`gemini-3.8-flash`) | ≈ 0,10 $ | ≈ 0,08 $ |
| Groq (`whisper-large-v3-turbo` + `gpt-oss-120b`) | ≈ 0,04 $ | ≈ 0,01 $ |
| Mistral (Voxtral + Small 4) | ≈ 0,21 $ | ≈ 0,01 $ |
| OpenAI (`whisper-1` + GPT-6 Luna) | ≈ 0,37 $ | ≈ 0,01 $ |
| Claude, clé API (Sonnet 5.5, transcription via Groq) | ≈ 0,09 $ | ≈ 0,20 $ |
| Abonnement Claude Pro ou ChatGPT Plus (≈ 20 $/mois) | 0 $ par appel, dans les limites d'usage | idem |
| Ollama ou Ce PC | 0 $ + électricité | 0 $ + électricité |

**Les hypothèses** : une réunion d'une heure = une heure d'audio transcrit + un résumé (environ 15 000 tokens lus, 2 000 écrits) ; une journée de dialogue = 30 échanges
(environ 50 000 tokens lus, 10 000 écrits) ; l'audio compte environ 32 tokens par seconde chez Gemini (une heure ≈ 115 000 tokens). Le tarif Gemini payant est le tarif
d'introduction de `gemini-3.8-flash` (0,75 $ / 3,75 $ le million de tokens), double à partir de janvier 2027. Groq transcrit gratuitement dans la limite de ses quotas
quotidiens. Claude ne transcrit pas l'audio : la transcription passe par un autre service (Groq ici, 0,04 $). Les abonnements se paient au mois : utilisés tous les
jours, ils reviennent à ≈ 0,65 $ par jour. Sur ton ordinateur (Ollama pour répondre, Ce PC pour transcrire), l'électricité d'une heure de transcription revient à
≈ 0,05–0,10 $ (0,3 kWh) ; le prix de l'ordinateur n'est pas compté. Les quotas gratuits et les modèles par défaut évoluent : Nemos en utilise d'autres si l'un
atteint sa limite.

</details>

## La suite Nemos

Nemos Desktop est le premier morceau d'une suite plus large, et le seul que tu peux installer aujourd'hui. Memory (ton second cerveau), Cloud (facultatif et auto-hébergeable) et Mobile sont prévus ; la [page de l'organisation](https://github.com/nemos-suite) dit où en est chacun. La règle qui ne changera pas : Desktop marche sans Cloud.

## Questions

**C'est vraiment gratuit ?**
Oui. La clé Gemini gratuite a quand même ses limites et ses jours de surcharge : si elle cale en pleine réunion, Nemos garde l'audio et reprend la transcription plus tard, ou passe au modèle suivant de ta liste.

**Mon abonnement Claude ou ChatGPT suffit ?**
Pour discuter et résumer, oui, à condition d'avoir Claude Code ou Codex connecté sur ton ordinateur. Avec l'abonnement Claude, une réponse peut prendre plus de dix secondes, c'est [un chantier ouvert](https://github.com/nemos-suite/nemos-desktop/issues/574). Pour transcrire, il te faut un autre modèle ou **Ce PC**.

**J'utilisais Jarvis, je dois faire quelque chose ?**
Installe Nemos Desktop : il remplace Jarvis et retrouve tes notes, tes réglages et tes clés. Le dossier de données garde son ancien nom (`Jarvis`), c'est normal. Sur Mac, mets l'ancienne application à la Corbeille toi-même.

**Il faut savoir coder ?**
Non. Si tu es curieux de voir comment c'est fait, [CONTRIBUTING.md](CONTRIBUTING.md) t'attend ; [ROADMAP.md](ROADMAP.md) dit par où commencer et [GOVERNANCE.md](GOVERNANCE.md) qui décide de quoi.

**Quelque chose ne marche pas ?**
[Ouvre une issue](https://github.com/nemos-suite/nemos-desktop/issues/new/choose) en racontant ce qui s'est passé.

## Soutenir Nemos

Je construis Nemos sur mon temps libre, d'abord pour m'en servir moi-même, et je le partage comme un commun numérique. S'il te fait gagner du temps, tu peux laisser un [don à prix libre](docs/funding.md). Une étoile sur GitHub ou un mot à un collègue aide autant.

---

<sub>[Licence MIT](LICENSE) · Icônes [Lucide](https://lucide.dev) (ISC) · Signature de code gratuite par [SignPath.io](https://about.signpath.io/), certificat de la [SignPath Foundation](https://signpath.org/) (en cours de mise en place), voir la [politique de signature](docs/code-signing-policy.md).</sub>
