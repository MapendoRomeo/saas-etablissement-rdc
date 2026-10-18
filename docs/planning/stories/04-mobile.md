# Stories — Synchronisation, Android et iOS

> Stories P0 et P1 mobiles détaillées. Convention et DoD : [`README.md`](README.md).

**Règles mobiles transverses** : applications natives Kotlin/Compose et
SwiftUI/SwiftData uniquement ; aucun Flutter ni React Native ; finance et paie
toujours en ligne ; données locales chiffrées et effacées à la déconnexion ;
aucune donnée d'un autre tenant.

**Décision PO (2026-10-17)** — « toutes les fonctionnalités utiles » :

- **Versions minimales** : Android 8.0 (API 26), cible la plus récente ; iOS 16.
  Appareils d'entrée de gamme et réseaux faibles inclus.
- **P0 mobile** : authentification sécurisée, navigation par rôle et tenant,
  enseignants (journée, présences et notes hors ligne), surveillants (appel),
  parents (bulletins, absences, emploi du temps, documents, soldes/factures/reçus,
  notifications).
- **P1 mobile** : encaissement au guichet en ligne, pilotage de direction et
  administration légère depuis mobile. Ces fonctions restent intégralement en
  ligne et ne réutilisent jamais la file offline.
- **Hors périmètre mobile** : paie, configuration système, provisioning d'un
  tenant et opérations de masse — le web reste la référence.
- **Séquencement** : les écrans sont livrés par vagues en Phase 9 ; la parité
  utile est vérifiée dans US-25-04.

---

## E-20 — Synchronisation offline

### US-20-01 — Persister une file de mutations locale

- **Epic** : E-20 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant, **je veux** que mes saisies soient conservées sans
  réseau, **afin de** ne pas perdre mon travail.
- **Critères d'acceptation**
  - [ ] Chaque mutation reçoit `client_mutation_id` et `idempotency_key`.
  - [ ] La file persiste après fermeture de l'application.
  - [ ] Les états `PENDING`, `SYNCING`, `SYNCED`, `FAILED` sont visibles.
  - [ ] La file est liée au tenant et à l'utilisateur.
  - [ ] Une déconnexion efface les données locales selon la politique définie.
- **Références** : FR-OFF-001..FR-OFF-007 ; architecture § 11 ; NFR-014.

### US-20-02 — Synchroniser les présences

- **Epic** : E-20 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant, **je veux** envoyer mes appels dès le retour du réseau,
  **afin de** mettre à jour l'assiduité.
- **Critères d'acceptation**
  - [ ] Les appels en attente sont rejoués dans l'ordre.
  - [ ] Un rejeu ne crée pas de doublon côté serveur.
  - [ ] Le serveur vérifie la permission et la portée à la réception.
  - [ ] Un échec définitif est signalé et permet une correction.
  - [ ] Les conflits sont arbitrés par le serveur.
- **Références** : FR-ATT-009, FR-OFF-001..FR-OFF-007 ; architecture § 11.

### US-20-03 — Synchroniser les notes

- **Epic** : E-20 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant, **je veux** envoyer mes notes hors ligne, **afin de**
  ne pas attendre une connexion stable.
- **Critères d'acceptation**
  - [ ] Les notes sont validées côté serveur (0 à maximum, affectation active).
  - [ ] Une saisie après verrouillage est rejetée avec un message explicite.
  - [ ] L'idempotence empêche tout doublon.
  - [ ] L'ordre et l'horodatage client sont conservés à titre indicatif.
  - [ ] Les notes synchronisées sont auditées.
- **Références** : FR-NOT-006, FR-OFF-001..FR-OFF-007 ; architecture § 11.

### US-20-04 — Résoudre les conflits de synchronisation

- **Epic** : E-20 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur, **je veux** comprendre et résoudre un conflit, **afin
  de** préserver la vérité serveur.
- **Critères d'acceptation**
  - [ ] Un conflit affiche la valeur locale et la valeur serveur.
  - [ ] L'utilisateur peut accepter la version serveur ou soumettre une correction
    autorisée.
  - [ ] Aucune résolution ne contourne les permissions ni les verrous.
  - [ ] La décision est journalisée.
  - [ ] Les conflits répétés ne bloquent pas les autres mutations.
