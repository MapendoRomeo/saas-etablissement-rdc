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
- Seules cinq familles de chemins sont admises : bulletin, fiche de paie, reçu, facture, avoir.
  Tous les bulletins d'une classe en un fichier (`/report-cards/pdf`), que l'école imprime, et
  les exports de rapports gardent leur route directe, avec la session.
- Le jeton ne s'écrit nulle part : le journal technique et les mesures ne gardent que le
  gabarit de la route, l'audit nomme le document et la personne.

Le site demande le lien en un seul endroit (`web/src/lib/api/client.ts`). La route directe
reste, pour les applications déjà installées. Les fichiers déposés gardent l'adresse signée de
leur stockage, de cinq minutes elle aussi : ils peuvent peser plusieurs mégaoctets.

**Conséquence.** Qui reçoit le lien dans les cinq minutes ouvre ce document, et l'accès
s'inscrit au nom de la personne qui l'a demandé : c'est le propre d'une URL signée. Se
déconnecter le ferme aussitôt. Un mandataire placé devant l'API ne doit pas garder l'adresse
complète de `/api/v1/downloads/` dans ses journaux.

Un téléphone ouvre le lien sans session : l'ouverture compte pour l'adresse, et non pour la
personne comme au § 33. Au-delà de 300 par minute, ceux qui partagent l'adresse d'un opérateur
reçoivent un `429`. Le relais du site présente la session : il n'est pas concerné.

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

Un document de l'établissement est une donnée commune : un rôle limité à certaines classes
le lit, sans en déposer ni en supprimer. L'enseignant dépose pour sa classe ou ses élèves.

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
- Le versement ne fait plus partie de l'instantané de la fiche (`FDP-2`) : il arrive après l'émission. L'empreinte ne change donc jamais, qu'un virement revienne ou que la paie soit annulée. Les fiches `FDP-1` gardent la leur.
- Une avance n'est imputée qu'au versement réel de la fiche qui la retient ; d'ici là elle lui est réservée (`employee_advance_reservations`), et aucune autre paie ne retient la même somme.
- Un correctif compte le mois comme réglé. Pour un salaire encore dû, il ferait d'une somme jamais reçue un trop-perçu : ce salaire se verse d'abord, ou l'employé est écarté du correctif avec un motif.
- L'annulation d'une paie approuvée demande deux personnes. La demande est ouverte à qui prépare la paie comme à qui l'approuve : une petite école n'a souvent qu'un approbateur, qui ne pourrait sinon jamais approuver sa propre demande.
- L'état `applied` d'un cycle inverse n'est ni `approved` ni `paid` : tout ce qui cherche une paie à verser ou versée (caisse, révision de salaire, saisie des heures) l'ignore de lui-même.
- Ce qui a été versé devient une avance datée dans le mois annulé : la paie qui remplace ce mois ne verse que la différence.
- La base refuse d'annuler un cycle approuvé sans cycle inverse appliqué, et des montants négatifs ailleurs que dans un cycle inverse.

**Conséquence.** Un virement qui revient après l'annulation ne se signale plus sur la fiche : la somme rentrée se note comme un remboursement.

## 38. Un téléphone suit sa session

**Constat.** Un jeton de Firebase ou d'Apple permet d'écrire à un téléphone, et reste valable après la déconnexion. Laissé en place, il ferait sonner le téléphone d'un ancien employé, ou celui d'un parent pour une école qu'il a quittée. Une session se ferme par dix chemins différents (déconnexion, changement d'école, mot de passe réinitialisé, membre retiré, école suspendue…).

**Choix.** Le jeton est lié à la session du téléphone. Un déclencheur sur `sessions` le retire quel que soit le chemin, et l'envoi revérifie de toute façon la session, le membre et le compte. Un jeton retiré est effacé ; seule son empreinte reste, pour reconnaître le téléphone qui revient. Un jeton n'a qu'un compte et une école : l'inscription dans l'un le retire à l'autre.

Un message ne contient qu'un titre figé dans le code. Le texte de la notification n'y entre jamais : il ne peut donc pas se retrouver sur un écran verrouillé, chez Google ou chez Apple, même si un module y met un nom par erreur.

Un jeton n'est condamné que par un refus qui le vise lui (`UNREGISTERED`, `BadDeviceToken`…). Une clé révoquée ou un identifiant d'application faux ne retirent aucun téléphone : une erreur de réglage ne doit pas rendre toute une école muette.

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
- Une session appartient toujours à un établissement. Les comptes de la plateforme ont donc le leur, « Administration de la plateforme », sans aucune donnée d'école. Il paraît dans la liste des établissements.
- Personne ne ferme l'établissement par lequel passe sa propre session (`409 OWN_TENANT`) : fermer celui-là couperait la plateforme à tous.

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

## 44. Ce qu'un iPhone ne garde pas

**Constat.** L'application garde la dernière réponse de chaque écran pour la relire sans réseau. Un
salaire, le motif d'une absence (souvent médical) et chaque nom cherché par la direction y seraient
restés. Un PDF ouvert laissait aussi une copie jusqu'à la déconnexion.

**Choix.** Ces lectures passent par `LecteurApi.enLigne`, qui n'écrit rien. Sans réseau, l'écran dit
pourquoi il est vide au lieu d'afficher une erreur. La copie d'un PDF est effacée quand on referme
la visionneuse, et au lancement suivant si le système a fermé l'application entre-temps. Tous les
écrans restent masqués dans le sélecteur d'applications, par la même fenêtre qu'avant.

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

**Choix.** Ses anciens rôles sont retirés à l'acceptation, et le journal les nomme (`roles_removed`). Une invitation envoyée avant le retrait de l'accès ne vaut plus rien. Rouvrir l'accès d'un employé depuis sa fiche (`module-staff`) garde ses rôles : ce geste ne passe pas par une invitation.

## 48. Une bascule d'école vaut une connexion

**Constat.** Elle ouvre une session neuve de trente jours, comme une connexion, sans vérifier que le second facteur imposé est actif.

**Choix.** Elle est refusée tant que le second facteur imposé n'est pas actif. La réponse est celle d'une session finie, que le site et les téléphones savent déjà traduire en « Se reconnecter » ; c'est la connexion qui propose de l'activer.
