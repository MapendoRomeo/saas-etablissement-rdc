//! Second facteur perdu (US-02-08) : remplacement depuis une session, codes de
//! secours renouvelés, et lien autorisé par le support de la plateforme.

use axum::Router;
use axum::http::StatusCode;
use iam::{MFA_TOTP_PERIOD_SECONDS, generer_code_totp, hash_password, hash_token};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::banc::{Banc, Compte};

const MOT_DE_PASSE: &str = "FleuveCongo2026";
const SECURITE: &str = "account.security";

/// Compte de test protégé par un second facteur.
struct Protege {
    compte: Compte,
    cle: String,
    codes: Vec<String>,
}

fn code(cle: &str, decalage: i64) -> String {
    let pas = crate::session::maintenant_unix().div_euclid(MFA_TOTP_PERIOD_SECONDS);
    generer_code_totp(cle, pas + decalage).expect("code TOTP")
}

fn liste_codes(corps: &Value) -> Vec<String> {
    let codes: Vec<String> = corps["recovery_codes"]
        .as_array()
        .expect("codes de secours")
        .iter()
        .map(|code| code.as_str().expect("code").to_string())
        .collect();
    assert_eq!(codes.len(), 10);
    codes
}

async fn poster(banc: &Banc, chemin: &str, corps: Value) -> (StatusCode, Value) {
    let (statut, _, octets) = banc
        .appeler_brut("POST", chemin, None, Some(corps), &[])
        .await;
    (
        statut,
        serde_json::from_slice(&octets).expect("réponse JSON"),
    )
}

async fn avec_preuve(
    banc: &Banc,
    chemin: &str,
    compte: &Compte,
    preuve: &str,
    corps: Value,
) -> (StatusCode, Value) {
    let entetes = [("X-Step-Up-Token", preuve)];
    banc.appeler_avec("POST", chemin, compte, Some(corps), &entetes)
        .await
}

/// Le même compte, dans la session que cette connexion a ouverte.
fn dans_sa_session(compte: &Compte, ouverte: &Value) -> Compte {
    let jeton = ouverte["access_token"].as_str().expect("jeton d'accès");
    Compte {
        jeton: format!("Bearer {jeton}"),
        ..compte.clone()
    }
}

/// Connexion par mot de passe et second facteur.
async fn entrer(banc: &Banc, compte: &Compte, facteur: Value) -> (StatusCode, Value) {
    let identifiants = json!({ "email": compte.email, "password": MOT_DE_PASSE });
    let (statut, corps) = poster(banc, "/api/v1/auth/login", identifiants).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let mut saisie = facteur;
    saisie["mfa_ticket"] = corps["mfa_ticket"].clone();
    poster(banc, "/api/v1/auth/mfa/verify", saisie).await
}

/// Active un second facteur, puis se connecte avec lui : la session rendue peut
/// confirmer une identité par un code. Le premier code de secours est consommé.
async fn proteger(banc: &Banc, compte: Compte) -> Protege {
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(compte.user_id)
        .bind(hash_password(MOT_DE_PASSE).expect("hachage"))
        .execute(&banc.admin)
        .await
        .expect("mot de passe");
    let preuve = banc.confirmation(&compte);
    let (statut, prepare) =
        avec_preuve(banc, "/api/v1/auth/mfa/enroll", &compte, &preuve, json!({})).await;
    assert_eq!(statut, StatusCode::OK, "{prepare}");
    let cle = prepare["manual_key"].as_str().expect("clé").to_string();
    let saisie = json!({ "code": code(&cle, 0) });
    let (statut, active) =
        avec_preuve(banc, "/api/v1/auth/mfa/confirm", &compte, &preuve, saisie).await;
    assert_eq!(statut, StatusCode::OK, "{active}");
    let codes = liste_codes(&active);
    let (statut, ouverte) = entrer(banc, &compte, json!({ "recovery_code": codes[0] })).await;
    assert_eq!(statut, StatusCode::OK, "{ouverte}");
    Protege {
        compte: dans_sa_session(&compte, &ouverte),
        cle,
        codes,
    }
}

