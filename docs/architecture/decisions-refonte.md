# Décisions d'architecture de la refonte

| Élément | Valeur |
|---|---|
| Date | 24 au 26 décembre 2026 |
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

**Conséquence.** Un module lit les données d'un autre par les définitions communes de
[`contrats-modules.md`](contrats-modules.md), sans y écrire. Deux gestes font exception,
chacun dans un seul fichier : un avoir libère des affectations de la caisse (§ 21), un
justificatif d'absence dépose sa pièce. Une même base de code reste déployée en un seul
binaire.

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
n'est proposé par défaut. Créer, approuver et verser un cycle reviennent à trois personnes
différentes ; une école qui n'en a que deux suit le § 75.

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

## 13. PDF ouverts par un lien signé, servi par l'API

**Constat.** Six stories (US-12-06, US-14-06, US-21-06, US-21-08, US-22-06, US-22-08)
demandent que les bulletins, fiches de paie, reçus et factures se téléchargent par une URL
signée à durée limitée, et que chaque accès soit audité. Une URL signée ordinaire mène à un
fichier déjà prêt : elle reste bonne après le retrait d'un droit, et son usage ne laisse
aucune trace.

**Choix.** `POST /downloads` échange une session contre un lien de cinq minutes vers un seul
document. L'API le sert elle-même et ne lui fait pas confiance :

- Le lien porte la session, la personne, l'école, le chemin et l'échéance, sans donnée
  personnelle. Son type de jeton est propre : aucun autre n'est admis à cette adresse, et
  celui-ci n'est admis nulle part ailleurs.
- Il n'accorde aucun droit. À l'usage, l'API vérifie la signature et l'échéance, puis rejoue la
  demande sur la route directe avec un accès interne à cette session. Session encore ouverte,
  abonnement, droit, périmètre, lien avec l'élève et journal d'audit sont donc ceux de
  l'instant, et ces contrôles n'existent qu'une fois dans le code.
- Lien expiré, modifié, ou session fermée depuis : toujours `401 DOWNLOAD_LINK_EXPIRED`, sans
  dire ce qui a manqué. Droit retiré depuis : la réponse de la route directe.
- Seuls sont admis un bulletin, une fiche de paie, une facture, un avoir, un reçu de paiement ou
  de remboursement, et les factures et reçus de l'abonnement, vus de l'école ou de la plateforme.
  Un fichier qui en réunit plusieurs (les bulletins d'une classe, les fiches d'une paie) et les
  exports de rapports gardent leur route directe, avec la session.
- Le jeton ne s'écrit nulle part : le journal technique et les mesures ne gardent que le
  gabarit de la route, l'audit nomme le document et la personne.

Le site demande le lien en un seul endroit (`web/src/lib/api/client.ts`). La route directe
reste, pour les applications déjà installées. Les fichiers déposés gardent l'adresse signée de
leur stockage, de cinq minutes elle aussi : ils peuvent peser plusieurs mégaoctets.

**Conséquence.** Qui reçoit le lien dans les cinq minutes ouvre ce document, et l'accès
s'inscrit au nom de la personne qui l'a demandé : c'est le propre d'une URL signée. Se
déconnecter le ferme aussitôt. Un mandataire placé devant l'API ne doit pas garder l'adresse
complète de `/api/v1/downloads/` dans ses journaux.

Un téléphone ouvre le lien sans session : l'ouverture compte pour la personne que le lien
nomme, comme au § 33. Le soir des bulletins, les familles qui partagent l'adresse d'un opérateur
ne partagent donc pas leur limite. Un lien faux ou expiré ne nomme personne : il compte pour
l'adresse.

## 14. L'abonnement est contrôlé à l'assemblage

**Constat.** Le contrôle des modules souscrits existait, sans être branché : une école
pouvait utiliser un module qu'elle ne payait pas.

**Choix.** `api::application` entoure tous les modules d'une seule garde : un module non
souscrit répond `403 MODULE_NOT_SUBSCRIBED` avant d'atteindre son code. L'accueil et les
modules de base (établissement, élèves, personnel) restent ouverts. La synchronisation
mobile applique la même règle à chaque saisie. Un rapport demande aussi le module dont il
montre les données. `GET /me` donne la liste des modules ouverts ; les clients masquent le
reste. Les tests portent sur l'application assemblée, telle qu'elle est servie.

**Conséquence.** Sans abonnement en cours, aucun module n'est fermé : une école en cours de
mise en place n'est pas bloquée. Un abonnement qui finit, ou qui reste impayé après la
période de grâce, ferme l'école entière, pas un module à la fois (§ 55).

## 15. Un rôle limité à des classes n'ouvre pas les données communes

**Constat.** Un rôle peut être limité à certaines classes (US-03-03). Les données sans
classe (paie, contrats, dépenses, journal d'audit, liste des comptes) s'ouvraient
pourtant à lui, car seule la permission était vérifiée.

**Choix.** `Acteur::ouvrir_etablissement` exige une permission sans limite de portée. Un
guichetier limité lit encore les frais, les taux et les modes de paiement, dont il a
besoin pour encaisser ; il ne peut pas les modifier.

Un document de l'établissement est une donnée commune : un rôle limité à certaines classes
le lit, sauf s'il est réservé (§ 67), sans en déposer ni en supprimer. L'enseignant dépose
pour sa classe ou ses élèves.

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

**Choix.** La confirmation vaut pour tous, second facteur ou non. Le site la demande, puis
reprend l'action ; elle dure cinq minutes.

- Pour l'argent : approuver ou verser une paie, approuver son annulation, verser une fiche
  restée due, signaler un virement revenu, noter le remboursement d'une avance ; annuler un
  paiement, une facture ou une dépense payée ; établir un avoir ; approuver ou verser un
  remboursement.
- Pour les droits : donner un rôle sensible, en changer la portée, le promettre dans une
  invitation, modifier ou réactiver un rôle personnalisé sensible, rouvrir un compte qui en
  retrouve un, envoyer à un membre un lien de mot de passe, ajouter un second facteur depuis
  une session, ouvrir l'école au support.
- Pour les données : demander un gros export, demander ou télécharger la copie d'une école.
- Pour la plateforme : trancher une demande d'inscription, donner ou retirer un de ses rôles,
  changer ses réglages, autoriser le remplacement d'un second facteur.

Dans une école, refuser le support ou retirer un rôle reste immédiat. Créer un rôle sensible
ne demande rien : personne ne le porte encore. Trois gestes veulent un code, pas seulement le
mot de passe, parce qu'ils touchent au second facteur lui-même : le remplacer, renouveler ses
codes de secours, et changer de mot de passe quand il est actif.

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
ou son absence, dans la fenêtre de décision. Une famille n'en voit aucune, même quand elle voit
le paiement.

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

- Les textes que l'école ajoute à ses factures (sa maxime, ses conditions de paiement, ses
  coordonnées bancaires, le bas de page) sont ceux du jour de l'émission : changer de banque ne
  réécrit pas une facture déjà remise.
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

