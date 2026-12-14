# Signer les installateurs Jarvis

Aujourd'hui, `Jarvis-Setup.exe` et `Jarvis-macOS.dmg` ne sont pas signés. Windows affiche « Windows a protégé votre PC » et macOS refuse d'ouvrir l'app tant qu'on ne passe pas par les réglages. Cette page compare les solutions, chiffre leur coût, liste les financements possibles et décrit ce que le workflow de release sait déjà faire.

Recherche faite le 3 décembre 2026. Les prix et conditions bougent souvent : vérifie la source avant de t'engager.

## En bref

| Plateforme | Solution recommandée | Coût annuel | Bloquant |
|---|---|---|---|
| Windows | SignPath Foundation | 0 € | Candidature acceptée par la fondation |
| macOS | Apple Developer Program (compte individuel) | 99 USD (ou l'équivalent local) | Aucune dispense possible pour un particulier |
| Microsoft Store | Installateur `.exe` signé par SignPath | 0 € | Signature SignPath active, première soumission manuelle |

Point d'attention : sur Windows, une signature valide ne fait pas disparaître l'alerte SmartScreen du jour au lendemain. Depuis août 2024, Microsoft traite tous les certificats de la même façon (même les EV, plus chers) et la réputation s'accumule au fil des téléchargements. Les premières versions signées peuvent encore afficher un avertissement, avec cette fois un éditeur identifié. Le critère « aucune alerte sur Windows 11 » sera atteint progressivement, pas dès la première release.

## Windows

### SignPath Foundation (gratuit pour l'open source)

SignPath Foundation fournit gratuitement un certificat de signature aux projets open source, et SignPath.io fournit le service qui signe depuis GitHub Actions.

**Conditions** (page officielle des conditions) :

- licence approuvée par l'OSI pour tous les composants, sans double licence commerciale ; Jarvis est sous MIT et `node.exe` aussi ;
- aucun composant propriétaire ;
- projet activement maintenu et déjà publié sous la forme qu'on veut signer ;
- fonctionnalités décrites sur la page de téléchargement ;
- pas de malware, pas d'outil d'attaque ;
- **confidentialité** : un logiciel qui envoie des données vers d'autres systèmes doit le décrire dans une politique de confidentialité. Jarvis envoie les questions et l'audio au fournisseur d'IA choisi par l'utilisateur : il faudra l'écrire clairement ;
- **authentification à deux facteurs** obligatoire sur GitHub et sur SignPath pour tous les membres ;
- rôles déclarés : auteurs, relecteurs, approbateurs. Seul sur le projet, Vianney tient les trois rôles ;
- une page **« Code signing policy »** accessible depuis la page d'accueil du projet, avec la mention exacte « Free code signing provided by SignPath.io, certificate by SignPath Foundation », la liste des rôles et membres, et la déclaration de confidentialité ;
- chaque release est approuvée à la main dans SignPath avant d'être signée.

**Ce que ça implique pour Jarvis :**

- l'éditeur affiché par Windows sera **« SignPath Foundation »**, pas « Vianney » ni « Jarvis ». Le certificat est émis au nom de la fondation ;
- le binaire doit être construit par GitHub Actions sur des runners hébergés par GitHub, à partir du dépôt public. C'est déjà le cas ;
- le nom de produit doit rester « Jarvis » et la version identique d'un build à l'autre : `installer/Setup.cs` déclare déjà `AssemblyProduct("Jarvis")` ;
- SignPath signe un artefact GitHub (un zip), décrit par une « artifact configuration » à créer dans l'interface SignPath :

  ```xml
  <?xml version="1.0" encoding="utf-8"?>
  <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
    <zip-file>
      <pe-file path="Jarvis-Setup.exe" product-name="Jarvis">
        <authenticode-sign/>
      </pe-file>
    </zip-file>
  </artifact-configuration>
  ```

**Démarches :** candidature sur [signpath.org/apply](https://signpath.org/apply). La fondation n'est pas obligée d'accepter un projet et ne publie pas de délai de réponse. Je n'ai trouvé aucun chiffre officiel : prévois plusieurs semaines.

**Limite :** seul `Jarvis-Setup.exe` est signé. Le `Jarvis.exe` qu'il installe est embarqué comme ressource et reste non signé. SmartScreen ne vérifie que les fichiers téléchargés, donc l'alerte disparaît quand même ; signer aussi `Jarvis.exe` demanderait un deuxième passage par SignPath avant l'assemblage de l'installateur.

### Azure Artifact Signing (ex Trusted Signing)

- **Prix** : 9,99 USD par mois (offre Basic, 5 000 signatures), soit environ 120 USD par an. Pas d'abonnement gratuit, d'essai ou sponsorisé accepté.
- **Éligibilité** : les développeurs individuels doivent résider **aux États-Unis ou au Canada**. Vianney, en France, n'est pas éligible à titre personnel. Une organisation basée dans l'UE l'est, ce qui suppose une structure juridique (entreprise, association) avec vérification d'identité de l'organisation.
- **Verdict** : écarté tant que Jarvis n'a pas de structure juridique.

### Certificats classiques

- Un certificat OV « individu » coûte environ 130 USD par an chez les autorités les moins chères (exemple : SSL.com), souvent plus. Depuis 2023, la clé doit être stockée sur un module matériel ou dans un service de signature cloud, ce qui ajoute un coût ou complique l'usage en CI.
- Un certificat EV coûte 400 USD par an ou plus et ne donne plus de réputation SmartScreen immédiate : Microsoft juge lui-même que ce surcoût ne se justifie plus pour ça.
- **Verdict** : solution de repli si SignPath refuse le projet, avec l'avantage d'afficher le nom de Vianney comme éditeur.

### Comparatif Windows

| Option | Coût annuel | Éditeur affiché | Particulier en France | Intégration CI |
|---|---|---|---|---|
| SignPath Foundation | 0 € | SignPath Foundation | Oui, si le projet est accepté | Action GitHub officielle, préparée ici |
| Azure Artifact Signing | ~120 USD | Nom vérifié | Non (individus US et Canada seulement) | Action GitHub officielle |
| Certificat OV | ~130 USD et plus | Nom de Vianney | Oui | Selon l'autorité (signature cloud payante en général) |
| Certificat EV | 400 USD et plus | Nom de Vianney | Oui | Selon l'autorité |

## macOS

### Apple Developer Program

- **Prix** : 99 USD par an, ou l'équivalent en monnaie locale. C'est le seul moyen d'obtenir un certificat « Developer ID Application », nécessaire pour signer une app distribuée hors App Store.
- **Dispense** : elle existe, mais seulement pour une entité juridique à but non lucratif reconnue, un établissement d'enseignement accrédité ou une entité publique. Apple exclut explicitement les particuliers, les entreprises individuelles et les sociétés d'une personne. **Aucune dispense possible pour Vianney à titre personnel.** Une association loi 1901 pourrait en théorie la demander, mais il faut alors s'inscrire comme organisation (numéro D-U-N-S, vérification de la structure) : beaucoup de démarches pour économiser 99 USD.
- Le compte gratuit (Xcode « Personal Team ») ne permet pas de distribuer une app.

### Notarisation

La notarisation est incluse dans le programme, sans surcoût. Le principe :

1. signer chaque programme de l'app avec le certificat Developer ID, le « hardened runtime » et un horodatage ;
2. envoyer le `.dmg` à Apple avec `xcrun notarytool`, qui l'analyse en quelques minutes ;
3. agrafer le ticket au `.dmg` avec `xcrun stapler`, pour que macOS l'accepte même hors ligne.

Ce qui est préparé dans `installer/build-macos.sh` : quand la variable `JARVIS_SIGN_IDENTITY` est définie, le script signe les deux `node` embarqués (avec les droits JIT dont V8 a besoin sous le hardened runtime), puis `Jarvis.app`, puis le `.dmg`. Sans la variable, rien ne change.

**Risque à surveiller :** le programme principal de `Jarvis.app` est un script shell. `codesign` sait le signer, mais Apple déconseille ce montage. Si la notarisation ou Gatekeeper le refuse au premier essai, il faudra remplacer ce script par un petit lanceur compilé.

## Microsoft Store

- **Compte développeur** : gratuit pour un particulier depuis septembre 2025, sans vérification d'entreprise, avec un compte Microsoft personnel.
- **Format retenu : l'installateur `.exe` actuel**, sans repackaging. Le Store accepte les applications Win32 livrées en `.exe` ou `.msi`, à quatre conditions :
  - l'installateur est signé par un certificat reconnu par Windows. Le Store ne re-signe pas les `.exe` : c'est la signature SignPath qui sert, donc **le Store vient après SignPath** ;
  - il s'installe sans interface avec un paramètre (`Jarvis-Setup.exe /S`, déjà testé par la CI) ;
  - il n'a pas besoin d'internet pendant l'installation (c'est le cas : Node.js est embarqué) ;
  - il est hébergé à une adresse HTTPS **qui ne change plus jamais de contenu**. Les fichiers d'une release GitHub conviennent : `https://github.com/jarvis-la-suite/jarvis/releases/download/v1.17.0/Jarvis-Setup.exe`.
- **Première publication à la main** dans Partner Center : réserver le nom, remplir la fiche (description, captures, classification par âge, URL de politique de confidentialité), donner l'adresse de l'installateur de la dernière release signée, le paramètre `/S`, les langues et l'architecture x64. L'API ne sait pas créer l'application, seulement la mettre à jour.
- **Ensuite, automatique** : à chaque tag, le job `store` du workflow vérifie que l'installateur publié est bien signé, remplace l'adresse du paquet par celle de la nouvelle release et soumet la mise à jour. La certification Microsoft peut prendre plus d'un jour. Le job ne tourne que si la variable `MSSTORE_PRODUCT_ID` existe.
- La variante MSIX (le format natif du Store, que Microsoft signe lui-même) éviterait de dépendre de SignPath, mais demanderait de revoir le démarrage avec Windows, le raccourci clavier global et l'emplacement des données. Elle ne vaut le coup que si la voie `.exe` bloque.

## Financements possibles

Le besoin réel est petit : 99 USD par an pour Apple, Windows étant gratuit via SignPath. La plupart des fonds ci-dessous financent du développement à plusieurs milliers d'euros ; ils n'ont de sens que si on les combine avec un vrai chantier technique.

| Programme | Montant | Éligibilité pour Jarvis | Échéance | Lien |
|---|---|---|---|---|
| GitHub Sponsors | Libre ; 0 % de frais sur les dons de particuliers, jusqu'à 6 % sur ceux d'organisations | Oui, si la France fait partie des pays où l'on peut recevoir des fonds (à confirmer sur la page) | Permanent | [docs.github.com](https://docs.github.com/en/sponsors/getting-started-with-github-sponsors/about-github-sponsors) |
| Open Collective (Open Source Collective) | Libre ; 10 % de frais d'hébergement plus les frais de paiement | Oui, projets open source | Permanent | [docs.oscollective.org](https://docs.oscollective.org/welcome-and-introduction-to-osc/fees.md) |
| GitHub Secure Open Source Fund | 10 000 USD par projet (en trois versements) et jusqu'à 10 000 USD de crédits Azure | Mainteneurs dans un pays couvert par GitHub Sponsors, projet avec une communauté et une adoption démontrées ; 15 h de programme sur 3 semaines | Candidatures en continu | [github.com/open-source](https://github.com/open-source/github-secure-open-source-fund) |
| NLnet | 5 000 à 50 000 € pour une première subvention | Particuliers acceptés, dimension européenne requise, travail technique sous licence libre. NGI Zero Commons est clos depuis juin 2026 | Prochaine date : 3 janvier 2027, midi CET | [nlnet.nl/propose](https://nlnet.nl/propose/) |
| Prototype Fund | Jusqu'à 47 500 € (6 mois) ou 79 167 € (10 mois) | Résidence et numéro fiscal en Allemagne : **non éligible** | Appels périodiques | [prototypefund.de](https://prototypefund.de/en/faq) |
| Sovereign Tech Fund | 50 000 € minimum | Infrastructure open source critique, existante et avec communauté : **non éligible** | Continu, environ 6 mois d'instruction | [sovereign.tech](https://www.sovereign.tech/programs/fund) |
| FLOSS/fund | 10 000 à 100 000 USD par an | Projets déjà largement utilisés ; les projets récents ou peu utilisés sont écartés : **pas encore** | Évaluation chaque trimestre | [floss.fund](https://floss.fund/faq/) |

Pour couvrir 99 USD par an, GitHub Sponsors avec un objectif affiché (« financer la signature macOS ») est l'outil le plus proportionné. NLnet devient intéressant si on regroupe la signature avec un chantier plus large, par exemple la parité macOS et Linux.

## Secrets et variables attendus par le workflow

À créer dans *Settings > Secrets and variables > Actions* du dépôt. Aucune valeur n'est écrite dans le dépôt. Tant qu'un secret manque, l'étape de signature correspondante est sautée et la release sort non signée, comme aujourd'hui.

**Windows (SignPath)**

| Nom | Type | Contenu |
|---|---|---|
| `SIGNPATH_API_TOKEN` | Secret | Jeton API d'un utilisateur CI SignPath ayant le droit de soumettre des demandes de signature |
| `SIGNPATH_ORGANIZATION_ID` | Variable | Identifiant de l'organisation SignPath |
| `SIGNPATH_PROJECT_SLUG` | Variable | Slug du projet SignPath (par exemple `jarvis`) |
| `SIGNPATH_SIGNING_POLICY_SLUG` | Variable | Slug de la politique de signature (par exemple `release-signing`) |
| `SIGNPATH_ARTIFACT_CONFIGURATION_SLUG` | Variable, facultative | Slug de l'artifact configuration ; vide pour celle par défaut |

**macOS (Apple)**

| Nom | Type | Contenu |
|---|---|---|
| `MACOS_CERTIFICATE_P12` | Secret | Certificat « Developer ID Application » exporté en `.p12`, encodé en base64 |
| `MACOS_CERTIFICATE_PASSWORD` | Secret | Mot de passe choisi à l'export du `.p12` |
| `MACOS_SIGN_IDENTITY` | Secret | Nom complet du certificat, de la forme `Developer ID Application: Prénom Nom (TEAMID)` |
| `APPLE_API_KEY_P8` | Secret | Clé API App Store Connect (`.p8`), encodée en base64 |
| `APPLE_API_KEY_ID` | Secret | Identifiant de cette clé |
| `APPLE_API_ISSUER_ID` | Secret | Identifiant de l'émetteur (« Issuer ID ») affiché dans App Store Connect |

**Microsoft Store**

| Nom | Type | Contenu |
|---|---|---|
| `MSSTORE_PRODUCT_ID` | Variable | Identifiant Partner Center de l'application (page de présentation de l'app) ; tant qu'elle est vide, le job `store` ne tourne pas |
| `MSSTORE_SELLER_ID` | Secret | Identifiant vendeur (Partner Center, roue crantée > Paramètres du compte > Informations légales) |
| `MSSTORE_TENANT_ID` | Secret | Identifiant du locataire Microsoft Entra associé à Partner Center |
| `MSSTORE_CLIENT_ID` | Secret | Identifiant de l'application Entra ajoutée dans Partner Center avec le rôle « Manager » |
| `MSSTORE_CLIENT_SECRET` | Secret | Secret client de cette application Entra (valable 24 mois au plus : note sa date d'expiration) |

Si le certificat est présent mais pas la clé API, le `.dmg` est signé sans être notarisé : macOS affiche alors la même alerte qu'aujourd'hui, donc mieux vaut créer les deux en même temps.

## Recommandation

1. **Windows : SignPath Foundation** (choix validé). Gratuit, intégré à GitHub Actions, compatible avec le build actuel. Le seul compromis est l'éditeur affiché (« SignPath Foundation »), et la réputation SmartScreen qui se construira sur quelques releases.
2. **macOS : compte Apple Developer individuel à 99 USD par an**, puisqu'aucune dispense n'existe pour un particulier. Le financer via GitHub Sponsors avec un objectif dédié, sans attendre une bourse pour démarrer.
3. **Bourses** : ne candidater à NLnet ou au GitHub Secure Open Source Fund que pour un chantier plus large que la signature, quand Jarvis aura plus d'utilisateurs.
4. **Repli Windows** si SignPath refuse : certificat OV individuel (~130 USD par an et plus).

## Démarches à faire par Vianney, dans l'ordre

1. ~~Activer l'authentification à deux facteurs sur GitHub~~ : fait.
2. ~~Lier la page [Code signing policy](code-signing-policy.md) depuis les README~~ : fait (section « Code signing » en bas des deux README).
3. **Candidater à SignPath Foundation** sur [signpath.org/apply](https://signpath.org/apply).
4. **Une fois accepté** : dans SignPath, créer le projet, l'artifact configuration ci-dessus, une politique de signature avec approbation manuelle, relier le dépôt GitHub comme « trusted build system », créer un utilisateur CI et son jeton. Puis créer les secrets et variables `SIGNPATH_*` dans GitHub.
5. **Ouvrir un profil GitHub Sponsors** avec un objectif « signature macOS, 99 USD par an » (vérifier au passage que la France figure parmi les pays où l'on peut recevoir des fonds).
6. **S'inscrire à l'Apple Developer Program** en individuel, avec un identifiant Apple protégé par la double authentification, et payer l'adhésion.
7. **Créer le certificat « Developer ID Application »** dans le compte Apple, l'exporter en `.p12`, puis **créer une clé API App Store Connect**. Encoder les deux en base64 (`base64 -i fichier`) et créer les secrets `MACOS_*` et `APPLE_*`.
8. **Tester sans publier** : dans GitHub, *Actions > Release > Run workflow*. Le workflow construit tous les installateurs et signe ceux de Windows et macOS, sans créer de release ; les fichiers signés sont dans les artefacts `release-windows` et `release-macos` de l'exécution. Un secret manquant ou faux se voit à l'étape correspondante.
9. **Publier une release** et vérifier sur un Windows 11 et un Mac récents, de préférence vierges : signature valide, éditeur affiché, comportement de SmartScreen et de Gatekeeper. Chaque release attendra ton approbation dans SignPath (le workflow patiente une heure).
10. **Créer le compte Microsoft Store** (gratuit, compte individuel) et faire la première soumission à la main dans Partner Center, avec l'adresse de l'installateur signé de la dernière release et le paramètre `/S`.
11. **Brancher l'automatisation du Store** : associer un annuaire Microsoft Entra à Partner Center (*Paramètres du compte > Gérer les utilisateurs*), y ajouter une application avec le rôle « Manager », créer son secret client, puis créer les secrets `MSSTORE_*` et la variable `MSSTORE_PRODUCT_ID`. La release suivante partira seule vers le Store.
12. **Retirer les instructions de contournement des README** seulement quand les deux plateformes s'installent sans alerte.
13. Facultatif : candidature NLnet avant le **3 janvier 2027, midi CET**, si tu veux financer un chantier plus large.

## Questions ouvertes

- **README** : les instructions de contournement restent tant que la signature n'est pas effective sur les deux plateformes. Côté Windows, faut-il les garder quelques releases de plus, le temps que SmartScreen accorde sa réputation ?
- **`Jarvis.exe`** reste non signé à l'intérieur de l'installateur : on le signe aussi dans un second temps ?
- **Mise à jour intégrée** : Jarvis sait se mettre à jour lui-même. Pour une installation venue du Store, faut-il garder ce mécanisme ou laisser le Store s'en charger ? À vérifier dans les règles du Store au moment de la première soumission.
- **Lanceur macOS** : si Apple refuse le script shell comme programme principal, on écrit un petit lanceur compilé ?

## Sources

- SignPath Foundation : [accueil](https://signpath.org/), [conditions](https://signpath.org/terms), [candidature](https://signpath.org/apply)
- SignPath, intégration GitHub Actions : [docs.signpath.io/trusted-build-systems/github](https://docs.signpath.io/trusted-build-systems/github)
- Microsoft, options de signature de code : [learn.microsoft.com](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)
- Microsoft, réputation SmartScreen : [learn.microsoft.com](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation)
- Azure Artifact Signing, retour d'expérience d'inscription (novembre 2026) : [williamjbowman.com](https://www.williamjbowman.com/blog/2026/11/19/so-you-want-to-sign-up-for-azure-artifact-signing-formerly-trusted-signing/)
- Comparatif de prix des certificats (2026) : [shattered.io](https://shattered.io/code-signing-certificate-azure-artifact-signing-vs-ssl-com-digicert-sectigo-2026/)
- Apple Developer Program : [programme](https://developer.apple.com/programs/), [comparatif des adhésions](https://developer.apple.com/support/compare-memberships/), [dispenses](https://developer.apple.com/help/account/membership/fee-waivers/)
- Apple, notarisation : [developer.apple.com](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution), [hardened runtime](https://developer.apple.com/documentation/security/hardened-runtime)
- Microsoft Store : [inscription gratuite des développeurs individuels](https://blogs.windows.com/windowsdeveloper/2025/09/10/free-developer-registration-for-individual-developers-on-microsoft-store/), [soumettre une app MSI/EXE](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/create-app-submission), [exigences des paquets](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements), [API de soumission MSI/EXE](https://learn.microsoft.com/en-us/windows/apps/publish/store-submission-api), [CLI msstore pour MSI/EXE](https://learn.microsoft.com/en-us/windows/apps/publish/msstore-dev-cli/commands-exe), [GitHub Actions](https://learn.microsoft.com/en-us/windows/apps/publish/msstore-dev-cli/github-actions)
- GitHub Sponsors : [docs.github.com](https://docs.github.com/en/sponsors/getting-started-with-github-sponsors/about-github-sponsors)
- GitHub Secure Open Source Fund : [github.com/open-source](https://github.com/open-source/github-secure-open-source-fund)
- NLnet : [proposer un projet](https://nlnet.nl/propose/), [NGI Zero Commons Fund](https://nlnet.nl/commonsfund/)
- Prototype Fund : [FAQ](https://prototypefund.de/en/faq)
- Sovereign Tech Fund : [sovereign.tech](https://www.sovereign.tech/programs/fund)
- FLOSS/fund : [accueil](https://floss.fund/), [FAQ](https://floss.fund/faq/)
- Open Source Collective : [frais](https://docs.oscollective.org/welcome-and-introduction-to-osc/fees.md)
