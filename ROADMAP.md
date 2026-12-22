# Roadmap

*Ce que le projet fait ensuite, et comment aider cette semaine. Le comment : [CONTRIBUTING.md](CONTRIBUTING.md). Les rôles : [GOVERNANCE.md](GOVERNANCE.md).*

Les états sont rafraîchis à chaque commit `chore(release)` : cinq minutes, les liens font le reste. Pas de dates : le projet avance au rythme du temps libre.
Les issues marquées `wontfix` sont des choix assumés, elles n'apparaissent pas ici.

## Où va Nemos

Nemos Desktop est le premier outil d'une suite. **Existant** : les six apps, les agents, les connecteurs et plugins MCP, une mémoire que tu peux relire et corriger. **Prévu, pas commencé** :

- **Studio**, dans Desktop : créer des documents, des présentations, des sites et des mini-apps.
- **Nemos Memory** : le second cerveau, indépendant des modèles d'IA.
- **Nemos Cloud** : tâches programmées, sauvegarde, synchronisation et publication des mini-apps. Facultatif et auto-hébergeable.
- **Nemos Mobile** : l'assistant et la mémoire sur le téléphone.

Desktop marchera toujours sans Cloud.

## Sorti

Le détail est dans les [releases](https://github.com/nemos-suite/nemos-desktop/releases).

- 1.63 : modèles de voix et texte en direct au choix, plusieurs comptes par fournisseur (#625).
- 1.62 : raccourcis, dictée et contrôle de l'ordinateur sur Mac et Linux (#627).
- 1.61 : application réécrite en Rust, sans Chrome ni Node (#600).

## À tester

Besoin de vraies machines et de vraies réunions, c'est là que les essais aident le plus :

- Nemos Desktop sur un vrai Mac : raccourcis, dictée, contrôle de l'ordinateur (#627).
- La frappe dans une autre appli sous Linux avec Wayland (#627).

## Comment aider cette semaine

- [Mesures de latence publiques et reproductibles](https://github.com/nemos-suite/nemos-desktop/issues/580) (#580) : des mesures et un script, sans toucher au code de l'app.
- [Tableau comparatif avec les notakers à bot](https://github.com/nemos-suite/nemos-desktop/issues/583) (#583).
- [Vidéo de démo de 30 à 45 s sous-titrée](https://github.com/nemos-suite/nemos-desktop/issues/584) (#584).
- [Abonnement Claude : 11 à 18 s par réponse](https://github.com/nemos-suite/nemos-desktop/issues/574) (#574), côté Rust.

Prends une issue, dis dans un commentaire que tu la prends, et suis [CONTRIBUTING.md](CONTRIBUTING.md) pour le reste.