**Choix.** Il est obligatoire pour la plateforme, et dans une école active pour le
propriétaire, le promoteur, le comptable et toute personne dont un rôle, fourni ou
personnalisé, agit sur l'argent : un rôle personnalisé n'est pas un moyen de s'en passer.
Encaisser, dépenser, fixer un frais, un taux ou un salaire, préparer ou verser une paie en
font partie ; lire, ou approuver une paie, non. Chacun l'active à sa prochaine connexion ; les
sessions ouvertes ne sont pas coupées. L'ajouter depuis une session demande de confirmer son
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
  a un plafond large ; un mot de passe, un code ou un lien refusé compte en plus contre une
  petite limite.
- Les deux pages qui servent sans compte ont chacune leur limite par heure et par adresse :
  cinq demandes d'inscription, cent vingt bulletins vérifiés.
- Dix fois par minute et par personne pour ce qui coûte cher : les exports, le calcul d'une paie,
  la génération des bulletins d'une classe, les fichiers qui en réunissent plusieurs.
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

## 35. Les valeurs visuelles s'écrivent à un seul endroit, et la CI le vérifie

**Constat.** Trente valeurs visuelles étaient écrites dans les composants : quatre fonds `bg-white`, des tailles de texte (11, 15 et 22 px, chiffres qui suivent la largeur, unités), des rayons (4, 5, 7 et 26 px) et deux halos de champ. Rien n'empêchait d'en ajouter. L'option active des menus, des listes et des recherches n'avait qu'un fond pâle, à 1,1 pour 1 ; il en faut 3 (WCAG 1.4.11).

**Choix.**
- Chaque valeur a un jeton nommé d'après son rôle dans `web/src/app/globals.css` : `papier` (ce qui s'imprime, blanc aussi en sombre), `pouce`, `etiquette`, `chiffre`, `case`, `halo`… La liste et la règle sont dans `docs/ux/design-system-states.md`.
- `web/tests/unit/jetons.test.ts` relit toutes les sources de `web/src` et refuse une couleur, une taille de texte, un espacement hors de l'échelle, un rayon ou une ombre écrits ailleurs. Quatre exceptions y sont nommées avec leur raison : la couleur de l'onglet, son icône, les chiffres tracés dans les dessins de la connexion et des erreurs, la taille d'un montant calculée d'après sa longueur.
- La feuille de style ferme les échelles livrées par Tailwind (`--color-*: initial`, puis `text`, `radius`, `shadow`) : une classe comme `bg-red-500` ou `text-sm` ne produit plus rien. Les anciens noms (`brand`, `neutral`, `surface`…), que plus aucun écran n'employait, sont retirés.
- L'option active porte un trait plein de 3 px à gauche (`trait-actif`), sarcelle, ou rouge sur une action qui détruit : 6,2 pour 1 au moins en clair, 6,8 en sombre ; 5,4 et 6,7 en rouge. Un trait plutôt qu'un contour : la direction artistique refuse les cadres, et un contour qui suit la souris d'une ligne à l'autre serait lourd. Il est tracé par une bordure, donc il reste visible quand le système impose ses couleurs (contraste forcé).
- Sur une surface à l'encre (onglet ouvert, prochaine étape de la mise en service, notification brève), le contour de focus est clair : la sarcelle n'y donnait que 2,1 pour 1.

## 36. Une caisse réservée à ses caissiers

**Constat.** Toute personne qui peut encaisser ouvrait n'importe quelle caisse : l'école ne pouvait pas dire qui en répond.

**Choix.** Une caisse a une liste de caissiers. Vide, elle reste ouverte à toute personne qui encaisse : rien ne change pour les caisses existantes. Remplie, elle vaut pour tout le monde, propriétaire compris ; qui configure les caisses peut s'y ajouter, et l'audit le garde.

- La liste vide ouvre la caisse à tous : elle n'est donc jamais le résultat d'un effacement. Un caissier suspendu, ou qui n'encaisse plus, reste dans la liste, où l'écran le signale. La caisse reste alors fermée plutôt qu'ouverte à tous.
- La base rattache l'appartenance à l'école, pas le compte : le membre d'une autre école y est impossible.
- L'ouverture relit la liste après avoir verrouillé la caisse : un retrait en cours d'enregistrement l'emporte.
- L'audit garde des identifiants : le libellé d'un compte sans fiche est son adresse e-mail, que le journal ne doit pas retenir.
- Le site n'envoie la liste que si elle a changé : une caisse dont un caissier est parti se renomme ou se ferme sans buter sur lui.

**Limite.** La liste règle l'ouverture. Une fois la caisse ouverte par l'un de ses caissiers, une autre personne qui a `payment.create` peut encore y encaisser ou la clôturer, comme avant.

## 37. Un salaire se verse fiche par fiche, une paie s'annule par son inverse

**Constat.** Un cycle n'avait qu'un versement global : l'échec d'un seul virement ne pouvait être ni noté, ni signalé. Et un cycle approuvé s'annulait d'un geste de la personne qui l'avait approuvé, sans écriture inverse ni second regard ; versé, il ne s'annulait plus.

