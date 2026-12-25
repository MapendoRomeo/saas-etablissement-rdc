# Rapport de la refonte

Branche `feat/refonte-produit`, [pull request 41](https://github.com/MapendoRomeo/saas-etablissement-rdc/pull/41). Travail mené du 24 au 25 décembre 2026.
Le détail par story est dans [etat-avancement.md](etat-avancement.md), les décisions techniques dans [decisions-refonte.md](../architecture/decisions-refonte.md).

## 1. État initial

| Partie | Ce qui existait |
|---|---|
| Backend | Comptes, rôles, isolation entre écoles, audit, plateforme. Aucun module scolaire ni financier. 198 tests réussis, 3 en échec faute de Redis et de stockage sur le poste |
| Site | Authentification, utilisateurs, rôles, audit. Ni navigation, ni écran métier. 465 tests |
| Android, iOS | Une page vide |
| CI | Rouge sur `main` : GitHub n'avait pas de machine macOS libre |
| Mise en ligne | Aucun déploiement de test réussi : les identifiants AWS manquent |

## 2. Ce qui a été conservé, et pourquoi

- **Rust, axum, PostgreSQL avec isolation par ligne** : les tests d'isolation existants étaient justes et servent maintenant à toutes les nouvelles tables.
- **L'authentification** (Argon2id, jetons rotatifs, MFA, garde-fous de débit) : correcte et bien testée. Son apparence seule a changé.
- **Next.js, Radix, Tailwind, le relais serveur du site** : adaptés au besoin, aucune raison de les remplacer.
- **Kotlin/Compose et SwiftUI** natifs, prévus par l'architecture.

## 3. Ce qui a été construit

- **Backend** : 17 modules (école, classes, élèves, personnel, emploi du temps, présences, notes, bulletins, factures, caisse, paie, documents, notifications, rapports, familles, abonnements, synchronisation) et le programme qui envoie les e-mails et analyse les documents.
- **Site** : tous les écrans de ces modules, pour neuf rôles.
- **Android** : espaces enseignant, direction et famille, saisie hors ligne des présences et des notes, conflits visibles.
- **iOS** : les mêmes espaces, même synchronisation.
- **Outils** : école de démonstration, parcours de bout en bout contre la vraie pile, documentation d'installation et de déploiement.

## 4. Défauts trouvés et corrigés

Une relecture indépendante du backend a prouvé chaque défaut par un test qui échouait avant.

| Défaut | Conséquence |
|---|---|
| Un rôle limité à une classe lisait la paie, les contrats et les dépenses de toute l'école | Fuite de données personnelles |
| Il modifiait aussi frais, taux de change, périodes et coefficients communs | Écriture hors de ses droits |
| Deux rôles cumulés s'élargissaient l'un l'autre | Pièces médicales visibles hors de sa classe |
| Deux corrections de notes simultanées : l'une disparaissait | Moyenne fausse |
| Changement de classe : une note corrigée n'atteignait pas le nouveau bulletin | Bulletin faux et publiable |
| Coefficient modifié après le calcul | Bulletin périmé publiable |
| Même référence mobile money saisie à deux guichets | Paiement encaissé deux fois |
| Un bibliothécaire ouvrait les diplômes de ses collègues | Fuite de données personnelles |
| Les modules non souscrits restaient ouverts | Abonnement sans effet |
| L'approbateur d'une paie n'en voyait pas les montants | Approbation à l'aveugle |
| Onze notifications déclarées n'étaient jamais envoyées | Familles et personnel non prévenus |

## 5. Design

La première version, sobre et entièrement blanche, a été jugée trop austère. La seconde part de l'école : **on travaille sur une feuille blanche, posée sur la couverture du cahier ouvert.** Sa couleur dit où l'on est (élèves en bleu, classes en vert, notes en lilas, finances en jaune, personnel en rose). Ce qui est fait est plein, ce qui reste est hachuré. Voir [direction-artistique.md](../ux/direction-artistique.md), qui donne les couleurs, les contrastes calculés, les mouvements et les références regardées.

## 6. Mesures

| Mesure | Avant | Après |
|---|---|---|
| Recherche de conflits d'emploi du temps, 7 200 occupations | 423 ms | 15,9 ms |
| Calcul des résultats, 60 élèves × 15 cours × 6 évaluations | — | 437 ms |

@@MESURES@@

## 7. Tests et constructions

@@TESTS@@

## 8. Prêt pour la mise en ligne ?

**Prêt** : images Docker (API, worker, site) construites et contrôlées en CI, migrations, sauvegarde et restauration éprouvées, variables d'environnement documentées, procédure de déploiement.

**Il manque, et cela ne dépend pas du code** :

| Élément | Conséquence tant qu'il manque |
|---|---|
| Taux légaux de cotisations et d'impôt (question Q28) | La paie n'applique que les rubriques saisies par l'école |
| Identifiants AWS | Aucun environnement de test en ligne |
| Compte d'envoi d'e-mails (SMTP) | Aucun e-mail réel |
| Service antivirus | Les documents déposés restent en attente de contrôle |
| Comptes Firebase et Apple | Pas de notifications push, pas de publication sur les stores |

## 9. Ce qui reste

@@RESTE@@