/// Preuve d'identité donnée par un code, comme sur l'écran.
async fn prouver_par_code(banc: &Banc, compte: &Compte, moyen: Value) -> String {
    let (statut, corps) = banc
        .appeler("POST", "/api/v1/auth/step-up", compte, Some(moyen))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps["step_up_token"].as_str().expect("preuve").to_string()
}

async fn etat_mfa(banc: &Banc, compte: &Compte) -> (bool, i64) {
    let (statut, corps) = banc.appeler("GET", "/api/v1/auth/mfa", compte, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    (
        corps["mfa_enabled"].as_bool().expect("mfa_enabled"),
        corps["recovery_codes_remaining"].as_i64().expect("codes"),
    )
}

fn refuse(reponse: (StatusCode, Value), statut: StatusCode, code: &str) {
    assert_eq!(reponse.0, statut, "{}", reponse.1);
    assert_eq!(reponse.1["code"], code);
}

/// Prépare un nouveau second facteur depuis la session du compte ; rend sa clé.
async fn preparer(banc: &Banc, protege: &Protege, moyen: Value) -> String {
    let preuve = prouver_par_code(banc, &protege.compte, moyen).await;
    let (statut, corps) = avec_preuve(
        banc,
        "/api/v1/auth/mfa/enroll",
        &protege.compte,
        &preuve,
        json!({ "replace": true }),
    )
    .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps["manual_key"].as_str().expect("clé").to_string()
}

/// Le compte devient aussi membre de cette école.
async fn rejoindre(banc: &Banc, ecole: Uuid, compte: &Compte) {
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, joined_at)
         VALUES (gen_random_uuid(), $1, $2, 'active', now())",
    )
    .bind(ecole)
    .bind(compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("seconde école");
}

