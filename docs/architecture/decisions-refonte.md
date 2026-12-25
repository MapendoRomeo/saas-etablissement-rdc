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
d'une paie, annulation d'un paiement, d'une facture ou d'une dépense payée, avoir,
approbation et versement d'un remboursement, attribution d'un rôle sensible (y compris par
invitation), modification ou réactivation d'un rôle personnalisé sensible, ouverture de
l'école au support, gros export, ajout d'un second facteur depuis une session. Refuser ou
retirer un accès reste immédiat. Le site demande le mot de passe, puis reprend
l'action ; la confirmation dure cinq minutes. Créer un rôle sensible ne la demande pas :
personne ne le porte encore.

La liste du § 7.4 est ainsi couverte. Un taux de change validé ne se modifie pas : on en
saisit un autre.

## 20. Un emploi du temps par période, celui de l'année par défaut

**Constat.** Un emploi du temps appartenait à une année. Une école qui change de grille au
second semestre devait réécrire celle de l'année, au risque de fausser l'appel des jours
passés.

**Choix.** Une période peut avoir le sien ; l'année reste le cas courant et ne demande
aucun geste de plus. Un jour donné, la grille la plus précise s'applique : période, puis
semestre, puis année. Avant la rentrée et après la fin de l'année, le premier ou le
dernier jour de l'année fait foi. La règle vit dans une seule fonction SQL,
`emplois_en_vigueur`.

Deux classes se disputent un enseignant ou une salle seulement si leurs grilles peuvent
être en vigueur un même jour de la semaine concerné. Les jours d'une période clôturée et
terminée ne comptent plus, sinon le premier semestre bloquerait les changements du second.

**Limite.** Un jour qui n'appartient à aucune période, une classe qui n'a que des grilles
de période n'en a aucune en vigueur.

## 21. Corriger une facture émise par un avoir

**Constat.** Une facture émise est immuable. Elle ne pouvait qu'être annulée, et seulement
si rien n'était encaissé : une erreur sur une facture déjà payée n'avait aucune correction.

**Choix.** Un avoir baisse d'abord le solde. Ce qui le dépasse a déjà été payé : les
dernières affectations de la facture sont libérées d'autant, au taux d'origine, et chaque
part rendue devient un crédit de l'élève, dans la devise de son paiement. Aucun argent ne
sort de la caisse : le guichet affecte ce crédit à une autre facture ou le rembourse par le
circuit existant.

- Un avoir ne se reprend pas (ajout seul en base). Une facture qui en a un ne s'annule plus.
  Soldée tout entière, elle se refait sur demande, en brouillon et au tarif du jour ; la
  facturation d'une classe ne réclame jamais d'elle-même ce que l'école a effacé.
- Un remboursement demandé ou approuvé réserve l'argent de son paiement : l'avoir qui
  devrait y toucher est refusé jusqu'à la décision.
- L'avoir verrouille les paiements, puis la facture : le même ordre que la caisse. La
  version de la facture fait qu'un seul de deux avoirs simultanés aboutit.
- Une part rendue inférieure à une demi-unité de la devise payée s'arrondit à zéro.
- Partout où un écran montre facturé, payé et reste, la barre et le pourcentage se
  calculent sur facturé − avoirs : le reste n'est jamais une somme que personne ne doit.

## 22. Un frais garde ses versions

**Constat.** La story veut qu'une grille utilisée soit versionnée et non modifiable
rétroactivement. Une facture recopiait déjà le montant du frais, mais l'ancienne version
ne restait que dans le journal d'audit.

**Choix.** Un frais reste une seule ligne, avec un numéro de version. Chaque modification,
archivage et réactivation compris, range l'état remplacé dans `fee_versions`, en ajout
seul. Une ligne de facture note la version facturée et porte sa propre échéance. Un nouvel
enregistrement par version aurait obligé à relier les versions pour ne pas facturer deux
fois le même frais. L'historique est interne à l'école : une famille lit la grille en
vigueur, pas ce qu'elle a été ni qui l'a changée.

**Limite.** Les modifications antérieures à la migration `0048` ne se lisent que dans le
journal d'audit, et les lignes déjà émises, immuables, n'ont pas de version.

## 23. Absences non payées et heures reprises dans la paie

**Constat.** Un cycle ne connaissait que le contrat, ses rubriques et les avances. Une
absence non payée ou des heures supplémentaires demandaient un calcul à la main. Aucune
règle légale n'est tranchée (Q28) : ni la valeur d'un jour, ni le nombre de jours ouvrables.