**Choix.** Chaque fiche a ses tentatives de versement, une seule en vigueur, garanti par la base. Le versement global reste : c'est l'ordre passé à la banque.
- Le versement ne fait plus partie de l'instantané de la fiche (depuis `FDP-2`) : il arrive après l'émission. L'empreinte ne change donc jamais, qu'un virement revienne ou que la paie soit annulée. Les fiches `FDP-1` gardent la leur ; `FDP-3` admet une fiche sans contrat, pour une somme exceptionnelle.
- Une avance n'est imputée qu'au versement réel de la fiche qui la retient ; d'ici là elle lui est réservée (`employee_advance_reservations`), et aucune autre paie ne retient la même somme.
- Un correctif compte le mois comme réglé. Pour un salaire encore dû, il ferait d'une somme jamais reçue un trop-perçu : ce salaire se verse d'abord, ou l'employé est écarté du correctif avec un motif.
- L'annulation d'une paie approuvée demande deux personnes. La demande est ouverte à qui prépare la paie comme à qui l'approuve : une petite école n'a souvent qu'un approbateur, qui ne pourrait sinon jamais approuver sa propre demande.
- L'état `applied` d'un cycle inverse n'est ni `approved` ni `paid` : tout ce qui cherche une paie à verser ou versée (caisse, révision de salaire, saisie des heures) l'ignore de lui-même.
- Ce qui a été versé devient une avance datée dans le mois annulé : la paie qui remplace ce mois ne verse que la différence.
- La base refuse d'annuler un cycle approuvé sans cycle inverse appliqué, et des montants négatifs ailleurs que dans un cycle inverse.

**Conséquence.** Un virement qui revient après l'annulation ne se signale plus sur la fiche : la somme rentrée se note comme un remboursement.

## 38. Un téléphone suit sa session

**Constat.** Un jeton de Firebase ou d'Apple permet d'écrire à un téléphone, et reste valable après la déconnexion. Laissé en place, il ferait sonner le téléphone d'un ancien employé, ou celui d'un parent pour une école qu'il a quittée. Une session se ferme par dix chemins différents (déconnexion, changement d'école, mot de passe réinitialisé, membre retiré, école suspendue…).

