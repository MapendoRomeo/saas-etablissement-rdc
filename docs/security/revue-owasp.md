# Revue OWASP : Top 10 (2021) et API Security Top 10 (2023)

Relecture du code faite le 25 décembre 2026 par une équipe qui ne l'a pas écrit (US-25-02), puis mise à
jour le même jour après correction. La relecture n'a rien exécuté : les tests cités existent, leur
résultat est celui de l'intégration continue. Les numéros de ligne sont ceux du jour ; en cas d'écart,
chercher le nom de la fonction.

## Conclusion

- Le cloisonnement entre écoles tient à la lecture, et chaque module a son essai d'accès depuis une
  autre école. Les routes à identifiant ont été suivies jusqu'à leur requête SQL ou à leur contrôle de
  périmètre, sauf celles des contrats, des enseignants et des affectations, lues en partie, et celles
  écrites le jour même par d'autres équipes (avoirs, versions de frais, variables de paie).
- **Les défauts trouvés sont corrigés**, chacun avec un test. Le tableau qui suit dit la règle que le
  code tient désormais.
- **Un test d'intrusion par un tiers reste nécessaire**, sur un environnement identique à la
  production. Une lecture du code ne voit ni la configuration du réseau, ni celle de l'hébergeur, ni
  ce que donnent plusieurs défauts mis bout à bout. Le critère de la story n'est donc pas rempli.

## Constats et corrections