**Choix.** L'école saisit tout ce qui dépend d'une règle : les jours non payés, le prix
d'une unité, les jours de travail du mois. Sans ces derniers, une absence bloque le cycle ;
rien n'est supposé.

- Une absence retient salaire mensuel × jours ÷ jours de travail, sans dépasser le salaire
  de base dû. Elle diminue le **brut** : une cotisation en pourcentage du brut ne porte pas
  sur un salaire qui n'est pas dû.
- L'approbation fige les lignes reprises et le prix de l'unité appliqué ; l'annulation les
  libère. Un correctif refait tout le mois : sans ce prix figé, augmenter le tarif en
  janvier aurait fait payer un rappel sur les heures de décembre.
- Des heures oubliées s'ajoutent après le versement sur une seconde ligne, que paie le
  correctif. Une absence retenue à tort se rend par un gain ponctuel, puis un correctif.

**À confirmer par le comptable d'une école** : qu'une absence non payée diminue bien
l'assiette des cotisations.

## 24. Pièces d'un paiement et d'une remise

**Constat.** La base refusait un document lié à un paiement ou à une remise. La règle des
dépenses, appliquée telle quelle, aurait laissé la direction, qui les consulte sans les
gérer, y ajouter des pièces.

**Choix.** Joindre une pièce exige le droit d'agir : `payment.create` pour un paiement,
`fee.manage` pour une remise. Le justificatif se joint juste après l'envoi de la demande :
si l'envoi du fichier échoue, la demande existe déjà. La personne qui décide voit la pièce,
ou son absence, dans la fenêtre de décision.

## 25. Gros exports : droits relus deux fois, fichier effacé

**Constat.** Un export préparé plus tard échappe à la requête qui l'a demandé : la personne
peut avoir perdu un rôle ou une classe entre la demande, l'écriture et le téléchargement.

**Choix.** Le worker ouvre la même opération que l'API au nom du demandeur : permissions et
périmètre sont relus, et le contenu passe par le même code que l'export immédiat. Le
travail garde une empreinte de ces droits ; au téléchargement, une empreinte différente
refuse le fichier. Le fichier est effacé après sept jours : l'objet est remplacé par un
objet vide, comme pour les documents, car le stockage ne signe pas `DELETE`. Une règle de
cycle de vie sur `tenants/*/exports/` peut retirer les objets vides.

## 26. La sauvegarde emporte les droits

**Constat.** Les sauvegardes logiques étaient faites sans droits. Une base seulement
restaurée avait perdu les 454 droits de `app_rw`, l'API n'y lisait plus rien, et 127
fonctions réservées y étaient ouvertes à tous les rôles. L'ancien essai comptait trois
lignes avec le superutilisateur : il ne pouvait pas le voir.

**Choix.** Les deux scripts gardent désormais les droits. `scripts/db/essai-restauration.sh`
applique toutes les migrations, remplit deux écoles, sauvegarde, restaure, compare chaque
ligne, contrainte, déclencheur, politique et droit, puis vérifie avec le rôle de l'API que
chaque école voit exactement ses lignes. Il tourne à chaque CI. `retablir-droits.sh` répare
les sauvegardes faites avant le 25 décembre 2026.

## 27. Charger plus, c'est plus d'écoles

**Constat.** Un essai de charge qui relève les limites de débit mesure un produit que
personne n'utilise.

**Choix.** `scripts/charge/` garde les limites par défaut : chaque personne a sa propre
adresse, et la charge monte avec le nombre d'écoles. La passe échoue si une limite est
franchie pendant la charge, si elle ne tient pas quand on la provoque, ou si une réponse
contient une donnée d'une autre école.

## 28. Logo et signature de l'école sur ses documents

**Constat.** Aucun document ne portait le logo ni la signature de l'école. Or un bulletin ou
un reçu déjà remis doit se réimprimer à l'octet près, même si l'école change de logo ou de
chef.

**Choix.** Les images sont en base, en ajout seul. Un bulletin, un reçu et une fiche de paie
retiennent l'identifiant de l'image du jour de leur émission ; une facture, un avoir et un
rapport suivent l'identité du jour, comme le nom et l'adresse.

- Une signature s'imprime avec le nom et la fonction de qui a signé. Un bulletin non publié
  n'est pas signé.
- Changer de logo ou de signature rend « à régénérer » les bulletins générés et pas encore
  publiés, comme tout changement d'identité.
- La signature ne se télécharge qu'avec `tenant.settings.read` : aucun élève ni parent n'a
  besoin du fichier seul.
- Une photo de téléphone porte le lieu et l'appareil de prise de vue. Ces métadonnées sont
  retirées au dépôt : elles auraient voyagé dans chaque reçu et chaque bulletin.