**Choix.** Le jeton est lié à la session du téléphone. Un déclencheur sur `sessions` le retire quel que soit le chemin, le worker retire chaque heure ceux des sessions arrivées à échéance (elles ne changent pas d'état), et l'envoi revérifie de toute façon la session, le membre et le compte. Un jeton retiré est effacé ; seule son empreinte reste, pour reconnaître le téléphone qui revient. Un jeton n'a qu'un compte et une école : l'inscription dans l'un le retire à l'autre.

Un message ne contient qu'un titre figé dans le code. Le texte de la notification n'y entre jamais : il ne peut donc pas se retrouver sur un écran verrouillé, chez Google ou chez Apple, même si un module y met un nom par erreur.

Un jeton n'est condamné que par un refus qui le vise lui (`UNREGISTERED`, `BadDeviceToken`…). Une clé révoquée ou un identifiant d'application faux ne retirent aucun téléphone : une erreur de réglage ne doit pas rendre toute une école muette. « Trop de messages » (429) ne vise qu'un téléphone : les autres sont prévenus tout de suite, alors qu'une panne arrête les envois vers ce fournisseur jusqu'à la reprise.

Le worker seul détient les clés. L'API n'a que deux identifiants publics, qui lui suffisent à annoncer le canal ; un réglage incomplet arrête le worker et nomme ce qui manque.

**Conséquence.** Après une connexion ou un changement d'école, l'application réinscrit son jeton. Si le worker s'arrête entre l'accord du fournisseur et l'écriture du résultat, le message repart : le téléphone remplace le premier (même `tag` ou `apns-collapse-id`) au lieu d'en montrer deux. Apple n'accepte que HTTP/2 : la bibliothèque HTTP l'active, et l'API accepte donc aussi HTTP/2 sans TLS sur son port interne ; derrière le répartiteur, rien ne change.

## 39. Mesurer la base sans l'interroger à chaque lecture

**Constat.** `/metrics` ne disait rien de la base ni de la file du worker, qui n'a pas de port. Lire la base à chaque
appel de `/metrics` ferait attendre la collecte pendant une panne, au moment où elle sert le plus.
**Choix.** Une tâche de l'API refait un relevé toutes les quinze secondes, avec sa propre connexion : une réserve de
connexions épuisée n'est pas prise pour une base en panne. `/metrics` montre le dernier relevé. Base en panne :
`db_up 0`, et les autres mesures lues en base disparaissent, car un zéro rassurerait à tort. Le worker note son passage
en base, seulement s'il vient de lire la file ; l'API expose l'âge du dernier. La file reste fermée à `app_rw` : des
fonctions `SECURITY DEFINER` ne lui rendent que des totaux par type, toutes écoles réunies.

## 40. Les règles d'alerte sont du code testé

**Constat.** Une règle qui lit une mesure renommée ne se déclenche plus jamais, sans erreur.
**Choix.** `infra/alertes/regles.yml`, le tableau de bord, le runbook et les mesures exposées sont comparés par un test
du serveur : nom, seuil, durée, gravité, propriétaire, procédure, existence de chaque mesure. Changer l'un sans les
autres casse la CI.

## 41. Le propriétaire des tables voit toutes les écoles, et c'est écrit

**Constat.** L'isolation est forcée : elle s'applique aussi au propriétaire des tables. Il en a pourtant besoin pour migrer, sauvegarder, et prêter ses droits aux fonctions `SECURITY DEFINER` (chercher les écoles d'un compte avant qu'une seule soit choisie). Sur les postes et en CI, il est superutilisateur et y échappe. Le compte maître d'Amazon RDS n'en est pas un et ne peut pas le devenir : essayées avec un compte de mêmes droits, onze migrations échouaient, et avec elles la connexion et la sauvegarde.

**Choix.** Une politique nommée, `proprietaire`, vise le seul propriétaire de chaque table (migration `0031`, reprise par `isoler_table`). Retirer `FORCE` aurait eu le même effet sans rien dire ; ici, tout autre compte reste isolé, y compris un futur propriétaire. L'exemption se lit dans `pg_policies`, et un test refuse qu'elle vise un autre compte.
- La migration `0002` retirait ses droits à `app_rw` dans tous les cas, ce que seul un superutilisateur peut demander. Elle ne le fait plus que s'il en a trop. C'est une migration déjà appliquée ailleurs : `migrate` reconnaît son ancienne empreinte, et refuse toujours toute autre différence.
- La CI rejoue tout avec des comptes de mêmes droits que RDS : migrations, connexion, isolation, sauvegarde, restauration par un autre compte.

**Conséquence.** `pg_dump` se lance avec `--enable-row-security` ; une table sans cette politique fait échouer la sauvegarde au lieu de la rendre partielle. Le détail est dans [`multi-tenant-rls.md`](../runbooks/multi-tenant-rls.md) § 2.2.

## 42. Le premier accès à la plateforme vient de l'exploitation

**Constat.** Un établissement est créé par la plateforme, et ses comptes sont invités par lui. Rien ne donnait le tout premier accès : il aurait fallu écrire en base à la main, avec un mot de passe choisi pour quelqu'un d'autre.

**Choix.** L'image du worker contient `compte-plateforme`, lancé comme `migrate`, avec le compte propriétaire de la base. Il donne ou retire un rôle de plateforme à une adresse, et l'inscrit au journal d'audit. Il ne crée ni n'affiche aucun mot de passe : la personne le choisit par « Mot de passe oublié », ce qui prouve son adresse, puis active son second facteur.
- Une session appartient toujours à un établissement. Les comptes de la plateforme ont donc le leur, « Administration de la plateforme », sans aucune donnée d'école. Ce n'est pas une école : il ne paraît pas dans leur liste, ne compte dans aucun total et ne s'abonne pas.
- Personne ne ferme l'établissement par lequel passe sa propre session (`409 OWN_TENANT`) : fermer celui-là couperait la plateforme à tous.
- Les rôles suivants se donnent depuis la plateforme, avec le même principe : un compte nouveau naît avec un mot de passe que personne ne connaît, et la personne reçoit un lien. Personne ne change ses propres rôles, et le dernier super-administrateur ne se retire pas.

**Limite.** Il faut un fournisseur d'e-mail en service pour que ce premier accès aboutisse.

## 43. Lire les séances, puis leurs noms

**Constat.** Placer un cours relit tout l'emploi du temps de l'année, avec les noms de la classe, de la matière, de l'enseignant et de la salle. Dans une seule requête de onze tables, PostgreSQL se trompait d'ordre : une requête préparée garde un plan calculé pour l'école moyenne, qui prévoit une séance là où une grande école en a 2 400. Selon les écoles voisines, le même geste prenait de 0,1 à plusieurs secondes ; en CI, un seul essai durait 640 s.

**Choix.** Une première requête choisit les séances. Une seconde série lit chaque nom une fois, par identifiant (`avec_libelles`), et le serveur assemble. Le travail suit le nombre de séances quel que soit le plan retenu.

Mesures du 25 décembre 2026 : PostgreSQL 17, base de 180 écoles remplies par les tests de trois modules, classe et créneaux d'une école de 60 classes et 2 400 séances, requête HTTP entière, médiane ; deux passages à tour de rôle sur une machine occupée.

| | Requête d'origine | Séances choisies d'abord, noms joints | Deux lectures |
|---|---|---|---|
| Placer un cours, conflits compris | 167 et 230 ms | 224 et 586 ms | **157 et 143 ms** |
| Vue d'ensemble de l'année | 577 et 866 ms | 568 et 3 202 ms | **464 et 319 ms** |
| Publier une classe | 184 et 177 ms | 196 et 351 ms | **123 et 107 ms** |

La colonne du milieu est la version livrée quelques heures plus tôt : elle avait réglé le cas de la CI, pas celui d'une base partagée. Une mesure se fait donc avec d'autres écoles dans la base.

## 44. Ce qu'un téléphone ne garde pas

**Constat.** L'application garde la dernière réponse de chaque écran pour la relire sans réseau. Un
salaire, le motif d'une absence (souvent médical) et chaque nom cherché par la direction y seraient
restés. Un PDF ouvert laissait aussi une copie jusqu'à la déconnexion.

**Choix.** Fiches de paie, assiduité d'un élève, justificatifs, documents de l'école et recherche de
noms se lisent sans rien écrire (`enLigne`, dans le lecteur de chaque application). Sans réseau,
l'écran dit pourquoi il est vide au lieu d'afficher une erreur. La copie d'un document ouvert est
effacée quand on referme la visionneuse, et au lancement suivant si le système a fermé
l'application entre-temps. Le sélecteur d'applications ne montre aucun écran.

**Conséquence.** Une fiche de paie demande une connexion à chaque lecture. Pour la garder, la
personne l'enregistre elle-même depuis la visionneuse.

## 45. Une liste dit ce qu'elle ne montre pas

**Constat.** Huit listes rendaient tout, ou s'arrêtaient à 50 ou 200 lignes sans le dire, comme les bulletins d'une classe à 500. À 200, les crédits les plus récents disparaissaient. Des sélecteurs du site et l'application iPhone lisent ces routes sans demander de page.

**Choix.** Même enveloppe partout, cent éléments au plus, total exact même sur une page vide, ordre terminé par l'identifiant. Sans `page_size`, ces routes en rendent cent et non vingt-cinq : un téléphone déjà installé ne perd rien tant que la liste tient en une page. Un choix dans une longue liste cherche sur le serveur, et le sélecteur écrit « 20 premiers sur 101 : précisez votre recherche ».

La recherche de ces listes lit chaque ligne au lieu d'un index : elles ont la taille d'une école ou de la plateforme, pas celle d'un journal. Elle nomme elle-même les capitales accentuées, car `lower` les laisse telles quelles dans une base de locale `C` : « Électronique » restait introuvable par « electronique ».

**Écarté.** Une migration avec une colonne normalisée ou un index. Les comptes et les établissements viennent de fonctions `SECURITY DEFINER` (`Function Scan` dans le plan) : aucun index ne s'y applique. Compter les cours qui contiennent deux mots, parmi deux mille, prend 28 ms au mieux et 50 ms en médiane de cinq passages, sur une machine de développement chargée (un passage à 978 ms). Ce n'est pas une mesure sous charge.

## 46. Un échéancier se range à côté de la facture

**Constat.** Les échéances ne se réglaient que par frais, pour toute l'école. Accorder des dates à une seule famille demandait de réécrire les échéances d'une facture émise, donc immuable.

**Choix.** L'échéancier a ses propres tables, en ajout seul. La facture garde les échéances de son émission : retirer l'échéancier suffit à y revenir. Une vue, `echeances_en_vigueur`, dit lesquelles comptent, et tout ce qui parle d'échéance la lit : retards, rappels, soldes, guichet, accueil, rapports, familles, facture imprimée.

- Un échéancier n'enregistre aucun paiement : son état se déduit du solde de la facture. Il ne peut donc jamais réclamer plus ni moins que la dette.
- Un paiement règle les premières dates, son annulation les rouvre. Un avoir baisse les dernières : la famille garde les dates proches qu'elle a acceptées. Les échéances des frais, elles, restent couvertes dans l'ordre par un avoir (§ 21).
- Si un paiement fait avant l'accord est annulé, la somme redevient due à part, à la première date accordée ; ce qui a été convenu ne change pas.
- Un échéancier remplacé, retiré ou emporté par l'annulation de la facture garde sa ligne, avec qui l'a clos et pourquoi.
- Il se décide seul, à la différence d'une remise : il ne fait rien perdre à l'école. La famille en est prévenue, et lit le motif, jamais l'auteur.

**Limite.** Un échéancier porte sur une facture. Une famille qui en a plusieurs en reçoit un par facture.

## 47. Une invitation rend l'accès qu'elle annonce, rien de plus

**Constat.** Inviter un ancien membre lui rendait tous ses anciens rôles et la propriété de l'école, sans contrôle ni confirmation, alors que l'écran n'en annonçait qu'un. Le réinviter avec son ancien rôle échouait.

**Choix.** Ses anciens rôles sont retirés à l'acceptation, et le journal les nomme (`roles_removed`). Une invitation envoyée avant le retrait de l'accès ne vaut plus rien. Rouvrir un compte sans invitation est un autre geste, qui choisit ses rôles (§ 60).

## 48. Une bascule d'école vaut une connexion

**Constat.** Elle ouvre une session neuve de trente jours, comme une connexion, sans vérifier que le second facteur imposé est actif.

**Choix.** Elle est refusée tant que le second facteur imposé n'est pas actif. La réponse est celle d'une session finie, que le site et les téléphones savent déjà traduire en « Se reconnecter » ; c'est la connexion qui propose de l'activer.

## 49. À l'étroit, rien ne disparaît sans fiche

**Constat.** Sous 768 px, des colonnes utiles disparaissaient (« Par » et « Attendu » d'une clôture, « Saisi par » d'un appel, dates d'un appareil), et le nom de l'école quittait la barre d'outils dès qu'un écran avait un parent ou que son titre défilait.

**Choix.**
- Une seule règle, dans `web/src/components/patterns/tableau.tsx`. Une colonne ne se cache que si la ligne mène à une fiche (`href`), qui la donne aussi. Sans fiche, elle reste entre 768 et 1023 px, et le téléphone l'écrit en petit : « Libellé : valeur ». `mobile: "precision"` demande cette écriture même avec une fiche, pour un nombre ou un nom qui ne dirait rien seul. Une case vide ou un tiret ne s'écrit pas au téléphone. Un total de plusieurs sommes nomme chacune.
- Au téléphone, la barre d'outils a deux lignes dans la même hauteur (52 px) : l'école au-dessus, le retour ou le titre en dessous. En haut, parce qu'une feuille modale ouverte s'arrête à 40 px du bord : on voit encore dans quelle école on écrit. Un nom trop long se coupe avant son dernier mot, qui distingue deux écoles d'un même réseau. De 768 à 1023 px, l'école et le titre rappelé partagent une ligne : la recherche se réduit à 192 px, et le titre cède la place avant l'école.
- Le livre de paie, qui a sa propre mise en page au téléphone, y donne aussi son total général, rubrique par rubrique.
- Entre 768 et 1279 px, un tableau n'a qu'environ 700 px : à 1024 px, la barre latérale prend le reste. Une colonne qui n'y tient pas passe alors sous le titre de la ligne (bénéficiaire d'une dépense, adresse d'un appareil) ou, si la fiche la donne, attend 1 280 px (numéro d'une inscription, maximum d'une évaluation).
- Sous 768 px, un tableau n'a plus d'en-têtes : le même tri se choisit dans un menu « Trier », qui dit ensuite la colonne et le sens.
- Les actions d'un en-tête ne dépassent jamais l'écran : une troisième passe à la ligne.
- Le lien d'une ligne de tableau est un bloc. En ligne autour d'une pastille et d'un nom, un navigateur lui calcule un contour de focus et ne le peint pas : au clavier, on ne voit plus sur quelle ligne on est.
- L'aide des touches du clavier dépend du pointeur (`pointer-coarse:hidden`), plus de la largeur : un ordinateur agrandi à 200 % a toujours un clavier.

**Preuves.** `web/tests/e2e/07-telephone.spec.ts` (360, 412 et 640 px, puis 768 et 1 024 px pour les listes larges ; nom de l'école entier, en haut et en bas de page ; données des tableaux sans fiche comparées à celles de 1 280 px), `web/tests/e2e/11-clavier.spec.ts` (à chaque arrêt, l'écran est photographié avec puis sans le repère de focus : le style calculé ne suffit pas), `web/tests/unit/coque.test.tsx`, `web/tests/unit/composants-socle.test.tsx`.

## 50. La documentation de l'API se tire du code et des tests

**Constat.** Aucune documentation OpenAPI n'existait. Annoter quatre cents routes à la main
aurait été long, et vite faux.

**Choix.** `scripts/api/openapi.mjs` lit dans le code les routes, les droits, les paramètres et
les corps attendus. Les réponses sont relevées pendant les tests : noms de champs et types,
jamais une valeur. Aucune dépendance ajoutée. La CI refuse un fichier qui s'écarte du code en
nommant l'écart, et un test échoue si la réponse qu'il reçoit n'est pas documentée.

**Conséquence.** Une route sans aucun test de réussite se voit : son contenu est marqué inconnu.
Le relevé se rejoue après un changement de réponse, en une commande
([docs/api/README.md](../api/README.md)).

**Écarté.** `utoipa`, prévu à l'origine : ses annotations décrivent ce que l'on croit rendre, pas
ce que l'on rend.

## 51. Un décompte ne se déduit pas d'une page

**Constat.** L'écran comptait lui-même les absences et les heures qu'une paie reprend, à partir de la liste complète du mois. Dès que la liste se lit par pages, ce compte devient faux sans rien dire, et la paie n'aurait plus demandé les jours de travail du mois si la première absence était en page 2.

**Choix.** Le serveur compte (`summary`), pour tout le mois ou pour ce qu'un cycle reprend (`run_id`). L'écran du cycle demande une seule ligne et ne lit que ce décompte.

Trois listes d'un cycle restent d'un seul tenant, cent employés au plus : virements refusés, salaires restés dus, sommes à récupérer. Au-delà, l'écran l'écrit (« Seuls 100 employés sur 240 sont affichés ») et dit comment atteindre les autres : la recherche, le versement des premiers, l'onglet « Avances ».

## 52. Une pièce que l'on ne peut pas ouvrir ne se cite pas

**Constat.** `document_id` sortait pour toute personne qui lit le cycle, même quand le document lui est fermé ; l'écran n'en faisait rien.

**Choix.** Le serveur vérifie la pièce avec la règle des documents (`module_document::condition_acces!`) avant de la citer, en une requête par page. L'écran n'a donc rien à deviner : une pièce citée s'ouvre. L'employé qui lit sa fiche n'en voit aucune, même s'il lit les documents de l'école : un bordereau porte souvent les salaires de tous.

## 53. Un avis dit qu'une chose a changé, pas laquelle

**Choix.** Trois événements, un seul réglage pour l'employé (« Suivi de votre fiche de paie ») : salaire resté dû, salaire versé, fiche annulée. Ni montant, ni motif de la banque ou de l'école. Le type des familles s'appelle `invoice.discount` parce que l'iPhone déjà installé ouvre les paiements d'après le domaine `invoice`. Au téléphone, écran verrouillé : « Fiche de paie à consulter », « Décision de l'école à consulter ».

## 54. Une école demande elle-même son inscription

**Constat.** Une école n'entrait que créée à la main par la plateforme, alors que la demande
d'inscription (FR-SAAS-001 à 003) est P0. Un formulaire ouvert à tous peut aussi servir à savoir
quelles écoles sont connues, à écrire à des tiers ou à remplir la base.

**Choix.** Demander est libre, ouvrir reste un accord de la plateforme. Accepter crée l'école « en
configuration » et invite son responsable, dans la transaction de la décision.

- Le dépôt répond toujours la même chose, dans le même délai. L'accusé ne reprend rien de la
  saisie : l'adresse peut être celle d'un autre. Cinq demandes par heure et par adresse réseau,
  trois par jour et par adresse e-mail.
- Un envoi répété après une coupure rend la même référence, et la plateforme ne voit qu'une
  demande.
- L'état se lit par le lien envoyé à l'adresse de la demande. Qui l'a perdu le redemande avec sa
  référence, sans que l'écran dise si la demande existe.
- Un doublon probable, par le nom ou l'e-mail, se signale sans bloquer. L'adresse n'est comparée
  qu'aux autres demandes et aux invitations de premiers administrateurs : la plateforme n'apprend
  pas qu'une personne a un compte dans une école.
- Une mise en attente pose une question ; le demandeur y répond depuis son lien. Une décision
  prise sans avoir lu la réponse échoue (`version`).

**Conséquence.** Ce qui est confié pour étudier la demande ne sert à rien d'autre : l'adresse, le
téléphone et l'effectif ne remplissent pas l'identité de l'école, qui les ressaisit. La demande
s'efface quatre-vingt-dix jours après la réponse de la plateforme ; sans réponse, elle reste.
Refusée, elle ne se rouvre pas : de nouveaux éléments font une nouvelle demande.

## 55. Fermer une école, c'est aussi le lui dire

**Constat.** Une école suspendue, à la main ou par une échéance, l'apprenait en ne pouvant plus se
connecter. Le rappel d'avant disait que la période se terminait, pas que l'accès se fermait.

**Choix.** Un seul avis (`subscription.access_changed`), déposé dans la transaction du changement,
avec le motif et l'adresse où écrire : ouverture, suspension, réactivation, archivage, fin d'essai
ou d'abonnement, retour après règlement. Il est obligatoire et part par e-mail même école fermée,
puisqu'elle ne peut plus lire sa boîte. Le rappel dit si l'accès se ferme, et seulement dans ce cas.

Deux autres avis passent quand l'école est fermée : un message de la plateforme, et celui qui dit
que la copie de ses données est prête (§ 57). Un message de la plateforme part école par école, une
transaction chacune, qui note aussi que c'est fait : une panne au milieu n'oblige ni à tout
renvoyer, ni à deviner qui l'a reçu.

**Conséquence.** Le motif que la plateforme écrit est lu tel quel par l'école.

## 56. Ce que la plateforme fait pour elle-même s'écrit chez elle

**Constat.** Le journal d'audit est rangé par école. Une dépense de l'éditeur, inscrite dans l'école
de la session, se lirait dans le journal de cette école.

**Choix.** Dépenses, réglages, comptes et résultat s'inscrivent dans l'espace de la plateforme
(§ 42) ; ce qui concerne une école reste dans le sien.

- Le journal de la plateforme lit les deux par une liste fermée d'actions : ce qu'une école fait
  chez elle n'y entre pas.
- Une dépense ne se modifie ni ne s'efface, la base le refuse. Elle se corrige par une écriture
  inverse, datée du jour : un mois déjà rapporté ne change plus.
- Le résultat est l'encaissé moins le dépensé, devise par devise, sans jamais les additionner. Le
  facturé se lit à côté : une facture impayée n'est pas de l'argent.
- Le tableau de bord ne donne que des totaux. Il compte les traitements abandonnés sans montrer
  leur contenu, qui peut nommer un élève.

**Conséquence.** Une correction paraît dans le mois où elle est faite, pas dans celui de l'erreur.

## 57. Une école fermée rend ses données sans rouvrir

**Constat.** Une école suspendue ne se connecte plus (FR-SAAS-005), et ses données lui restent dues
(FR-SBS-006, BR-SBS-05). Ouvrir une session « limitée » obligerait chaque route, présente et à
venir, à la refuser.

**Choix.** Aucune session. La connexion continue de refuser ; au propriétaire seul, identité
prouvée, ce refus remet un ticket de trente minutes, d'un type que toutes les routes ignorent sauf
les quatre de la copie. Un oubli ailleurs ne peut donc rien ouvrir.

- Le droit suit la propriété de l'école, pas un rôle : la copie réunit la paie, les notes et le
  dossier médical, qu'aucun rôle ne lit ensemble. La plateforme peut la lancer, jamais la recevoir.
- Ce qui sort est une liste écrite, table par table et colonne par colonne, que des essais comparent
  à la base. Exporter « tout ce qui a un `tenant_id` » ferait sortir le prochain secret ajouté ; une
  liste que rien ne vérifie deviendrait incomplète sans que personne le voie.
- Les tableaux se lisent en un seul instant de la base : un reçu ne part pas sans son paiement. Les
  documents suivent par archives de 64 Mo environ, ce qui borne la mémoire et convient à une
  connexion lente. Une préparation interrompue reprend au dernier fichier joint.

**Écarté.** Un lien par e-mail à la place de la connexion : une boîte lue par un autre livrerait
toute l'école.

**Mesuré** sur 2 000 élèves et 1,2 million de lignes, avec un binaire non optimisé et un poste
occupé : quatre à neuf minutes, moins de 130 Mo de mémoire. Pendant ce temps, les gros exports de
rapports attendent leur tour. La procédure est dans
[donnees-d-une-ecole.md](../runbooks/donnees-d-une-ecole.md).

## 58. Aider quelqu'un à rentrer sans entrer à sa place

**Constat.** Un second facteur actif ne se remplaçait pas : dix codes de secours plus tard, la
personne était dehors. Et un administrateur doit pouvoir réinitialiser le mot de passe d'un membre
(FR-IAM-011).

**Choix.** Celui qui aide fait partir un lien à l'adresse du compte. Il ne voit ni ce lien, ni le
mot de passe choisi, ni un code.

- Un second facteur se remplace, il ne se retire pas : l'ancien sert jusqu'à ce que le nouveau soit
  actif. Depuis une session, il faut un code (§ 19). Sans téléphone ni code, le support de la
  plateforme autorise le remplacement : un lien d'une heure, et la personne donne encore son mot de
  passe. Chacune de ses écoles lit cette autorisation dans son journal.
- Un administrateur n'envoie un lien de mot de passe ni à lui-même, ni à qui a un droit qu'il n'a
  pas.
- Toute fonction qui touche au compte verrouille d'abord sa ligne, puis ses liens, puis ses
  sessions : deux gestes au même instant se suivent, et aucune session ne naît d'un mot de passe
  déjà changé.

**Conséquence.** Sans téléphone, il faut deux codes de secours : un pour se connecter, un pour
remplacer. Un administrateur de la plateforme ne se débloque pas seul : il en faut toujours deux.
Ce que le support vérifie est dans [incidents.md](../runbooks/incidents.md), § 4.5.

## 59. Où vaut un rôle se dit dès l'invitation

**Constat.** Une invitation donnait toujours toute l'école. Changer une portée demandait de retirer
le rôle puis de le redonner, donc de couper l'accès entre les deux.

**Choix.** L'invitation porte un ou plusieurs rôles, chacun avec sa portée. Celle d'un rôle déjà
donné se change sur place.

- Le surveillant n'a pas de portée par défaut (PRD § 9.2, « classes affectées ») : qui le nomme
  choisit ses classes ou, en toutes lettres, toute l'école.
- L'école dit si elle est privée, conventionnée ou publique. Le rôle de promoteur ne se donne que
  dans une école privée ; tant qu'elle n'a rien dit, rien ne se ferme.
- Pour un directeur, la maternelle et le primaire sont proposés là où il y a aussi un secondaire,
  sans être imposés : limité à des niveaux, il perd les comptes, le personnel et les réglages, qui
  valent pour toute l'école (§ 15). L'écran le dit avant de valider.

**Conséquence.** Ces règles valent pour ce qui se donne, pas pour ce qui est déjà tenu : un
surveillant ou un promoteur en place garde son rôle tel quel, jusqu'à ce que l'école le revoie.

## 60. Rouvrir un compte, c'est choisir ses rôles

**Constat.** Aucun écran ne rouvrait un compte désactivé ; une nouvelle invitation le faisait par un
détour.

**Choix.** Les rôles d'avant sont proposés, et ceux que l'on ne garde pas sont retirés. La propriété
de l'école ne revient que si on la rend expressément. Rendre un rôle, c'est le donner : mêmes
règles, même confirmation d'identité. Une invitation restée sans réponse à cette adresse s'annule.

L'accès d'un employé suit sa fiche, pas l'inverse. Suspendu dans le personnel, il se reprend dans le
personnel, et retrouve alors ses rôles sans choix à faire.

**Limite.** Un compte fermé pour toutes les écoles ne se rouvre pas depuis l'une d'elles.

## 61. Un écran laissé ouvert se couvre

**Constat.** Un poste d'école sert à plusieurs personnes. Celui d'un comptable, laissé ouvert, donne
à qui passe tout ce que son rôle permet de lire.

**Choix.** Trente minutes sans geste, dans aucun onglet, couvrent l'écran de qui touche à l'argent,
aux comptes, aux droits ou à la plateforme ; le serveur dit qui est concerné (`idle_lock`). Le mot de
passe l'ouvre, et la page est restée dessous avec ce qui y était saisi. Recharger, ouvrir un onglet
ou changer d'école ne le lève pas. Si une autre personne s'est connectée entre-temps, le site repart
de l'accueil.

**Limite.** Ce verrou protège un écran, pas un compte : le serveur garde ses propres limites de
session. Le délai est le même pour tous.

## 62. Une journée d'absence ne se compte qu'une fois

**Constat.** Une école peut faire l'appel de la journée et celui de chaque cours. Tous les totaux
additionnaient les deux : absent un jour de six cours, un élève avait sept absences.

**Choix.** Pour une classe et un jour, l'appel validé le plus large fait foi : la journée, sinon les
demi-journées, sinon les cours. La règle vit dans une seule fonction SQL, `appels_comptes`, que
lisent l'assiduité, les rapports, les bulletins et l'espace famille. Rien n'est effacé : chaque cours
manqué reste dans l'historique, marqué « hors total ».

- L'unité est dite. Une école qui ne fait que l'appel par cours compte en cours : « 6 cours
  manqués ». Les convertir en jours aurait demandé d'inventer une règle, et caché au parent ce que
  l'école a constaté.
- L'appel d'un cours revient à l'enseignant qui le donne, au titulaire de la classe ou à un rôle qui
  couvre la classe ; un collègue d'une autre matière le lit. Celui de la journée reste ouvert à tout
  enseignant de la classe. Le PRD permettait les deux lectures (§ 9.3, FR-TCH-008).

**Limite.** Présent à l'appel de la journée puis absent à un cours, un élève garde zéro absence au
total ; le cours manqué se lit dans l'historique, et ses parents sont prévenus. Une demi-journée
manquée compte une absence.

**Mesuré** sur 60 classes et un an (90 000 appels, 322 000 pointages), machine occupée : 0,3 s pour
choisir les appels à compter, 1,7 s pour le rapport de toute l'année.

## 63. Remplacer quelqu'un ne touche pas à son affectation

**Constat.** Remplacer un enseignant mettait fin à son affectation : au retour d'un congé, il fallait
tout refaire, et l'historique disait qu'il était parti.

**Choix.** Un remplacement est une ligne à part : un cours ou une classe, un remplaçant, un premier
et un dernier jour. Le droit se calcule au jour de l'école, à chaque demande : pendant ces dates le
remplaçant écrit et la personne remplacée ne fait que lire ; le lendemain tout revient, sans tâche de
fond.

- L'appel d'un jour appartient à qui tenait le cours ce jour-là : un remplaçant ne reprend pas celui
  d'avant son arrivée et ne touche plus à rien après son départ. La direction et la surveillance
  corrigent tout. Un nouvel enseignant définitif, lui, reprend les appels en retard de son
  prédécesseur.
- Un changement définitif se prévoit : l'affectation à venir a son propre statut, une par poste, et
  celle en place s'arrête la veille par le seul calcul des dates.
- Le motif est obligatoire. Il peut toucher à la santé : seul qui gère les affectations de la classe
  le relit. Ni l'avis envoyé aux enseignants, ni l'emploi du temps, ni la famille ne le portent.

**Conséquence.** Ce qui ouvre un droit passe par la règle datée (`socle/src/perimetre.rs`) : la table
des affectations, lue seule, donne la personne habituelle, pas celle du jour. Sans réseau, un
téléphone garde les données du remplacement jusqu'à son premier tirage après le dernier jour.

## 64. « Comptée » et « visible des familles » sont deux choses

**Constat.** Le calcul ne prend que les évaluations publiées. Dépublier pour cacher une note l'aurait
retirée du bulletin sans le dire.

**Choix.** Publier verrouille et compte ; une colonne à part dit si les familles voient. Masquer
demande un motif et ne change aucun résultat. C'est impossible dès qu'un bulletin publié d'un élève
noté s'en sert : la famille tient déjà le résultat.

La même prudence vaut pour les deux autres gestes qui touchent à une période passée :

- un maximum propre à une période est une exception écrite à part, donc un barème existant ne change
  pas ; il se fige dès que cette période a des notes publiées ;
- rouvrir une période qui a des bulletins publiés demande un motif, puis de l'accepter en
  connaissance de leur nombre. Ces bulletins ne bougent pas : une note modifiée ensuite demande un
  avenant.

**Conséquence.** Une note masquée se corrige sans que la famille en soit avisée.

## 65. Un bulletin imprimé se vérifie

**Constat.** Une école qui inscrit un élève venu d'ailleurs ne peut pas savoir si le papier est vrai.

**Choix.** Un code tiré au sort à la publication, figé dans l'instantané, mène par un code QR à une
page publique. Elle donne de quoi comparer le papier : école, année, période, classe, numéro, date,
pourcentage général et initiales de l'élève ; ni son nom, ni ses notes. Un bulletin remplacé par un
avenant est dit corrigé. Un code inconnu, un code mal écrit et un bulletin qui ne correspond plus à
son empreinte reçoivent la même réponse. L'école peut retirer ce code de ses bulletins.

Le dessin du code est écrit ici (`module-reportcard/src/qr.rs`), et ses tests le comparent à celui
d'une autre bibliothèque : une dépendance de plus n'était pas nécessaire.

**Conséquence.** L'adresse imprimée est celle du site au moment de l'impression. Changer de domaine
oblige à garder l'ancien : les codes déjà imprimés y mènent encore.

## 66. Ce qui est effacé disparaît aussi du stockage

**Constat.** Le logo de l'école garde ses versions, pour réimprimer un reçu à l'identique. La même
règle garderait des images d'enfants que l'école a retirées. Et le fichier d'un document supprimé
restait pour toujours dans le stockage.

**Choix.**

- Une photo par élève, facultative et sans version : remplacée ou retirée, elle est effacée
  aussitôt, et le journal n'en garde que l'empreinte. Sur un bulletin, si l'école le veut,
  l'instantané ne retient que sa place : retirée de la fiche, elle l'est aussi des réimpressions.
- Le fichier d'un document supprimé s'efface trente jours plus tard au moins : la base refuse un
  délai plus court. Un envoi que personne n'a confirmé ne reste qu'un jour.
- La fiche et le journal demeurent : on sait ce qui a existé, qui l'a supprimé et quand le contenu a
  disparu.

**Limite.** Le délai vaut pour toutes les écoles. Rien d'autre ne s'efface : les durées légales
attendent l'avis juridique (Q29). Ce que gardent encore le stockage et les sauvegardes est dans
[infrastructure.md](../runbooks/infrastructure.md), § 4.1.

## 67. Un document qui montre un salaire suit la règle du salaire

**Constat.** Un contrat déposé sur la fiche d'un employé s'ouvrait à qui lit les contrats sans voir
les salaires. Un bordereau de virement, rangé dans les documents de l'école, montrait à toute
l'équipe le nom et le salaire de chacun.

**Choix.** Un contrat et une preuve de paiement des salaires sont réservés d'office à `salary.read`,
où qu'ils soient rangés. Citer un document de l'école comme preuve d'un versement suffit à le
réserver. Une pièce d'identité et un document de santé le sont toujours, sans que personne ait à y
penser.

- Le site reconnaît un fichier à ses premiers octets (PDF, JPEG, PNG) et refuse d'afficher le reste,
  quel que soit le type annoncé.
- Ce que l'école a émis (bulletins, reçus, fiches de paie) se lit dans le dossier de l'élève ou de
  l'employé sans y être recopié : la liste vient du module qui l'a émis, avec ses droits. Une copie
  ferait deux vérités.

**Conséquence.** Le directeur crée les contrats mais n'en ouvre pas les documents, faute de
`salary.read` ; l'école peut lui donner ce droit.
