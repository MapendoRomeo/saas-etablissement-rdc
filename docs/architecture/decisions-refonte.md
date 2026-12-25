# Décisions d'architecture de la refonte

| Élément | Valeur |
|---|---|
| Date | 24 et 25 décembre 2026 |
| Portée | Choix faits pendant la refonte, avec leur raison et leurs conséquences |
| Documents liés | [Architecture](architecture.md), [Contrats des modules](contrats-modules.md), [Direction artistique](../ux/direction-artistique.md) |

Ne figurent ici que les choix qui engagent la suite. Ce qui fonctionnait a été
conservé : l'authentification, les rôles et leurs portées, l'isolation par RLS, le
journal d'audit, les garde-fous réseau, la sauvegarde et les pipelines n'ont pas été
réécrits.

## 1. Un crate par module, assemblés par l'API

**Constat.** Tout le code HTTP vivait dans `backend/crates/api`, alors que
l'architecture (§ 5.1) prévoit un monolithe modulaire. Ajouter dix-sept domaines au
même endroit aurait mélangé les responsabilités et tout recompilé à chaque retouche.

**Choix.** `socle` porte ce qui est commun (session, droits, audit, idempotence,
périmètre, garde-fous) ; chaque domaine a son crate `module-*` et expose `routes()` ;
`api` assemble. Les endpoints existants ont été déplacés sans changement de
comportement, leurs tests le vérifient.

**Conséquence.** Un module n'accède aux données d'un autre qu'en lecture, par les
définitions communes de [`contrats-modules.md`](contrats-modules.md). Une même base de
code reste déployée en un seul binaire.

## 2. Permission et relation, pas permission seule

**Constat.** Une permission dit *ce qu'on* peut faire, pas *sur qui*. Avec
`grade.read`, un parent aurait lu les notes de toute l'école.

**Choix.** `Perimetre` combine la permission et le lien réel : enfants au lien actif
et **vérifié** pour un parent, cours affectés pour un enseignant, portée du rôle pour
les autres. Hors périmètre, la réponse est `404` : l'existence de la ressource n'est
pas révélée.

## 3. Relier un compte à une personne par son invitation

**Constat.** À l'acceptation d'une invitation, seul un e-mail est connu. Rapprocher par
adresse ouvrirait le dossier d'un enfant au mauvais compte : adresse familiale
partagée, faute de frappe.

**Choix.** La personne garde l'identifiant de l'invitation qui lui a été envoyée
(migration 0032) ; l'acceptation la rattache dans la même transaction.

## 4. File d'événements dans PostgreSQL

**Choix.** Une écriture métier et l'événement qu'elle déclenche partagent la même
transaction (`outbox_events`). Le worker réclame les événements avec
`FOR UPDATE SKIP LOCKED`, au plus huit tentatives, et chaque traitement est idempotent.

**Alternative écartée.** Publier dans Redis : un message pourrait partir pour une
transaction annulée, ou se perdre après une transaction validée.

## 5. PDF produits en Rust, sans navigateur

**Choix.** Le crate `edition`, fondé sur `pdf-writer`, met en page bulletins, reçus,
factures, fiches de paie et rapports. Même contenu, mêmes octets : l'empreinte d'un
bulletin publié prouve qu'il n'a pas été modifié.

**Alternative écartée.** Un navigateur sans interface : plusieurs centaines de
mégaoctets dans l'image, une surface d'attaque plus large, un rendu qui varie avec la
version.

**Limite.** Polices standard : une lettre hors Windows-1252 (ŋ, ɔ) devient sa lettre de
base.

## 6. Argent en unités mineures, taux figé

**Choix.** Un montant est un entier avec sa devise (USD au centième, CDF à l'unité). Le
taux d'une opération est figé avec elle. Une répartition entre plusieurs factures est
calculée par cumul arrondi : la somme des parts est exacte par construction. Une
écriture validée ne se modifie pas, elle se contre-passe ; des déclencheurs le
garantissent en base.

## 7. Paie sans règle légale inventée

**Constat.** Les règles de cotisations (question Q28) ne sont pas tranchées.

**Choix.** La paie n'applique que les rubriques saisies par l'établissement. Aucun taux
n'est proposé par défaut. Créer, approuver et verser un cycle demandent trois personnes
différentes.

**Conséquence.** Le module est utilisable pour une paie interne ; il ne remplace pas
une déclaration sociale tant que Q28 reste ouverte.

## 8. Aucun document servi sans contrôle

**Choix.** Un fichier déposé reste « en attente d'analyse » jusqu'à la réponse de
l'antivirus (ClamAV, `CLAMAV_ADDR`). Sans antivirus configuré, il n'est jamais mis à
disposition, et l'écran le dit.

## 9. Hors ligne : mutations rejouables, conflits visibles

**Choix.** Chaque saisie mobile porte un identifiant unique ; la rejouer n'a aucun effet
supplémentaire. Un conflit est montré à l'enseignant avec les deux versions, jamais
résolu en silence. Le tirage s'arrête à un horizon stable : une transaction encore
ouverte ne peut pas faire manquer une ligne.

## 10. iOS sans SwiftData

**Constat.** L'architecture cite SwiftData, qui exige iOS 17. La cible validée est
iOS 16.

**Choix.** Persistance par fichiers protégés et Keychain, dans le paquet `SaasKit`, sans
dépendance à SwiftUI : sa logique se teste aussi hors de macOS.

## 11. Un relais web générique à liste blanche

**Constat.** Chaque appel du navigateur passait par un fichier de relais écrit à la
main : une vingtaine pour l'identité, plus de trois cents routes à venir.

**Choix.** Un relais unique `/api/v1/[...chemin]` n'accepte que les domaines déclarés,
garde les jetons en cookies `HttpOnly`, renouvelle la session et contrôle l'origine.
Les relais d'authentification restent spécifiques.

## 12. Écarts assumés avec Apple

Ils sont listés et justifiés dans la [direction artistique](../ux/direction-artistique.md)
(§ 2.3, § 8.3 et § 11) : choix explicite du thème sur le web, bouton d'envoi qui reste
actif quand un champ obligatoire manque.

## 13. PDF servis par l'API, sans URL signée (écart à valider)

**Constat.** Cinq stories (US-12-06, US-14-06, US-21-06, US-21-08, US-22-06, US-22-08)
demandent que les bulletins, reçus, factures et fiches de paie se téléchargent par une
URL signée à durée limitée.

**Choix.** L'API les produit et les sert elle-même : à chaque demande, elle revérifie la
session, le droit et le lien avec l'élève ou l'employé, puis inscrit le téléchargement
au journal d'audit. Une URL signée reste utilisable par quiconque la reçoit tant
qu'elle est valable, et son usage n'est pas journalisé. Les fichiers déposés gardent
leur URL signée de cinq minutes : ils peuvent peser plusieurs mégaoctets.

**Conséquence.** L'écart touche des critères P0 : il doit être validé par le
propriétaire du produit (règle RP-10). D'ici là, ces stories restent « partielles »
dans l'[état d'avancement](../planning/etat-avancement.md).