- **Références** : FR-OFF-005, FR-OFF-009 ; architecture § 11.

### US-20-05 — Reprendre les synchronisations interrompues

- **Epic** : E-20 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur, **je veux** une reprise automatique et un état clair,
  **afin de** savoir si mes données sont enregistrées.
- **Critères d'acceptation**
  - [ ] Une stratégie de retrait avec backoff est appliquée.
  - [ ] La synchronisation reprend au redémarrage et au retour du réseau.
  - [ ] Un indicateur global affiche « à jour », « en attente » ou « erreur ».
  - [ ] Les mutations définitivement échouées sont conservées pour analyse.
  - [ ] Les journaux ne contiennent ni note ni donnée personnelle en clair.
- **Références** : FR-OFF-004, FR-OFF-009, NFR-014 ; architecture § 11.

---

## E-21 — Application Android

### US-21-01 — Construire le socle Android natif

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** équipe, **je veux** une application Kotlin/Compose, **afin de**
  livrer une expérience native conforme.
- **Critères d'acceptation**
  - [ ] L'application utilise Kotlin, Jetpack Compose, Material 3, Coroutines, Flow
    et ViewModel.
  - [ ] `minSdk` est 26 (Android 8.0) et la cible est la version stable la plus
    récente au moment de la livraison.
  - [ ] Room persiste les données locales et WorkManager planifie la synchronisation.
  - [ ] La navigation est centralisée et testable.
  - [ ] Les tailles d'écran courantes et les thèmes clair/sombre sont couverts.
  - [ ] Les parcours critiques restent utilisables sur un appareil d'entrée de gamme
    avec réseau faible.
  - [ ] Aucune dépendance Flutter ou React Native n'est introduite.
- **Références** : UX § 12 ; architecture § 12.2.

### US-21-02 — Connecter l'utilisateur en sécurité

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur Android, **je veux** me connecter et rester connecté
  sans exposer mes jetons, **afin de** travailler sereinement.
- **Critères d'acceptation**
  - [ ] Les jetons sont stockés dans Android Keystore.
  - [ ] Le déverrouillage biométrique (BiometricPrompt) peut être activé ; un code
    de l'appareil reste le repli.
  - [ ] Le rafraîchissement rotatif est pris en charge.
  - [ ] Une révocation ou un compte désactivé déconnecte immédiatement.
  - [ ] La déconnexion efface jetons et données locales.
  - [ ] Les captures d'écran sont restreintes sur les écrans sensibles.
- **Références** : FR-AUTH-002, FR-AUTH-009, FR-AUTH-010, FR-OFF-007 ; architecture § 7.2.

### US-21-03 — Naviguer par rôle et par tenant

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur Android, **je veux** une navigation adaptée à mon rôle,
  **afin d'** accéder à mes tâches.
- **Critères d'acceptation**
  - [ ] Les onglets affichent accueil, présences, notes, notifications et compte
    selon les permissions.
  - [ ] Le tenant actif est visible et changeable si autorisé.
  - [ ] Les modules non souscrits sont masqués.
  - [ ] Les états hors ligne et de synchronisation sont visibles.
  - [ ] TalkBack annonce correctement la navigation.
- **Références** : UX § 5.3, § 12.

### US-21-04 — Saisir les présences hors ligne

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant Android, **je veux** faire l'appel sans réseau, **afin
  de** travailler dans les zones mal couvertes.
- **Critères d'acceptation**
  - [ ] La liste de classe est disponible hors ligne après synchronisation.
  - [ ] L'appel est enregistré localement avec horodatage.
  - [ ] La synchronisation réutilise E-20 sans doublon.
  - [ ] Une erreur de synchronisation est visible et actionnable.
  - [ ] Les données locales sont effacées à la déconnexion.
- **Références** : FR-ATT-009, FR-OFF-001..FR-OFF-007 ; E-10, E-20.

### US-21-05 — Saisir les notes hors ligne

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant Android, **je veux** saisir les notes hors ligne, **afin
  de** ne pas dépendre du réseau.
- **Critères d'acceptation**
  - [ ] Seules les évaluations et classes affectées sont proposées.
  - [ ] Les bornes de notes sont validées localement et côté serveur.
  - [ ] Le verrouillage serveur reste prioritaire.
  - [ ] Les modifications sont rejouables sans doublon.
  - [ ] L'utilisateur voit quelles notes restent à synchroniser.
