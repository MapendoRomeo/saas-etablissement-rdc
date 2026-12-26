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
- **Outils** : école de démonstration, parcours réels dans un navigateur contre le vrai serveur et une base neuve, audit d'accessibilité de toutes les pages, documentation d'installation et de déploiement.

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
| Huit notifications déclarées n'étaient jamais envoyées ; sept le sont, la dernière (rapport prêt) attend les exports en arrière-plan | Familles et personnel non prévenus |

Les premiers parcours réels, les contrôles d'écrans et la compilation iOS ont ajouté ceci, corrigé aussi :

| Défaut | Conséquence |
|---|---|
| La liste des évaluations comptait les notes de toute l'année à chaque affichage | Écran de plus en plus lent au fil de l'année |
| Trois boutons de la barre d'outils portaient un autre nom que leur texte | Inutilisables à la voix |
| « Prochaine échéance » affichait une date passée | Famille et caissier induits en erreur |
| « Net versé » coiffait un nombre d'employés quand les salaires sont masqués | Lecture fausse |
| Une date se coupait en deux lignes dans les PDF | Fiche de paie peu lisible |
| Le tri des utilisateurs avait disparu avec la refonte | Fonction perdue, rétablie |
| Sur Android, garder une note vide du serveur n'était pas transmis | Décision absente du journal |
| Approuver ou verser une paie, annuler un paiement ou une facture ne redemandait l'identité qu'aux comptes dotés d'un second facteur | Une session laissée ouverte suffisait |

## 5. Design

**Références regardées** : les recommandations d'Apple (mise en page, couleur, mouvement, accessibilité), le guide de design [apple-design](https://github.com/dickwu/apple-design-skill), et une sélection d'images et de vidéos d'interfaces. Aucun code ni aucune image de tiers n'est entré dans le dépôt.

La première version, sobre et entièrement blanche, a été jugée trop austère. La seconde part de l'école : **on travaille sur une feuille blanche, posée sur la couverture du cahier ouvert.** Sa couleur dit où l'on est (élèves en bleu, classes en vert, notes en lilas, finances en jaune, personnel en rose). Ce qui est fait est plein, ce qui reste est hachuré. Voir [direction-artistique.md](../ux/direction-artistique.md), qui donne les couleurs, les contrastes calculés, les mouvements et les références regardées.

## 6. Mesures

| Mesure | Avant | Après |
|---|---|---|
| Recherche de conflits d'emploi du temps, 7 200 occupations | 423 ms | 15,9 ms |
| Liste des évaluations, 1 105 évaluations et 23 935 notes | 1 156 ms | 29 à 36 ms |
| Calcul des résultats, 60 élèves × 15 cours × 6 évaluations | — | 437 ms |
| Page de connexion, première visite sans cache | — | 236 Ko, dont 186 Ko de JavaScript |
| Écrans de travail, première visite sans cache | — | 476 à 528 Ko, dont 418 à 465 Ko de JavaScript |

Les deux requêtes réécrites rendent exactement les mêmes lignes qu'avant. Mesures prises sur un poste de développement chargé, avec une API compilée sans optimisation : elles majorent ce que donnera la production. **Non mesurés** : la tenue sous charge, plusieurs écoles à la fois, un vrai réseau 2G ou 3G, la mémoire et la batterie des téléphones.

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