- Le logo se pose dans un en-tête commun (`edition::Document::colonnes_avec_logo`) et ne se
  lit que pour imprimer.

## 29. Les droits s'accordent et se retirent rôle par rôle

**Constat.** Une personne porte souvent plusieurs rôles, chacun avec sa portée.

**Choix.** On n'accorde une permission que si un même rôle nous la donne, dans une portée
qui couvre celle demandée (`iam::verifier_attribution`). Un rôle de relation (enseignant,
parent, élève) ne vaut que pour les cours ou les élèves liés à la personne : il ne
s'accorde que lui-même. Retirer un rôle, ou réduire, couper et supprimer un rôle
personnalisé, suit la même règle. Le propriétaire peut toujours tout donner et tout retirer.
Un rôle qui dépasse nos droits se lit, sans pouvoir se changer.

Les campus, niveaux, grades, sections et classes se choisissent et s'affichent par leur nom,
jamais par leur identifiant ; au journal d'audit, on choisit la personne par son nom.

## 30. Accepter une invitation prouve l'adresse

**Constat.** Le lien d'une invitation ne part que par e-mail : l'ouvrir prouve déjà
l'adresse.

**Choix.** L'acceptation vaut vérification, sans second message (migration `0055`). À la
première preuve, le compte repart sur le mot de passe choisi à cet instant. Un compte déjà
vérifié ne change en rien, et l'écran le dit. La réponse d'une invitation ne porte plus son
lien : seul le message l'a.

## 31. Second facteur : qui, quand et comment

**Constat.** Le PRD (FR-AUTH-006) l'impose aussi au comptable et au promoteur. Et il protège
l'argent bien après la session qui l'ajoute : une session ouverte ne prouve pas à elle seule
que son titulaire est là.

**Choix.** Il est obligatoire pour la plateforme, le propriétaire, le promoteur et le
comptable d'une école active, qui l'activent à leur prochaine connexion ; les sessions
ouvertes ne sont pas coupées. L'ajouter depuis une session demande de confirmer son
identité. Il confirme ensuite d'autres actions dès qu'une connexion l'a demandé avec le mot
de passe ; d'ici là, le mot de passe confirme.

## 32. Les messages de compte partent après la réponse

**Constat.** « Mot de passe oublié » et « renvoyer le message » attendaient la messagerie.

**Choix.** Toute adresse reçoit la même réponse dans le même délai, et le message part
ensuite, dans une tâche de l'API : 32 à la fois au plus, l'échec inscrit au journal technique
sans adresse ni jeton. Il ne passe pas par la file en base, car son lien porte un jeton que
rien ne garde en clair. À l'arrêt, l'API attend la fin des envois, vingt secondes au plus. Un
lien reste valable deux minutes avant qu'une nouvelle demande n'en prépare un autre.

**Conséquence acceptée.** Si la messagerie refuse un message, une nouvelle demande n'en
envoie un autre qu'après ces deux minutes.

## 33. Limites de débit : la personne d'abord, l'adresse ensuite

**Constat.** Une limite par adresse compte ensemble toutes les personnes d'une école, ou tous
les clients d'un opérateur mobile.

**Choix.**

- L'adresse est lue une fois par requête, au rang que donne `API_TRUSTED_PROXY_HOPS` depuis la
  droite de `X-Forwarded-For`, et sert partout : limites, appareils, journal. Par défaut, celle
  du pair TCP.
- Le site n'a plus qu'une fonction d'appel de l'API, qui transmet l'adresse et l'appareil du
  visiteur. Un test refuse tout autre `fetch`.
- Une session valide compte la personne et son école, jamais l'adresse. Sans session, l'adresse
  a un plafond large, et seuls les secrets faux rencontrent la petite limite.
- Une école vaut vingt personnes à plein régime (6 000 requêtes par minute) : elle ne prend pas
  tout le service, mais des centaines de familles peuvent ouvrir les bulletins le même soir.
- Un `429` pendant la prolongation d'une session se traite comme une panne passagère : la
  session reste.

Le détail et les réglages sont dans [garde-fous-reseau.md](../runbooks/garde-fous-reseau.md).

## 34. Une pièce citée est une pièce lisible

**Constat.** Une dépense, un versement de paie ou un justificatif cite un document par son
identifiant.

**Choix.** Ces modules appellent la règle de lecture des documents
(`module_document::acces::est_lisible`) au lieu d'en écrire une seconde. Une remise ne cite pas
de document : ses pièces s'y rattachent par le module Documents, qui contrôle déjà le droit.
