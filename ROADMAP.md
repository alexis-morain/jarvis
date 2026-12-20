# Roadmap

*Ce que le projet fait ensuite, et comment aider cette semaine. Le comment : [CONTRIBUTING.md](CONTRIBUTING.md). Les rôles : [GOVERNANCE.md](GOVERNANCE.md).*

Les états sont rafraîchis à chaque commit `chore(release)` : cinq minutes, les liens font le reste. Pas de dates : le projet avance au rythme du temps libre.
Les issues marquées `wontfix` sont des choix assumés, elles n'apparaissent pas ici.

## Sorti

Dernière version : [1.59.0](https://github.com/jarvis-la-suite/jarvis/releases/latest) (liste complète dans les releases).

- IA : choisir un abonnement Claude ou ChatGPT comme fournisseur (#565).
- App Code : le terminal, les harnais, les fiches de session (#549, #554, #559 — corrigés en 1.57 à 1.58.1).

## Fusionné, en attente de release

Rien pour l'instant : `dev` est revenu dans la 1.59.0.

**PR ouvertes, en revue** (une par issue, empilées, à fusionner dans l'ordre) :

- #589 — checksums SHA-256 dans chaque release (#586)
- #590 — Claude Code allégé pour l'abonnement Claude, durée des réponses du Dialogue (étape 1 de #574)
- #591 — llms.txt, sitemap.xml et robots.txt du site (#582)
- #592 — tableau « Combien ça coûte ? » par fournisseur (#581)
- #593 — GOVERNANCE.md : rôles et chemin mainteneur (#588)
- #594 — cette roadmap (#587)

## À tester

Besoin de vraies machines et de vraies réunions — c'est là que les essais aident le plus :

- App Code : essais réels du terminal sur Windows et Mac, dictée comprise (#552).
- Abonnement Claude : vérifier chez soi la connexion et la lecture des pièces jointes après le Claude Code allégé (#574, étape 1).

## Comment aider cette semaine

Trois issues ouvertes, bien délimitées, aucune ne se chevauche :

- [App Code : menu GitHub avec onglets Issues et PR de la session](https://github.com/jarvis-la-suite/jarvis/issues/570) (#570) — interface, fichiers `public/code.js` et `public/harnais-ui.js`.
- [Mesures de latence publiques et reproductibles](https://github.com/jarvis-la-suite/jarvis/issues/580) (#580, épique Preuve #575) — mesures et script, pas de code de l'app.
- [Dictée : moteurs natifs de l'OS](https://github.com/jarvis-la-suite/jarvis/issues/569) (#569) — C# et `local-shell.js`, demande du C# 5 seulement (voir CLAUDE.md).

Prends une issue, dis dans un commentaire que tu la prends, et suis [CONTRIBUTING.md](CONTRIBUTING.md) pour le reste.