| Gravité | Règle tenue par le code | Preuve |
|---|---|---|
| Élevée | Ajouter ou remplacer un second facteur depuis une session ouverte demande de confirmer son identité | `ajouter_un_second_facteur_depuis_une_session_demande_de_confirmer_son_identite` (`socle/src/mfa_tests.rs`) |
| Élevée | On n'accorde, ne modifie et ne retire que ce qu'un même rôle nous donne, dans la portée de ce rôle | `la_portee_d_un_role_reste_la_sienne_quand_un_second_role_s_y_ajoute`, `un_enseignant_qui_gere_des_comptes_n_accorde_les_notes_qu_a_un_enseignant`, `retirer_un_role_demande_de_pouvoir_l_accorder` (`socle/src/attributions_roles_tests.rs`), `un_role_existant_ne_change_que_par_qui_pourrait_l_accorder` (`socle/src/roles_personnalises_tests.rs`) |
| Élevée | Une invitation ne part que par e-mail. L'accepter prouve l'adresse : à la première preuve, le compte repart sur le mot de passe que choisit son titulaire | `a_la_premiere_preuve_de_l_adresse_le_compte_repart_sur_le_choix_du_titulaire`, `un_compte_verifie_garde_son_mot_de_passe_son_second_facteur_et_ses_sessions` (`socle/src/iam_tests.rs`) |
| Élevée (disponibilité) | L'adresse du visiteur est celle qu'atteste le dernier mandataire de confiance ; avec une session, on compte la personne et son école, jamais l'adresse | `l_adresse_retenue_est_ecrite_par_le_dernier_mandataire_de_confiance`, `avec_une_session_on_compte_par_personne_et_jamais_par_adresse`, `des_echecs_simultanes_suivent_la_meme_limite` (`socle/src/garde_fous_tests.rs`) |
| Élevée | Le choix d'une école ouvre la session du compte qui vient de se connecter, même si une autre session est restée ouverte dans le navigateur | « ouvre l'école au compte qui vient de se connecter, même si une autre session est restée ouverte » (`web/tests/unit/selection-proxy.test.ts`) |
| Élevée | Une invitation antérieure au retrait d'un accès ne le rend pas ; il en faut une nouvelle | `une_invitation_anterieure_au_retrait_de_l_acces_ne_le_rend_pas` (`socle/src/iam_tests.rs`) |
| Élevée | Un ancien membre revient avec le seul rôle que l'invitation annonce : ni ses anciens rôles, ni la propriété de l'école | `un_ancien_membre_revient_avec_le_seul_role_annonce_par_l_invitation` (`socle/src/iam_tests.rs`) |
| Moyenne | La réponse à une demande de réinitialisation ne dépend ni du compte ni de la messagerie ; des demandes rapprochées n'envoient qu'un message | `la_reponse_ne_depend_ni_du_compte_ni_de_la_messagerie`, `des_demandes_rapprochees_n_envoient_qu_un_message_et_gardent_le_premier_lien` (`socle/src/password_reset_tests.rs`) |
| Moyenne | Chaque étape d'une connexion ne vaut que pour le mot de passe qui l'a ouverte | `l_activation_a_la_connexion_ne_vaut_que_pour_le_mot_de_passe_qui_l_a_ouverte`, `le_choix_d_ecole_ne_vaut_que_pour_le_mot_de_passe_qui_l_a_ouvert`, `le_second_facteur_ne_se_presente_que_pour_le_mot_de_passe_qui_l_a_demande` (`socle/src/password_reset_tests.rs`) |
| Moyenne | Le second facteur est obligatoire pour le comptable et le promoteur, comme pour le propriétaire et la plateforme (FR-AUTH-006) | `un_comptable_active_son_second_facteur_a_sa_prochaine_connexion` (`socle/src/mfa_tests.rs`) |
| Moyenne | Donner, modifier ou réactiver un rôle sensible, ouvrir l'école au support ou préparer un gros export demande de confirmer son identité | `donner_un_role_sensible_demande_de_confirmer_son_identite`, `inviter_avec_un_role_sensible_demande_de_confirmer_son_identite`, `modifier_ou_reactiver_un_role_sensible_demande_de_confirmer_son_identite`, `ouvrir_l_ecole_au_support_demande_de_confirmer_son_identite`, `un_gros_export_demande_de_confirmer_son_identite` |
| Moyenne | Une connexion commencée avant un changement de mot de passe n'ouvre aucune session après lui | `une_connexion_en_cours_ne_survit_pas_a_un_changement_de_mot_de_passe` (`socle/src/password_reset_tests.rs`) |
| Moyenne | Passer d'une école à l'autre ouvre une session neuve : le second facteur imposé doit être actif | `une_bascule_ne_dispense_pas_du_second_facteur_impose` (`socle/src/auth_session_tests.rs`) |
| Moyenne | Un seul second facteur est vérifié à la fois par compte : des codes envoyés ensemble suivent la même limite | `des_codes_envoyes_ensemble_suivent_la_limite_du_compte` (`socle/src/password_reset_tests.rs`) |
| Moyenne | Se déconnecter ferme la session côté serveur, même quand son accès de quinze minutes a expiré | « ferme aussi la session côté serveur quand son accès a expiré » (`web/tests/unit/selection-proxy.test.ts`) |
| Moyenne | Un document de l'école ne se dépose et ne se supprime qu'avec un rôle d'école entière | `un_document_de_l_ecole_se_depose_et_se_supprime_avec_un_role_d_ecole_entiere` (`module-document/tests/api/acces.rs`) |
| Faible | Un réglage qui vaut pour toute l'école demande un rôle qui vaut pour toute l'école | `la_notation_commune_se_regle_avec_un_role_d_ecole_entiere`, `le_modele_de_l_ecole_se_regle_avec_un_role_d_ecole_entiere`, `les_niveaux_de_l_ecole_se_reglent_avec_un_role_d_ecole_entiere`, `une_categorie_d_eleves_se_cree_avec_un_role_d_ecole_entiere` |
| Faible | Rattacher un tuteur existant suit le périmètre de celui qui rattache | `un_role_limite_ne_rattache_que_les_tuteurs_de_ses_classes` (`module-people/tests/api/tuteurs.rs`) |
| Faible | Une pièce citée est lisible par celui qui la cite | `une_depense_ne_cite_qu_une_piece_lisible_par_son_auteur`, `un_justificatif_ne_cite_qu_une_piece_lisible_par_son_auteur` |
| Faible | La synchronisation n'annonce une suppression qu'aux appareils du cours | `une_suppression_ne_parvient_qu_aux_appareils_du_cours` (`module-sync/tests/api.rs`) |
| Faible | Une photo déposée comme logo ou signature est enregistrée sans son lieu de prise de vue | `le_lieu_de_la_prise_de_vue_ne_part_pas_avec_l_image` (`module-tenant/src/images.rs`) |
| Faible | Un refus de connexion prend le même temps, que l'adresse ait un compte ou non | `un_refus_de_connexion_ne_se_distingue_pas_par_sa_duree` (`socle/src/auth_tests.rs`) |
| Faible (disponibilité) | Un nouveau mot de passe sert aussitôt, malgré les essais manqués | `un_nouveau_mot_de_passe_sert_aussitot_malgre_les_essais_manques` (`socle/src/password_reset_tests.rs`) |
| Faible (disponibilité) | Deux écoles qui accueillent la même personne au même instant partagent son compte | `deux_ecoles_qui_accueillent_la_meme_personne_au_meme_instant_partagent_son_compte` (`socle/src/iam_tests.rs`) |
| Faible | Émettre une facture et lire ses paiements suivent chacun la portée du rôle qui les permet | `emettre_et_lire_un_paiement_suivent_la_portee_de_leur_propre_role` (`module-finance/tests/api.rs`) |
| Faible | Le nombre d'exports en préparation et d'envois de documents en cours est tenu aussi quand les demandes arrivent ensemble | `des_demandes_simultanees_respectent_le_nombre_de_fichiers_en_preparation` (`module-reporting/tests/exports.rs`), `des_depots_simultanes_respectent_le_nombre_d_envois_en_cours` (`module-document/tests/api/depot.rs`) |