- **Références** : FR-NOT-006, FR-OFF-001..FR-OFF-007, NFR-014 ; E-11, E-20.

### US-21-06 — Consulter bulletins et situation familiale

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : M
- **En tant que** parent Android, **je veux** consulter les bulletins et soldes,
  **afin de** suivre mes enfants.
- **Critères d'acceptation**
  - [ ] Le parent ne voit que les enfants dont le lien est actif.
  - [ ] Seuls les bulletins publiés sont accessibles.
  - [ ] Le PDF est téléchargé via URL signée.
  - [ ] Les soldes sont calculés côté serveur et en lecture seule.
  - [ ] Les consultations sont auditées.
- **Références** : FR-RCP-006, FR-RCP-007, FR-STD-012 ; E-12, E-13.

### US-21-07 — Recevoir les notifications FCM

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** utilisateur Android, **je veux** recevoir les notifications, **afin
  d'** agir rapidement.
- **Critères d'acceptation**
  - [ ] Le jeton FCM est enregistré avec l'utilisateur, l'appareil et le tenant.
  - [ ] Le deep link vérifie l'authentification et la permission.
  - [ ] Un jeton obsolète est désactivé.
  - [ ] Les préférences de notification sont respectées.
  - [ ] Aucun contenu sensible n'apparaît sur l'écran verrouillé par défaut.
- **Références** : FR-NTF-001, FR-NTF-005 ; E-16.

### US-21-08 — Consulter factures, reçus et soldes

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : M
- **En tant que** parent Android, **je veux** consulter la situation financière de mes
  enfants, **afin de** savoir ce qui reste à régler.
- **Critères d'acceptation**
  - [ ] Le parent ne voit que les enfants dont le lien est actif.
  - [ ] Les factures, reçus et soldes sont calculés côté serveur et en lecture seule.
  - [ ] Les données financières ne sont jamais écrites depuis la file offline.
  - [ ] Le reçu est téléchargé via une URL signée et l'accès est audité.
  - [ ] Aucune donnée d'un autre tenant n'est accessible.
- **Références** : FR-STD-012, FR-FIN-016, FR-FIN-022 ; règle « paiements jamais
  hors ligne ».

### US-21-09 — Consulter la vie scolaire de l'enfant

- **Epic** : E-21 · **Priorité** : P0 · **Taille** : M
- **En tant que** parent Android, **je veux** consulter les absences, l'emploi du
  temps et les documents de mes enfants, **afin de** suivre leur scolarité.
- **Critères d'acceptation**
  - [ ] Le parent ne voit que les enfants dont le lien est actif.
  - [ ] Les absences affichées proviennent d'un appel validé côté serveur.
  - [ ] L'emploi du temps publié est consultable, avec la classe et les
    enseignants autorisés.
  - [ ] Les documents sont téléchargés via URL signée et l'accès est audité.
  - [ ] Les données restent consultables hors ligne selon la politique de cache,
    sans écriture possible.
- **Références** : FR-ATT, FR-ACD-013, FR-DOC, FR-STD-012 ; E-09, E-10, E-15.

### US-21-10 — Encaisser en ligne au guichet (P1)

- **Epic** : E-21 · **Priorité** : P1 · **Taille** : M
- **Besoin** : permettre au caissier autorisé d'enregistrer un paiement depuis un
  téléphone ou une tablette, **exclusivement en ligne**, avec reçu consultable.
- **Critères d'acceptation**
  - [ ] L'action est indisponible dès que l'application est hors ligne.
  - [ ] La permission, la caisse et le mode de paiement sont vérifiés côté serveur.
  - [ ] L'idempotence empêche tout double encaissement.
  - [ ] Le reçu est émis par le serveur et consultable via URL signée.
  - [ ] L'opération et l'accès au reçu sont audités.
- **Dépend de** : E-13, US-20-01.
- **Références** : FR-FIN-006, FR-FIN-007, FR-FIN-010 ; règle « paiements jamais
  hors ligne ».

### US-21-11 — Piloter la direction depuis mobile (P1)

- **Epic** : E-21 · **Priorité** : P1 · **Taille** : L → à découper
- **Besoin** : consulter les indicateurs, validations et dossiers autorisés, sans
  administration complète ni paie.
