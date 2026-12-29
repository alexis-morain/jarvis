# Tes données et les risques

Pour signaler une faille : [SECURITY.md](../SECURITY.md). English: [security.md](security.md).

## Quelles données, et où elles vont

Nemos tourne sur ton ordinateur, sans compte ni serveur à lui, sans télémétrie. Ses fichiers sont dans `%APPDATA%\Nemos` (Windows), `~/Library/Application Support/Nemos/data` (macOS) ou `~/.local/share/nemos/data` (Linux).

| Donnée | Sur ton ordinateur | Ce qui peut en sortir |
|---|---|---|
| Voix (dictée, dialogue) | Pas gardée | Vers le modèle choisi ; rien avec la dictée de Windows ou la transcription sur ce PC. La dictée de macOS peut passer par les serveurs d'Apple, sauf avec « Garder la dictée sur ce Mac » (Réglages > Usage des modèles), possible pour les langues installées sur le Mac ; le Live de l'Assistant garde son propre service. Le mot « Nemos » avec la phrase qui le suit, et les mains libres sans la dictée du système, passent par la reconnaissance vocale du composant web, qui peut envoyer le son à son éditeur |
| Réunions | Notes et transcription ; l'audio est supprimé une fois transcrit | L'audio vers le service de transcription choisi, le texte vers l'IA choisie pour les synthèses et les questions |
| Conversations, souvenirs, profil, agenda | Fichiers lisibles | Vers l'IA choisie, avec tes questions ; rien avec une IA locale (Ollama, LM Studio…) |
| Écran, fenêtre, fichiers joints | Pas gardés | Vers l'IA choisie, seulement quand tu le demandes |
| Clés API et mots de passe | `MES_CLES.txt`, **non chiffré** | Vers le service concerné seulement ; jamais dans la page ni dans les journaux |
| Signalement (drapeau en haut des apps) | Rien de plus | Seulement quand tu l'envoies : ton message, la version, ton e-mail si tu le donnes, et la conversation affichée dans le formulaire, sauf si tu la retires. Le tout arrive par e-mail à l'équipe de Nemos |
| Telegram, si tu relies un bot | Le jeton dans `MES_CLES.txt`, ton identifiant dans `telegram.json` | Tes questions et les réponses de Nemos, extraits de réunion compris, passent par les serveurs de Telegram. Un seul téléphone est écouté, et Nemos ne fait que lire et répondre |
| Sauvegarde `.zip` | Là où tu l'enregistres, **non chiffrée** ; clés et accès dedans seulement si tu coches la case | Nulle part |

Avec une clé Gemini gratuite, Google peut utiliser ce qu'il reçoit pour améliorer ses produits. Usage par usage : [politique de confidentialité](https://nemos-suite.com/confidentialite.html).

## Les protections

- Le serveur n'écoute que sur ton ordinateur (`127.0.0.1`) et refuse les demandes venant d'un autre site.
- D'autres IA peuvent lire tes réunions (lecture seule) si tu les branches. Par défaut, elles lancent Nemos elles-mêmes, sans accès réseau. L'option HTTP (`http://127.0.0.1:47821/mcp`) est désactivée au départ ; activée, elle exige un jeton de 256 bits rangé dans `MES_CLES.txt`, refuse les pages web, et ce jeton ne donne accès à rien d'autre. Toute application qui l'a peut lire tes réunions : renouvelle-le dans Réglages > Connecteurs en cas de doute.
- Les contenus extérieurs (page web, fenêtre, fichier, réunion, résultat MCP) sont donnés à l'IA comme des données, jamais comme des ordres. Après les avoir lus, Nemos redemande ton accord pour agir sur l'ordinateur.
- Un service connecté agit selon le niveau choisi pour chaque outil dans Réglages > Connecteurs : toujours autoriser, demander sauf en accès complet, toujours demander, bloquer. Au départ, ce qui modifie quelque chose est demandé. « Toujours autoriser » vaut même après la lecture d'un contenu extérieur, aux risques de l'utilisateur.
- Le contrôle de l'ordinateur est activé au départ, et chaque action attend ton accord. Il se limite aux dossiers et applications que tu autorises. Lire la fenêtre active, le presse-papiers ou un dossier autorisé ne demande rien : ce qui est lu part à l'IA que tu utilises. Pour tout couper : Réglages > Créateurs et plugins. Ce qu'il fait est noté dans `actions.log` et dans la fenêtre **Activité** (Réglages > Données et sauvegarde), sans le contenu des messages ni tes clés, pendant 90 jours.
- Aucune dépendance npm. Le dépôt est surveillé par GitHub : clés publiées par erreur, dépendances, analyse du code.

## Les risques qui restent

- **Accès à ta session** : toute personne ou tout programme qui ouvre ta session peut lire tes fichiers Nemos, clés comprises. Chiffre ton disque et verrouille ta session.
- **Textes piégés** : une page ou un document peut contenir des instructions cachées pour l'IA. Les protections réduisent ce risque sans l'annuler : lis les cartes avant de confirmer.
- **Autorisation « tout autoriser »** : les commandes partent alors sans carte. À réserver à ceux qui savent ce qu'ils font.
- **Serveurs MCP et outils de code** : ce sont des programmes tiers, avec les droits de ton compte. N'ajoute que ceux en qui tu as confiance. Dans l'app Code, ils tournent dans un vrai terminal : seule la page de Nemos peut y écrire, et ce qui s'y affiche n'est jamais enregistré.
- **Installateurs** : ceux de Windows et de macOS peuvent afficher un avertissement de signature. Télécharge-les seulement depuis la page des versions de GitHub.
- **Enregistrement** : c'est à toi de prévenir les participants et d'avoir leur accord.