async fn confirmer(banc: &Banc, compte: &Compte, code: &str) -> (StatusCode, Value) {
    let saisie = json!({ "replace": true, "code": code });
    banc.appeler("POST", "/api/v1/auth/mfa/confirm", compte, Some(saisie))
        .await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_second_facteur_se_remplace_depuis_une_session_avec_un_code() {
    let banc = Banc::nouveau(Router::new()).await;
    let ancienne = banc.compte("DIRECTEUR").await;
    let protege = proteger(&banc, ancienne.clone()).await;
    let compte = &protege.compte;

    // Ni sans preuve, ni avec le seul mot de passe.
    let demande = json!({ "replace": true });
    refuse(
        banc.appeler(
            "POST",
            "/api/v1/auth/mfa/enroll",
            compte,
            Some(demande.clone()),
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "STEP_UP_REQUIRED",
    );
    let par_mot_de_passe =
        prouver_par_code(&banc, compte, json!({ "password": MOT_DE_PASSE })).await;
    refuse(
        avec_preuve(
            &banc,
            "/api/v1/auth/mfa/enroll",
            compte,
            &par_mot_de_passe,
            demande,
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "STEP_UP_REQUIRED",
    );

    let nouvelle = preparer(&banc, &protege, json!({ "code": code(&protege.cle, 1) })).await;
    assert_ne!(nouvelle, protege.cle);
    // Tant que le nouveau n'est pas confirmé, l'ancien ouvre toujours le compte.
    assert_eq!(etat_mfa(&banc, compte).await, (true, 9));
    let (statut, corps) = entrer(&banc, compte, json!({ "recovery_code": protege.codes[1] })).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    refuse(
        confirmer(&banc, compte, &code(&protege.cle, 0)).await,
        StatusCode::UNAUTHORIZED,
        "MFA_CODE_INVALID",
    );

    let (statut, corps) = confirmer(&banc, compte, &code(&nouvelle, 0)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let codes = liste_codes(&corps);
    assert!(corps.get("access_token").is_none());

    // Autres sessions fermées, celle-ci reste ouverte.
    let moi = "/api/v1/me";
    let (statut, _) = banc.appeler("GET", moi, &ancienne, None).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
    assert_eq!(etat_mfa(&banc, compte).await, (true, 10));

    // L'ancien secret et les anciens codes ne servent plus ; les nouveaux, si.
    for ancien in [
        json!({ "recovery_code": protege.codes[2] }),
        json!({ "code": code(&protege.cle, 1) }),
    ] {
        refuse(
            entrer(&banc, compte, ancien).await,
            StatusCode::UNAUTHORIZED,
            "MFA_CODE_INVALID",
        );
    }
    for nouveau in [
        json!({ "recovery_code": codes[0] }),
        json!({ "code": code(&nouvelle, 1) }),
    ] {
        let (statut, corps) = entrer(&banc, compte, nouveau).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
    }

    let trace: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE tenant_id = $1 AND action = 'iam.mfa_replaced'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("une trace");
    assert_eq!(trace["context"], "session");
    assert_eq!(trace["sessions_revoked"], 2);
    assert!(!trace.to_string().contains(&compte.email));
    // Le message part toujours aussi par e-mail (module notifications).
    let recues = banc.notifications(compte, SECURITE).await;
    assert!(
        recues
            .iter()
            .any(|(_, _, donnees)| donnees["event"] == "mfa_replaced"),
        "{recues:?}"
    );
    refuse(
        confirmer(&banc, compte, &code(&nouvelle, 1)).await,
        StatusCode::NOT_FOUND,
        "MFA_ENROLLMENT_NOT_FOUND",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remplacement_ne_se_confirme_que_dans_sa_session_et_dans_le_quart_d_heure() {
    let banc = Banc::nouveau(Router::new()).await;
    let autre_session = banc.compte("ENSEIGNANT").await;
    let protege = proteger(&banc, autre_session.clone()).await;
    let nouvelle = preparer(
        &banc,
        &protege,
        json!({ "recovery_code": protege.codes[1] }),
    )
    .await;

    let absent = (StatusCode::NOT_FOUND, "MFA_ENROLLMENT_NOT_FOUND");
    refuse(
        confirmer(&banc, &autre_session, &code(&nouvelle, 0)).await,
        absent.0,
        absent.1,
    );
    sqlx::query(
        "UPDATE mfa_replacements SET secret_prepared_at = now() - interval '16 minutes'
         WHERE user_id = $1 AND closed_at IS NULL",
    )
    .bind(protege.compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("quart d'heure écoulé");
    refuse(
        confirmer(&banc, &protege.compte, &code(&nouvelle, 0)).await,
        absent.0,
        absent.1,
    );
    assert_eq!(etat_mfa(&banc, &protege.compte).await, (true, 8));
}

/// Qui travaille dans deux écoles choisit la sienne après son code. Ce choix, ouvert par
/// l'ancien second facteur, n'est pas encore une session : aucune fermeture ne l'atteint.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_choix_d_ecole_ne_vaut_que_pour_le_second_facteur_qui_l_a_ouvert() {
    const CHOISIR: &str = "/api/v1/auth/select-tenant";
    let banc = Banc::nouveau(Router::new()).await;
    let protege = proteger(&banc, banc.compte("ENSEIGNANT").await).await;
    let compte = &protege.compte;
    let (autre_ecole, _) = banc.autre_etablissement().await;
    rejoindre(&banc, autre_ecole, compte).await;

    let ancien = json!({ "recovery_code": protege.codes[1] });
    let (statut, entree) = entrer(&banc, compte, ancien).await;
    assert_eq!(statut, StatusCode::OK, "{entree}");
    let choix = |entree: &Value| {
        assert_eq!(entree["selection_required"], true, "{entree}");
        json!({ "selection_ticket": entree["selection_ticket"], "tenant_id": autre_ecole })
    };
    let en_attente = choix(&entree);
    let nouvelle = preparer(&banc, &protege, json!({ "code": code(&protege.cle, 1) })).await;
    let (statut, corps) = poster(&banc, CHOISIR, en_attente.clone()).await;
    assert_eq!(statut, StatusCode::OK, "l'ancien sert encore : {corps}");

    let (statut, corps) = confirmer(&banc, compte, &code(&nouvelle, 0)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    refuse(
        poster(&banc, CHOISIR, en_attente).await,
        StatusCode::UNAUTHORIZED,
        "SELECTION_TICKET_INVALID",
    );
    let ouvertes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE user_id = $1 AND status = 'active'",
    )
    .bind(compte.user_id)
    .fetch_one(&banc.admin)
    .await
    .expect("sessions");
    assert_eq!(ouvertes, 1, "seule la session qui a remplacé");

    let nouveau = json!({ "recovery_code": liste_codes(&corps)[0] });
    let (statut, entree) = entrer(&banc, compte, nouveau).await;
    assert_eq!(statut, StatusCode::OK, "{entree}");
    let (statut, corps) = poster(&banc, CHOISIR, choix(&entree)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn dix_nouveaux_codes_de_secours_demandent_un_code_et_annulent_les_anciens() {
    const CHEMIN: &str = "/api/v1/auth/mfa/recovery-codes";
    let banc = Banc::nouveau(Router::new()).await;
    let sans_facteur = banc.compte("ENSEIGNANT").await;
    let protege = proteger(&banc, banc.compte("ENSEIGNANT").await).await;
    let compte = &protege.compte;

    for sans_code in [&sans_facteur, compte] {
        let preuve = banc.confirmation(sans_code);
        refuse(
            avec_preuve(&banc, CHEMIN, sans_code, &preuve, json!({})).await,
            StatusCode::UNAUTHORIZED,
            "STEP_UP_REQUIRED",
        );
    }
    let preuve =
        prouver_par_code(&banc, compte, json!({ "recovery_code": protege.codes[1] })).await;
    assert_eq!(etat_mfa(&banc, compte).await, (true, 8));
    let (statut, corps) = avec_preuve(&banc, CHEMIN, compte, &preuve, json!({})).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let codes = liste_codes(&corps);
    assert_eq!(etat_mfa(&banc, compte).await, (true, 10));

    refuse(
        entrer(&banc, compte, json!({ "recovery_code": protege.codes[2] })).await,
        StatusCode::UNAUTHORIZED,
        "MFA_CODE_INVALID",
    );
    for facteur in [
        json!({ "recovery_code": codes[0] }),
        json!({ "code": code(&protege.cle, 1) }),
    ] {
        let (statut, corps) = entrer(&banc, compte, facteur).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
    }
    assert_eq!(banc.audits("iam.mfa_recovery_codes_renewed").await, 1);
    let recues = banc.notifications(compte, SECURITE).await;
    assert!(
        recues
            .iter()
            .any(|(_, _, donnees)| donnees["event"] == "recovery_codes_renewed"),
        "{recues:?}"
    );
}

const AUTORISATION: &str = "/api/v1/platform/accounts/mfa-replacement";
const LIEN: &str = "/api/v1/auth/mfa/replacement";

/// Membre du banc qui porte aussi un rôle de la plateforme.
async fn agent(banc: &Banc, role: &str) -> Compte {
    let compte = banc.compte("ENSEIGNANT").await;
    sqlx::query("INSERT INTO global_role_assignments (user_id, role_code) VALUES ($1, $2)")
        .bind(compte.user_id)
        .bind(role)
        .execute(&banc.admin)
        .await
        .expect("rôle de plateforme");
    compte
}

async fn autoriser(banc: &Banc, agent: &Compte, email: &str) -> (StatusCode, Value) {
    let saisie = json!({ "email": email, "reason": "Téléphone volé, identité vérifiée par appel" });
    let preuve = banc.confirmation(agent);
    avec_preuve(banc, AUTORISATION, agent, &preuve, saisie).await
}

/// Autorise le remplacement et rend le jeton reçu par e-mail.
async fn recevoir_un_lien(banc: &Banc, agent: &Compte, compte: &Compte) -> String {
    let deja = banc.emails.messages().len();
    let (statut, corps) = autoriser(banc, agent, &compte.email).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["email_sent"], true);
    let messages = banc.emails.attendre(deja + 1).await;
    let message = &messages[deja];
    assert_eq!(message.destinataire, compte.email);
    let (_, suite) = message
        .corps_texte
        .split_once("/mfa/remplacement?token=")
        .expect("lien dans le message");
    let jeton: String = suite.chars().take_while(char::is_ascii_hexdigit).collect();
    assert_eq!(jeton.len(), 64);
    assert!(!corps.to_string().contains(&jeton));
    jeton
}

async fn ouvrir(banc: &Banc, jeton: &str, mot_de_passe: &str) -> (StatusCode, Value) {
    let saisie = json!({ "token": jeton, "password": mot_de_passe });
    poster(banc, LIEN, saisie).await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_support_autorise_un_remplacement_sans_rien_retirer() {
    let banc = Banc::nouveau(Router::new()).await;
    let support = agent(&banc, "SUPER_ADMIN").await;
    let bloque = proteger(&banc, banc.compte("COMPTABLE").await).await;
    let sans_facteur = banc.compte("ENSEIGNANT").await;
    let (autre_ecole, _) = banc.autre_etablissement().await;
    rejoindre(&banc, autre_ecole, &bloque.compte).await;

    // Le droit du support, une identité confirmée, un motif, et jamais pour soi.
    let adresse = bloque.compte.email.as_str();
    for sans_droit in [&banc.directeur, &agent(&banc, "SUPER_COMPTABLE").await] {
        refuse(
            autoriser(&banc, sans_droit, adresse).await,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
        );
    }
    let saisie = |motif: &str| json!({ "email": adresse, "reason": motif });
    refuse(
        banc.appeler(
            "POST",
            AUTORISATION,
            &support,
            Some(saisie("Téléphone volé")),
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "STEP_UP_REQUIRED",
    );
    let preuve = banc.confirmation(&support);
    for motif in ["vol", &"x".repeat(501)] {
        refuse(
            avec_preuve(&banc, AUTORISATION, &support, &preuve, saisie(motif)).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        );
    }
    for (email, statut, code) in [
        (support.email.as_str(), StatusCode::CONFLICT, "OWN_ACCOUNT"),
        (
            "personne@example.org",
            StatusCode::NOT_FOUND,
            "ACCOUNT_NOT_FOUND",
        ),
        (
            sans_facteur.email.as_str(),
            StatusCode::CONFLICT,
            "MFA_NOT_ENABLED",
        ),
    ] {
        refuse(autoriser(&banc, &support, email).await, statut, code);
    }
    assert_eq!(banc.emails.messages().len(), 0);

    let jeton = recevoir_un_lien(&banc, &support, &bloque.compte).await;
    // Haché en base, jamais en clair.
    let (ligne, hache): (String, bool) = sqlx::query_as(
        "SELECT to_jsonb(r)::text, r.link_hash = $2 FROM mfa_replacements r WHERE user_id = $1",
    )
    .bind(bloque.compte.user_id)
    .bind(hash_token(&jeton))
    .fetch_one(&banc.admin)
    .await
    .expect("autorisation");
    assert!(hache && !ligne.contains(&jeton));

    // Rien n'est retiré : le second facteur en place sert toujours.
    assert_eq!(etat_mfa(&banc, &bloque.compte).await, (true, 9));
    let facteur = json!({ "recovery_code": bloque.codes[1] });
    let (statut, corps) = entrer(&banc, &bloque.compte, facteur).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    // Chaque école du compte en garde la trace, sans l'adresse.
    let traces: Vec<(Uuid, Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT tenant_id, actor_user_id, metadata FROM audit_events
         WHERE action = 'iam.mfa_replacement_authorized' AND metadata->>'user_id' = $1",
    )
    .bind(bloque.compte.user_id.to_string())
    .fetch_all(&banc.admin)
    .await
    .expect("traces");
    assert_eq!(traces.len(), 2, "{traces:?}");
    for (ecole, auteur, trace) in &traces {
        assert!([banc.tenant, autre_ecole].contains(ecole));
        assert_eq!(*auteur, Some(support.user_id));
        assert_eq!(
            trace["reason"],
            "Téléphone volé, identité vérifiée par appel"
        );
        assert!(!trace.to_string().contains(adresse), "{trace}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_personne_remplace_son_second_facteur_par_le_lien_et_son_mot_de_passe() {
    let banc = Banc::nouveau(Router::new()).await;
    let support = agent(&banc, "SUPER_ADMIN").await;
    let ancienne = banc.compte("COMPTABLE").await;
    let bloque = proteger(&banc, ancienne.clone()).await;
    let jeton = recevoir_un_lien(&banc, &support, &bloque.compte).await;

    refuse(
        ouvrir(&banc, &jeton, "PasLeBonMotDePasse2026").await,
        StatusCode::UNAUTHORIZED,
        "INVALID_CREDENTIALS",
    );
    let (statut, corps) = ouvrir(&banc, &jeton, MOT_DE_PASSE).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert!(corps.get("access_token").is_none(), "aucune session encore");
    let ticket = corps["mfa_enrollment_ticket"].clone();
    // L'ancien second facteur ne disparaît qu'à la confirmation du nouveau.
    assert_eq!(etat_mfa(&banc, &bloque.compte).await, (true, 9));

    let saisie = json!({ "enrollment_ticket": ticket });
    let (statut, prepare) = poster(&banc, "/api/v1/auth/mfa/enroll", saisie).await;
    assert_eq!(statut, StatusCode::OK, "{prepare}");
    let cle = prepare["manual_key"].as_str().expect("clé");
    let saisie = json!({ "enrollment_ticket": ticket, "code": code(cle, 0) });
    let (statut, corps) = poster(&banc, "/api/v1/auth/mfa/confirm", saisie.clone()).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let codes = liste_codes(&corps);

    // Toutes ses sessions se ferment ; seule la connexion qui suit reste.
    for fermee in [&ancienne, &bloque.compte] {
        let (statut, _) = banc.appeler("GET", "/api/v1/me", fermee, None).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED);
    }
    let compte = dans_sa_session(&bloque.compte, &corps);
    assert_eq!(etat_mfa(&banc, &compte).await, (true, 10));
    refuse(
        entrer(&banc, &compte, json!({ "recovery_code": bloque.codes[1] })).await,
        StatusCode::UNAUTHORIZED,
        "MFA_CODE_INVALID",
    );
    let (statut, corps) = entrer(&banc, &compte, json!({ "recovery_code": codes[0] })).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    // Une seule fois : ni le lien, ni le ticket qu'il a donné.
    refuse(
        ouvrir(&banc, &jeton, MOT_DE_PASSE).await,
        StatusCode::NOT_FOUND,
        "MFA_REPLACEMENT_LINK_INVALID",
    );
    refuse(
        poster(&banc, "/api/v1/auth/mfa/confirm", saisie).await,
        StatusCode::NOT_FOUND,
        "MFA_ENROLLMENT_NOT_FOUND",
    );
    refuse(
        poster(
            &banc,
            "/api/v1/auth/mfa/enroll",
            json!({ "enrollment_ticket": ticket }),
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "MFA_ENROLLMENT_TICKET_INVALID",
    );
}

/// Sans ce recours, un téléphone perdu retiendrait les données de l'école (FR-SBS-006).
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_support_debloque_aussi_le_proprietaire_d_une_ecole_fermee() {
    let banc = Banc::nouveau(Router::new()).await;
    let support = agent(&banc, "SUPER_ADMIN").await;
    let (fermee, compte) = banc.autre_etablissement().await;
    let bloque = proteger(&banc, compte).await;
    let proprietaire = async |oui: bool| {
        sqlx::query("UPDATE tenant_memberships SET is_owner = $2 WHERE tenant_id = $1")
            .bind(fermee)
            .bind(oui)
            .execute(&banc.admin)
            .await
            .expect("propriété");
    };
    sqlx::query("UPDATE tenants SET status = 'archived' WHERE id = $1")
        .bind(fermee)
        .execute(&banc.admin)
        .await
        .expect("école archivée");
    // Un ancien membre n'a plus rien à y faire.
    proprietaire(false).await;
    refuse(
        autoriser(&banc, &support, &bloque.compte.email).await,
        StatusCode::CONFLICT,
        "ACCOUNT_WITHOUT_ACCESS",
    );
    proprietaire(true).await;
    let jeton = recevoir_un_lien(&banc, &support, &bloque.compte).await;
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.mfa_replacement_authorized'",
    )
    .bind(fermee)
    .fetch_one(&banc.admin)
    .await
    .expect("traces");
    assert_eq!(traces, 1, "l'école fermée en garde la trace");

    let (statut, corps) = ouvrir(&banc, &jeton, MOT_DE_PASSE).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let ticket = corps["mfa_enrollment_ticket"].clone();
    let saisie = json!({ "enrollment_ticket": ticket });
    let (statut, prepare) = poster(&banc, "/api/v1/auth/mfa/enroll", saisie).await;
    assert_eq!(statut, StatusCode::OK, "{prepare}");
    let cle = prepare["manual_key"].as_str().expect("clé");
    let saisie = json!({ "enrollment_ticket": ticket, "code": code(cle, 0) });
    let (statut, corps) = poster(&banc, "/api/v1/auth/mfa/confirm", saisie).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let codes = liste_codes(&corps);
    assert!(corps.get("access_token").is_none(), "aucune session");

    // Son nouveau second facteur le mène à ses données, et à rien d'autre.
    let facteur = json!({ "recovery_code": codes[0] });
    let (statut, corps) = entrer(&banc, &bloque.compte, facteur).await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");
    assert_eq!(corps["code"], "TENANT_INACTIVE");
    assert_eq!(
        corps["data"]["school_exit"]["schools"][0]["tenant_id"],
        json!(fermee)
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_essais_sur_un_lien_suivent_les_limites_de_la_connexion() {
    let banc = Banc::nouveau(Router::new()).await;
    let support = agent(&banc, "SUPER_ADMIN").await;
    let bloque = proteger(&banc, banc.compte("ENSEIGNANT").await).await;
    let jeton = recevoir_un_lien(&banc, &support, &bloque.compte).await;

    let mut essais = 0;
    loop {
        let (statut, corps) = ouvrir(&banc, &jeton, "PasLeBonMotDePasse2026").await;
        if statut == StatusCode::TOO_MANY_REQUESTS {
            assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
            break;
        }
        assert_eq!(statut, StatusCode::UNAUTHORIZED, "{corps}");
        essais += 1;
        assert!(essais <= 10, "aucune limite après {essais} essais");
    }
    // Un seul compteur : la connexion attend aussi, et le bon mot de passe avec elle.
    for (chemin, saisie) in [
        (
            "/api/v1/auth/login",
            json!({ "email": bloque.compte.email, "password": MOT_DE_PASSE }),
        ),
        (LIEN, json!({ "token": jeton, "password": MOT_DE_PASSE })),
    ] {
        refuse(
            poster(&banc, chemin, saisie).await,
            StatusCode::TOO_MANY_REQUESTS,
            "TOO_MANY_ATTEMPTS",
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_s_annule_par_une_nouvelle_demande_un_mot_de_passe_ou_une_desactivation() {
    let banc = Banc::nouveau(Router::new()).await;
    let support = agent(&banc, "SUPER_ADMIN").await;
    let bloque = proteger(&banc, banc.compte("ENSEIGNANT").await).await;
    let compte = &bloque.compte;
    let annule = (StatusCode::NOT_FOUND, "MFA_REPLACEMENT_LINK_INVALID");

    let premier = recevoir_un_lien(&banc, &support, compte).await;
    let second = recevoir_un_lien(&banc, &support, compte).await;
    refuse(
        ouvrir(&banc, &premier, MOT_DE_PASSE).await,
        annule.0,
        annule.1,
    );
    let (statut, ouvert) = ouvrir(&banc, &second, MOT_DE_PASSE).await;
    assert_eq!(statut, StatusCode::OK, "{ouvert}");

    // Une demande de plus annule aussi le ticket que le lien précédent avait donné.
    let troisieme = recevoir_un_lien(&banc, &support, compte).await;
    refuse(
        poster(
            &banc,
            "/api/v1/auth/mfa/enroll",
            json!({ "enrollment_ticket": ouvert["mfa_enrollment_ticket"] }),
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "MFA_ENROLLMENT_TICKET_INVALID",
    );
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(compte.user_id)
        .bind(hash_password(MOT_DE_PASSE).expect("hachage"))
        .execute(&banc.admin)
        .await
        .expect("mot de passe changé");
    refuse(
        ouvrir(&banc, &troisieme, MOT_DE_PASSE).await,
        annule.0,
        annule.1,
    );

    let perime = recevoir_un_lien(&banc, &support, compte).await;
    sqlx::query(
        "UPDATE mfa_replacements SET link_expires_at = now() - interval '1 second'
         WHERE user_id = $1 AND closed_at IS NULL",
    )
    .bind(compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("une heure écoulée");
    refuse(
        ouvrir(&banc, &perime, MOT_DE_PASSE).await,
        StatusCode::GONE,
        "MFA_REPLACEMENT_LINK_EXPIRED",
    );

    let dernier = recevoir_un_lien(&banc, &support, compte).await;
    let chemin = format!("/api/v1/users/{}/deactivate", compte.user_id);
    let (statut, corps) = banc.appeler("POST", &chemin, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    refuse(
        ouvrir(&banc, &dernier, MOT_DE_PASSE).await,
        annule.0,
        annule.1,
    );
    refuse(
        autoriser(&banc, &support, &compte.email).await,
        StatusCode::CONFLICT,
        "ACCOUNT_WITHOUT_ACCESS",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_compte_a_second_facteur_donne_aussi_un_code_pour_changer_son_mot_de_passe() {
    const CHEMIN: &str = "/api/v1/auth/change-password";
    let banc = Banc::nouveau(Router::new()).await;
    let protege = proteger(&banc, banc.compte("ENSEIGNANT").await).await;
    let compte = &protege.compte;
    let saisie = json!({ "current_password": MOT_DE_PASSE, "new_password": "SecondFleuve2026" });

    let par_mot_de_passe =
        prouver_par_code(&banc, compte, json!({ "password": MOT_DE_PASSE })).await;
    for reponse in [
        banc.appeler("POST", CHEMIN, compte, Some(saisie.clone()))
            .await,
        avec_preuve(&banc, CHEMIN, compte, &par_mot_de_passe, saisie.clone()).await,
    ] {
        refuse(reponse, StatusCode::UNAUTHORIZED, "STEP_UP_REQUIRED");
    }

    let moyen = json!({ "code": code(&protege.cle, 1) });
    let preuve = prouver_par_code(&banc, compte, moyen).await;
    let (statut, corps) = avec_preuve(&banc, CHEMIN, compte, &preuve, saisie).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    // Le second facteur et ses codes ne bougent pas.
    assert_eq!(etat_mfa(&banc, compte).await, (true, 9));
}