- **Critères d'acceptation**
  - [ ] Les indicateurs et listes respectent les permissions et les modules souscrits.
  - [ ] Les validations courantes sont disponibles en ligne et auditées.
  - [ ] Aucune configuration système, import massif ou paie n'est accessible.
  - [ ] Les données sensibles sont masquées et leur accès audité.
- **Dépend de** : E-03, E-17.
- **Références** : FR-RPT, FR-DOC, FR-STD-012.

---

### US-22-01 — Construire le socle iOS natif

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** équipe, **je veux** une application SwiftUI, **afin de** livrer une
  expérience native conforme.
- **Critères d'acceptation**
  - [ ] L'application utilise Swift, SwiftUI, Swift Concurrency et SwiftData.
  - [ ] La cible minimale est iOS 16 et la cible de publication est la version
    stable la plus récente au moment de la livraison.
  - [ ] Les tâches de fond utilisent Background Tasks pour la synchronisation.
  - [ ] La navigation est centralisée et testable.
  - [ ] Les tailles d'écran et modes clair/sombre sont couverts.
  - [ ] Les parcours critiques restent utilisables sur un appareil d'entrée de gamme
    avec réseau faible.
  - [ ] Aucune dépendance Flutter ou React Native n'est introduite.
- **Références** : UX § 12 ; architecture § 12.3.

### US-22-02 — Connecter l'utilisateur avec Keychain et biométrie

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur iOS, **je veux** me connecter et déverrouiller l'app
  en sécurité, **afin de** protéger mes données.
- **Critères d'acceptation**
  - [ ] Les jetons sont stockés dans le Keychain.
  - [ ] Face ID ou Touch ID peut déverrouiller l'accès local.
  - [ ] Le rafraîchissement rotatif et la révocation sont pris en charge.
  - [ ] La déconnexion efface jetons et données locales.
  - [ ] Une révocation serveur ferme la session à la prochaine vérification.
- **Références** : FR-AUTH-002, FR-AUTH-009, FR-AUTH-010, FR-OFF-007 ; architecture § 7.2.

### US-22-03 — Naviguer par rôle et par tenant

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur iOS, **je veux** une navigation adaptée à mon rôle,
  **afin d'** accéder à mes tâches.
- **Critères d'acceptation**
  - [ ] Les onglets sont filtrés par permission et module.
  - [ ] Le tenant actif est visible et changeable si autorisé.
  - [ ] Les états hors ligne et de synchronisation sont visibles.
  - [ ] VoiceOver annonce la navigation et les actions.
  - [ ] Le changement de tenant purge les caches locaux.
- **Références** : UX § 5.3, § 12.

### US-22-04 — Saisir les présences hors ligne

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant iOS, **je veux** faire l'appel sans réseau, **afin de**
  travailler dans les zones mal couvertes.
- **Critères d'acceptation**
  - [ ] La liste de classe est disponible hors ligne après synchronisation.
  - [ ] L'appel est enregistré localement avec horodatage.
  - [ ] La synchronisation réutilise E-20 sans doublon.
  - [ ] Une erreur de synchronisation est visible et actionnable.
  - [ ] Les données locales sont effacées à la déconnexion.
- **Références** : FR-ATT-009, FR-OFF-001..FR-OFF-007 ; E-10, E-20.

### US-22-05 — Saisir les notes hors ligne

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant iOS, **je veux** saisir les notes hors ligne, **afin de**
  ne pas dépendre du réseau.
- **Critères d'acceptation**
  - [ ] Seules les évaluations et classes affectées sont proposées.
  - [ ] Les bornes sont validées localement et côté serveur.
  - [ ] Le verrouillage serveur reste prioritaire.
  - [ ] Les modifications sont rejouables sans doublon.
  - [ ] L'utilisateur voit quelles notes restent à synchroniser.
- **Références** : FR-NOT-006, FR-OFF-001..FR-OFF-007, NFR-014 ; E-11, E-20.

### US-22-06 — Consulter bulletins et situation familiale

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : M
- **En tant que** parent iOS, **je veux** consulter les bulletins et soldes, **afin
  de** suivre mes enfants.
