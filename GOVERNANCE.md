# Governance / Gouvernance

*Français plus bas.*

How decisions are made in Jarvis, and how a contributor becomes a maintainer. For how to run the project and write code, read [CONTRIBUTING.md](CONTRIBUTING.md).

## Roles

Jarvis is today maintained by one person (Vianney Morain), on free time. The roles below describe the real path, not a fiction: a role exists when someone holds it.

| Role | What they do | What they can merge |
|---|---|---|
| **Contributor** | Opens issues, sends pull requests, answers reviews | Nothing: a maintainer merges |
| **Regular reviewer** | Has reviewed several PRs without incident; reviews new ones in their area | Nothing yet, but their approval counts as the review a PR needs |
| **Domain maintainer** | Takes care of one area (for example: transcription, connectors, the website): reviews, merges, follows its issues | PRs of their domain, once reviewed |
| **Lead maintainer** | Holds the repository, the releases, the signing keys and the store listings | Everything, including releases and security fixes |

A domain is a coherent set of files, as listed in [CLAUDE.md](CLAUDE.md) ("files often touched at the same time"). New domains are created when someone earns the role, not in advance.

## Becoming a maintainer

The path is measured on merged work, never on seniority:

1. **Contribute**: several pull requests merged in the same domain, over the recent months — not one big past patch.
2. **Review**: review other contributors' PRs in that domain with useful, kind comments; answer reviews on your own PRs within days, not weeks.
3. **No open security or conduct problem**: a report closed without severity, no repeated conflict.
4. **Proposal**: the current domain maintainer (or the lead) proposes the role; the person accepts. The role is written down here, in this file.

A domain maintainer who stops responding for months sees the role put back on hold — the domain is not abandoned, it just waits for someone.

## Decisions

Lazy consensus, written down:

- A pull request needs one approving review before it merges: the domain maintainer's, or — when they are not the author — any regular reviewer's for small changes.
- Inside a domain, the domain maintainer decides. Disagreements go to the lead maintainer, whose decision is final.
- Decisions that change the project for everyone (new dependency, new data sent online, a feature removed, the licence) belong to the lead maintainer, after the reasons are discussed in the pull request or the issue.
- Releases, tags, signing and store submissions are done by the lead maintainer (see the release steps in [CLAUDE.md](CLAUDE.md)).

## Security and conduct

- A vulnerability is never a public issue: follow [SECURITY.md](SECURITY.md) (private report, answer within about a week).
- Treat everyone with respect, in issues, reviews and discussions. A maintainer can close a thread that turns into harassment; a repeated behaviour can end a role.

## Money

Donations are optional and pay-what-you-want ([docs/funding.md](docs/funding.md)). They pay for the maintainer's time and the small infrastructure of the project (build machines, store fees). The accounts stay simple and public statements are made if the project ever grows beyond one person.

---

# Gouvernance

Comment les décisions se prennent dans Jarvis, et comment un contributeur devient mainteneur. Pour le fonctionnement du projet et le code, lis [CONTRIBUTING.md](CONTRIBUTING.md).

## Les rôles

Jarvis est aujourd'hui maintenu par une seule personne (Vianney Morain), sur son temps libre. Les rôles ci-dessous décrivent le chemin réel, pas une fiction : un rôle existe quand quelqu'un l'occupe.

| Rôle | Ce qu'il fait | Ce qu'il peut fusionner |
|---|---|---|
| **Contributeur** | Ouvre des issues, envoie des pull requests, répond aux reviews | Rien : un mainteneur fusionne |
| **Relecteur régulier** | A relu plusieurs PR sans incident ; relit les nouvelles dans son domaine | Rien encore, mais son accord compte comme la review qu'une PR doit avoir |
| **Mainteneur d'un domaine** | S'occupe d'un domaine (par exemple : la transcription, les connecteurs, le site) : relit, fusionne, suit ses issues | Les PR de son domaine, une fois relues |
| **Mainteneur principal** | Détient le dépôt, les releases, les clés de signature et les fiches des stores | Tout, y compris les releases et les corrections de sécurité |

Un domaine est un ensemble cohérent de fichiers, comme ceux listés dans [CLAUDE.md](CLAUDE.md) (« fichiers souvent touchés en même temps »). On crée un domaine quand quelqu'un gagne le rôle, pas par anticipation.

## Devenir mainteneur

Le chemin se mesure au travail fusionné, jamais à l'ancienneté :

1. **Contribuer** : plusieurs pull requests fusionnées dans le même domaine, sur les mois récents — pas un seul gros patch du passé.
2. **Relire** : relire les PR des autres dans ce domaine avec des commentaires utiles et bienveillants ; répondre aux reviews de ses propres PR en quelques jours, pas en semaines.
3. **Aucun problème de sécurité ou de comportement ouvert** : un signalement refermé sans gravité, pas de conflit répété.
4. **Proposition** : le mainteneur du domaine (ou le mainteneur principal) propose le rôle ; la personne accepte. Le rôle est écrit ici, dans ce fichier.

Un mainteneur de domaine sans réponse pendant des mois voit le rôle mis en pause — le domaine n'est pas abandonné, il attend simplement quelqu'un.

## Les décisions

Consensus paresseux, écrit noir sur blanc :

- Une pull request a besoin d'une review qui approuve avant d'être fusionnée : celle du mainteneur du domaine, ou — quand il n'en est pas l'auteur — celle de n'importe quel relecteur régulier pour un petit changement.
- Dans un domaine, le mainteneur du domaine décide. Les désaccords remontent au mainteneur principal, dont la décision est finale.
- Les décisions qui changent le projet pour tout le monde (nouvelle dépendance, nouvelle donnée envoyée en ligne, une fonction retirée, la licence) appartiennent au mainteneur principal, après discussion des raisons dans la PR ou l'issue.
- Les releases, les tags, la signature et les soumissions aux stores sont faites par le mainteneur principal (voir les étapes de release dans [CLAUDE.md](CLAUDE.md)).

## Sécurité et comportement

- Une faille ne se signale jamais en public : suis [SECURITY.md](SECURITY.md) (signalement privé, réponse sous environ une semaine).
- Traite tout le monde avec respect, dans les issues, les reviews et les discussions. Un mainteneur peut fermer un fil qui tourne au harcèlement ; un comportement répété peut faire perdre un rôle.

## L'argent

Les dons sont facultatifs et à prix libre ([docs/funding.md](docs/funding.md)). Ils paient le temps du mainteneur et la petite infrastructure du projet (machines de compilation, frais des stores). Les comptes restent simples et des comptes rendus publics sont faits si le projet grandit au-delà d'une personne.