## Top 10 (2021)

### A01. Contrôle d'accès défaillant

**Protège**
- La session est relue en base à chaque requête (`socle/src/requete.rs:316`, `socle/src/session.rs:254`) :
  `la_revocation_prend_effet_immediatement_et_est_auditee`, `une_session_absente_est_refusee_avant_tout`.
- Le cloisonnement est double : chaque requête filtre `tenant_id`, et PostgreSQL le refait (RLS). L'API
  refuse de démarrer avec un rôle qui contourne la RLS (`tenant-db/src/lib.rs:176`).
  `aucune_table_metier_ne_fuit_vers_un_autre_etablissement` parcourt toutes les tables ;
  [isolation-coverage.md](isolation-coverage.md) en tient la liste.
- Périmètre permission par permission : `chaque_role_ne_voit_que_son_perimetre`. Hors périmètre, la
  réponse est la même que pour un identifiant qui n'existe pas.
- Le droit exigé par chacune des routes est listé et relu dans
  [matrice-permissions.md](matrice-permissions.md).

**Essayé, à la lecture**

| Tentative | Résultat |
|---|---|
| Identifiant d'une autre école dans une route `{id}` | Introuvable dans chaque route lue. Un essai par module, par exemple `un_autre_etablissement_obtient_404_partout` (`module-people/tests/api/eleves.rs`) |
| Identifiant d'un autre enfant, lien terminé, élève archivé | Introuvable : `module-family/tests/api/intrusions.rs` |
| Reçu, facture, bulletin ou fiche de paie d'autrui en PDF | Refusé : `un_parent_n_ouvre_que_les_recus_de_ses_enfants`, `la_facture_se_telecharge_en_pdf_dans_son_seul_perimetre` |
| Document d'autrui, ou document encore en analyse | Refusé : `un_parent_ne_voit_que_les_documents_partages_de_ses_enfants`, `sans_antivirus_le_document_reste_en_attente_et_bloque` |
| Export demandé par un autre membre | Refusé : `un_fichier_n_appartient_qu_a_son_demandeur` (`module-reporting/tests/exports.rs`) |
| Contourner un module non souscrit par la synchronisation | Refusé : `la_synchronisation_ne_contourne_pas_l_abonnement` |
| Mutation du site depuis un autre site (CSRF) | Refusée : origine vérifiée sur tout `/api/*` (`web/src/proxy.ts:49`), en plus de `SameSite=Lax` ; « refuse une mutation d'une autre origine sur tous les relais » |

**Reste ouvert** : les questions de rôles de la [matrice](matrice-permissions.md), § 1.

### A02. Défaillances cryptographiques

**Protège** : mots de passe en Argon2id avec sel aléatoire (`iam/src/password.rs:72`) ; jetons d'accès
signés, algorithme imposé, quinze minutes (`iam/src/session.rs:235`) ; jetons de rafraîchissement,
d'invitation et de réinitialisation gardés sous forme d'empreinte ; clé TOTP chiffrée en base, et
`limitation_des_tentatives_mfa_et_refus_sans_cle_de_chiffrement` prouve qu'elle est obligatoire. HSTS
côté site et côté API. Sur téléphone : Android Keystore et Keychain, jamais sauvegardés
(`data/session/Chiffrement.kt`, `Systeme/CoffreKeychain.swift`).

**Essayé** : un jeton d'une autre fonction (sélection, second facteur) présenté comme jeton d'accès, ou
un algorithme différent dans l'en-tête : refusés par le type et l'algorithme vérifiés.

**Reste ouvert** : la rotation de la clé de signature et le chiffrement au repos chez l'hébergeur
dépendent d'un environnement qui n'existe pas encore.

### A03. Injection