- **Critères d'acceptation**
  - [ ] Le parent ne voit que les enfants dont le lien est actif.
  - [ ] Seuls les bulletins publiés sont accessibles.
  - [ ] Le PDF est téléchargé via URL signée.
  - [ ] Les soldes sont calculés côté serveur et en lecture seule.
  - [ ] Les consultations sont auditées.
- **Références** : FR-RCP-006, FR-RCP-007, FR-STD-012 ; E-12, E-13.

### US-22-07 — Recevoir les notifications APNs

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** utilisateur iOS, **je veux** recevoir les notifications, **afin
  d'** agir rapidement.
- **Critères d'acceptation**
  - [ ] Le jeton APNs est enregistré avec l'utilisateur, l'appareil et le tenant.
  - [ ] Le deep link vérifie l'authentification et la permission.
  - [ ] Un jeton obsolète est désactivé.
  - [ ] Les préférences de notification sont respectées.
  - [ ] Aucun contenu sensible n'apparaît sur l'écran verrouillé par défaut.
- **Références** : FR-NTF-001, FR-NTF-005 ; E-16.

### US-22-08 — Consulter factures, reçus et soldes

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : M
- **En tant que** parent iOS, **je veux** consulter la situation financière de mes
  enfants, **afin de** savoir ce qui reste à régler.
- **Critères d'acceptation**
  - [ ] Le parent ne voit que les enfants dont le lien est actif.
  - [ ] Les factures, reçus et soldes sont calculés côté serveur et en lecture seule.
  - [ ] Les données financières ne sont jamais écrites depuis la file offline.
  - [ ] Le reçu est téléchargé via une URL signée et l'accès est audité.
  - [ ] Aucune donnée d'un autre tenant n'est accessible.
- **Références** : FR-STD-012, FR-FIN-016, FR-FIN-022 ; règle « paiements jamais
  hors ligne ».

### US-22-09 — Consulter la vie scolaire de l'enfant

- **Epic** : E-22 · **Priorité** : P0 · **Taille** : M
- **En tant que** parent iOS, **je veux** consulter les absences, l'emploi du temps
  et les documents de mes enfants, **afin de** suivre leur scolarité.
- **Critères d'acceptation**
  - [ ] Le parent ne voit que les enfants dont le lien est actif.
  - [ ] Les absences affichées proviennent d'un appel validé côté serveur.
  - [ ] L'emploi du temps publié est consultable, avec la classe et les
    enseignants autorisés.
  - [ ] Les documents sont téléchargés via URL signée et l'accès est audité.
  - [ ] Les données restent consultables hors ligne selon la politique de cache,
    sans écriture possible.
- **Références** : FR-ATT, FR-ACD-013, FR-DOC, FR-STD-012 ; E-09, E-10, E-15.

### US-22-10 — Encaisser en ligne au guichet (P1)

- **Epic** : E-22 · **Priorité** : P1 · **Taille** : M
- **Besoin** : permettre au caissier autorisé d'enregistrer un paiement depuis un
  iPhone ou un iPad, **exclusivement en ligne**, avec reçu consultable.
- **Critères d'acceptation**
  - [ ] L'action est indisponible dès que l'application est hors ligne.
  - [ ] La permission, la caisse et le mode de paiement sont vérifiés côté serveur.
  - [ ] L'idempotence empêche tout double encaissement.
  - [ ] Le reçu est émis par le serveur et consultable via URL signée.
  - [ ] L'opération et l'accès au reçu sont audités.
- **Dépend de** : E-13, US-20-01.
- **Références** : FR-FIN-006, FR-FIN-007, FR-FIN-010 ; règle « paiements jamais
  hors ligne ».

### US-22-11 — Piloter la direction depuis mobile (P1)

- **Epic** : E-22 · **Priorité** : P1 · **Taille** : L → à découper
- **Besoin** : consulter les indicateurs, validations et dossiers autorisés, sans
  administration complète ni paie.
- **Critères d'acceptation**
  - [ ] Les indicateurs et listes respectent les permissions et les modules souscrits.
  - [ ] Les validations courantes sont disponibles en ligne et auditées.
  - [ ] Aucune configuration système, import massif ou paie n'est accessible.
  - [ ] Les données sensibles sont masquées et leur accès audité.
- **Dépend de** : E-03, E-17.
- **Références** : FR-RPT, FR-DOC, FR-STD-012.