## 14. L'abonnement est contrôlé à l'assemblage

**Constat.** Le contrôle des modules souscrits existait, sans être branché : une école
pouvait utiliser un module qu'elle ne payait pas.

**Choix.** `api::application` entoure tous les modules d'une seule garde : un module non
souscrit répond `403 MODULE_NOT_SUBSCRIBED` avant d'atteindre son code. L'accueil et les
modules de base (établissement, élèves, personnel) restent ouverts. La synchronisation
mobile applique la même règle à chaque saisie. `GET /me` donne la liste des modules
ouverts ; les clients masquent le reste. Les tests portent sur l'application assemblée,
telle qu'elle est servie.

**Conséquence.** Sans abonnement enregistré, rien n'est fermé : une école en cours de
mise en place n'est pas bloquée.

## 15. Un rôle limité à des classes n'ouvre pas les données communes

**Constat.** Un rôle peut être limité à certaines classes (US-03-03). Les données sans
classe (paie, contrats, dépenses, journal d'audit, liste des comptes) s'ouvraient
pourtant à lui, car seule la permission était vérifiée.

**Choix.** `Acteur::ouvrir_etablissement` exige une permission sans limite de portée. Un
guichetier limité lit encore les frais, les taux et les modes de paiement, dont il a
besoin pour encaisser ; il ne peut pas les modifier.

## 16. Ex æquo : nom, prénom, post-nom

**Constat.** La story US-12-03 demandait nom, post-nom, prénom ; le PRD (FR-RCP-005,
règle DRC-017) demande nom, prénom, post-nom.

**Choix.** Le PRD fait foi, le code le suit, et la story est alignée. Partout ailleurs,
un nom s'écrit et se trie dans l'ordre nom, post-nom, prénom.

## 17. Qui approuve une paie en voit la masse salariale

**Constat.** Le directeur tient `payroll.approve` sans `salary.read` : il approuvait un
cycle dont tous les montants lui étaient masqués. Le cas d'usage UC-PAY-002 lui demande
pourtant de vérifier la masse salariale.

**Choix.** Les totaux d'un cycle (brut et net, par devise) se lisent avec `salary.read` ou
`payroll.approve`. Le salaire, les rubriques et les avances de chacun restent réservés à
`salary.read`. L'API renvoie `amounts_visible` et `totals_visible`.

## 18. Parcours de bout en bout contre la vraie pile

**Constat.** Les tests unitaires du site simulent l'API : ils ne voient ni un contrat qui
change, ni un défaut propre à la construction de production.

**Choix.** `scripts/e2e/pile.sh` crée une base jetable, la migre, charge l'école de
démonstration, lance l'API et le serveur de production du site, puis Playwright mène de
vrais parcours et mesure l'accessibilité avec axe. La même commande sert en local et en CI.
Deux dépendances de développement s'ajoutent : `@playwright/test` et `axe-core`.

## 19. Confirmer son identité, avec ou sans second facteur

**Constat.** L'architecture (§ 7.4) demande une réauthentification pour les actions
sensibles. Le code ne la réclamait que des comptes dotés d'un second facteur : sur les
autres, une session laissée ouverte suffisait pour approuver une paie ou annuler un
paiement. Un parcours réel l'a montré.

**Choix.** `socle::mfa::exiger_confirmation` vaut pour tous : approbation et versement
d'une paie, annulation d'un paiement, d'une facture ou d'une dépense payée, approbation
et versement d'un remboursement. Le site demande le mot de passe, puis reprend l'action ;
la confirmation dure cinq minutes.

**Reste à couvrir**, dans la liste du § 7.4 : l'attribution d'un rôle sensible et l'export
massif de données personnelles. L'accès support n'est ouvert qu'à des comptes dont le
second facteur est obligatoire. Un taux de change déjà utilisé ne se modifie plus.