**Protège** : toutes les requêtes SQL sont paramétrées ; les seuls fragments assemblés sont des
constantes du code. React échappe l'affichage, et la politique de contenu n'admet ni objet, ni cadre,
ni autre origine (`web/src/proxy.ts:34-43`). Exports CSV : `un_champ_csv_est_echappe_et_ne_contient_aucune_formule`
(`kernel/src/texte.rs`), une seule fonction pour le journal et les rapports.

**Essayé** : tri, recherche et type de rapport hors liste (refusés ou traités comme du texte) ; nom de
fichier avec un chemin ou un saut de ligne (la clé de stockage vient du serveur) ;
`dangerouslySetInnerHTML` (deux emplois : un script constant et le QR code dessiné sur place).

**Reste ouvert** : la politique de contenu garde `'unsafe-inline'` pour les scripts. Le choix et sa
raison sont écrits dans `proxy.ts` ; un jeton par page (*nonce*) la fermerait.

### A04. Conception non sûre

**Protège** : séparation de celui qui prépare et de celui qui décide (matrice, § 1) ; écritures
financières que la base refuse de réécrire (`la_base_refuse_de_reecrire_une_ecriture_financiere`) ; clé
d'idempotence sur les encaissements et la paie ; numérotation continue sous concurrence.

**Essayé** : rejouer un paiement, approuver sa propre dépense, sa propre paie ou sa propre avance ;
clôturer une caisse pendant un encaissement. Tous refusés ou comptés une seule fois, tests à l'appui
(`module-cash/tests/api/concurrence.rs`, `module-payroll/tests/api/cycles.rs`).

**Reste ouvert** : si Redis tombe, le débit n'est plus limité ; c'est un choix, tracé dans l'ADR-005.

### A05. Mauvaise configuration

**Protège** : en-têtes de sécurité (`les_entetes_de_securite_sont_presents_et_hsts_seulement_en_https`,
`web/next.config.ts:6-13`) ; erreurs sans détail interne, avec une référence ; images Docker sans
`root`, vérifié à chaque construction (`ci.yml`, tâche `images`) ; Android sans sauvegarde ni capture
d'écran en version publiée.

**Essayé** : lancer l'API sans secret ou avec un secret trop court ; envoyer un corps hors taille ;
une requête interminable. Démarrage refusé, `413`, `504`.

**Reste ouvert** : `/metrics` répond sans authentification et doit être fermé par le réseau. Aucune
configuration de production n'a pu être relue.

### A06. Composants vulnérables et obsolètes

**Protège** : `cargo audit`, `npm audit` (niveau élevé) et Trivy sur les trois images bloquent
l'intégration continue ; Dependabot suit Rust, npm, Gradle, Docker et les actions GitHub ; versions
figées par les fichiers de verrouillage. Les actions GitHub sont épinglées par empreinte, que Dependabot
tient à jour.

**Reste ouvert** : les dépendances Android ne passent par aucun audit de vulnérabilités, seulement par
les mises à jour de Dependabot. L'application iPhone n'a aucune dépendance.

### A07. Identification et authentification

**Protège** : essais ralentis par compte (`connexion_limite_les_tentatives_avec_un_delai_progressif`) ;
même temps de calcul pour un compte inconnu (`socle/src/auth.rs:382`) ; rotation du jeton, et
révocation de la session si un ancien est rejoué
(`la_reutilisation_d_un_ancien_jeton_revoque_la_famille_et_est_auditee`) ; second facteur imposé au
propriétaire, au promoteur, au comptable et à la plateforme ; réinitialisation à usage unique qui ferme
toutes les sessions.

**Essayé** : rejouer un code TOTP ou un ticket, choisir un établissement où l'on n'est plus membre,
utiliser une confirmation d'identité dans une autre session
(`le_jeton_de_step_up_est_lie_a_la_session_a_l_utilisateur_et_a_l_etablissement`). Refusés.

**Reste ouvert** : la connexion n'exige pas une adresse vérifiée, limite déjà écrite dans
[iam-auth.md](../runbooks/iam-auth.md). Un compte naît d'une invitation reçue par e-mail, ce qui prouve
son adresse.

### A08. Intégrité des données et des logiciels

**Protège** : un reçu porte l'empreinte de ce qu'il affichait, et une altération bloque l'impression
(`module-cash/src/recus.rs`) ; un événement interne forgé pour une autre école ne fait rien
(`un_evenement_forge_pour_un_autre_etablissement_ne_touche_rien`) ; secrets cherchés dans tout
l'historique par Gitleaks.

**Reste ouvert** : ni les images ni les applications publiées ne sont encore signées.

### A09. Journalisation et surveillance

**Protège** : journal des actions sensibles, avec avant et après, auteur, adresse et référence
([matrice-audit-actions-sensibles.md](matrice-audit-actions-sensibles.md)) ; une action sensible non
déclarée est refusée à l'écriture ; mots de passe, jetons, adresses et téléphones masqués
(`socle/src/journal_audit.rs:139`, `les_logs_json_excluent_secrets_et_pii`).

**Reste ouvert** : dix-neuf règles d'alerte sont écrites et testées, aucune n'est branchée faute
d'environnement (US-25-05).

### A10. Falsification de requête côté serveur (SSRF)

**Protège** : aucune adresse n'est fournie par un utilisateur. L'API, le stockage et le serveur
d'e-mails viennent de l'environnement ; le stockage est appelé sans suivre de redirection
(`module-document/src/stockage.rs:76`) ; le relais du site n'accepte que des domaines listés et des
segments simples (`web/src/lib/auth/bff-relais.ts:107`, « répond 404 sans appeler l'API pour un chemin
refusé »).

**Essayé** : chemin encodé, `..`, double barre, domaine absent de la liste, redirection de l'API. Refusés.

**Reste ouvert** : rien de connu.

## API Security Top 10 (2023)

Seul ce qui s'ajoute au tableau précédent est écrit ici.

| Point | Constat |
|---|---|
| API1. Autorisation par objet | Voir A01, avec les réserves de la conclusion |
| API2. Authentification | Voir A07 |
| API3. Autorisation par propriété | Les corps sont lus dans des structures typées (`Corps`, `socle/src/requete.rs:512`). École, auteur, statut, numéro et montants calculés viennent du serveur. Un champ inconnu est ignoré, sans effet et sans message : le refuser aiderait à voir une erreur d'intégration. En lecture, les montants d'une paie disparaissent sans `salary.read`, et les données médicales demandent `student.medical.read` |
| API4. Consommation de ressources | Corps, durée, pages et exports bornés (`la_taille_maximale_de_requete_est_appliquee`, `un_traitement_trop_long_est_interrompu_en_504_et_observe`). Débit limité par personne et par école ; sans session, par adresse. Un fichier envoyé au stockage n'est mesuré qu'après l'envoi, puis refusé et effacé |
| API5. Autorisation par fonction | Voir la matrice : une permission par route, exceptions justifiées. `sans_permission_financiere_tout_est_interdit`, `chaque_action_exige_sa_permission`. |
| API6. Flux métier sensibles | Approuver ou verser une paie ou un remboursement, annuler un paiement ou une facture redemande l'identité (`annuler_et_rembourser_demandent_a_chacun_de_confirmer_son_identite`), comme donner un rôle sensible, ouvrir l'école au support ou préparer un gros export : toutes les actions citées par l'architecture (§ 7.4) |
| API7. SSRF | Voir A10 |
| API8. Mauvaise configuration | Voir A05. Aucune origine tierce n'est admise par l'API (pas de CORS) |
| API9. Inventaire | Une seule version, `/api/v1`. L'inventaire des routes se régénère depuis le code (matrice, § 5) |
| API10. API tierces | Deux services extérieurs, tous deux configurés et bornés dans le temps : SMTP et stockage S3. Leurs réponses ne sont ni affichées ni exécutées |

## Téléversement

Clé choisie par le serveur ; PDF, JPEG et PNG reconnus à leurs octets
(`le_contenu_reel_prime_sur_le_type_et_la_taille_annonces`) ; aucune lecture avant l'antivirus ;
fichier infecté effacé (`un_fichier_infecte_est_mis_en_quarantaine_efface_et_signale`) ; copie sans
métadonnées ; téléchargement forcé, par une adresse signée de cinq minutes, inscrit au journal.
« Effacé » veut dire écrasé par un objet vide : l'application ne peut plus le lire. Dans S3,
l'ancien contenu reste un temps, hors de sa portée
([`infrastructure.md`](../runbooks/infrastructure.md) § 4.1).

## À faire avant l'ouverture

1. Fermer `/metrics` au réseau et relire la configuration réelle de production, dont
   `API_TRUSTED_PROXY_HOPS` ([garde-fous-reseau.md](../runbooks/garde-fous-reseau.md) § 2.5).
2. Commander le test d'intrusion. Au programme : comptes et sessions, rôles et portées, relais du site,
   documents, caisse et paie.
3. Trancher les questions de rôles de la [matrice](matrice-permissions.md), § 1.
