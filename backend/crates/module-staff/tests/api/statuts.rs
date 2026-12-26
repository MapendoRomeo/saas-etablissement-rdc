//! US-08-05 : congé, suspension, reprise, fin de collaboration et archivage.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

use crate::outils::{
    banc, compter, cours_accessibles, details, employe, employe_de, id, lire, refuser, reussir,
    role_sur_mesure, type_contrat, version,
};

async fn changer(banc: &Banc, employe: Uuid, mut corps: Value) -> Value {
    corps["version"] = json!(version(banc, employe).await);
    reussir(
        banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/status"),
        corps,
    )
    .await
}

async fn acces(banc: &Banc, compte: &Compte) -> StatusCode {
    banc.appeler("GET", "/api/v1/me", compte, None).await.0
}

/// Employé titulaire de la classe B, enseignant en classe A, sous contrat.
async fn enseignant_sous_contrat(banc: &Banc, ecole: &Ecole) -> Uuid {
    let cdi = type_contrat(banc, "CDI").await;
    let employe = employe_de(banc, &ecole.enseignant_b).await;
    reussir(
        banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/contracts"),
        json!({
            "contract_type_id": cdi, "start_date": "2024-09-02", "base_salary_minor": 1,
            "currency": "USD", "activate": true,
        }),
    )
    .await;
    employe
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_suspension_annonce_puis_coupe_l_acces_et_la_reprise_le_rend() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let direction = banc.compte("DIRECTEUR").await;
    let employe = enseignant_sous_contrat(&banc, &ecole).await;
    let informatique = ecole.cours_a[2];
    assert_eq!(acces(&banc, &ecole.enseignant_b).await, StatusCode::OK);
    sqlx::query(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, invited_by, expires_at)
         VALUES (gen_random_uuid(), $1, 'invitee@example.rdc', 'PARENT',
                 encode(sha256(convert_to($1::text || 'suspension', 'UTF8')), 'hex'), 'pending',
                 $2, now() + interval '1 day')",
    )
    .bind(banc.tenant)
    .bind(ecole.enseignant_b.user_id)
    .execute(&banc.admin)
    .await
    .expect("invitation en attente");

    let apercu = lire(
        &banc,
        &direction,
        &format!("/employees/{employe}/status-impact?status=suspended"),
    )
    .await;
    assert_eq!(apercu["courses"][0]["subject"]["name"], "Informatique");
    assert_eq!(apercu["courses"][0]["effect"], "suspended");
    assert_eq!(apercu["homerooms"][0]["class"]["id"], json!(ecole.classe_b));
    assert_eq!(apercu["contracts"][0]["effect"], "suspended");
    assert_eq!(apercu["account"]["effect"], "blocked");
    assert_eq!(apercu["account"]["active_sessions"], 1);
    assert_eq!(apercu["account"]["pending_invitations_sent"], 1);
    // L'aperçu n'écrit rien.
    assert_eq!(acces(&banc, &ecole.enseignant_b).await, StatusCode::OK);

    let suspendu = reussir(
        &banc,
        &direction,
        "POST",
        &format!("/employees/{employe}/status"),
        json!({
            "status": "suspended", "reason": "Enquête interne",
            "version": version(&banc, employe).await,
        }),
    )
    .await;
    assert_eq!(suspendu["status"], "suspended");
    assert_eq!(suspendu["effects"]["account_effect"], "blocked");
    assert_eq!(suspendu["effects"]["sessions_revoked"], 1);
    assert_eq!(suspendu["teacher"]["status"], "inactive");
    assert_eq!(suspendu["current_contract"]["state"], "suspended");
    assert_eq!(banc.audits("employee.status_changed").await, 1);
    let trace: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE tenant_id = $1 AND action = 'iam.user_deactivated'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("une trace");
    assert_eq!(trace["invitations_revoked"], 1);
    let invitation: String =
        sqlx::query_scalar("SELECT status FROM tenant_invitations WHERE invited_by = $1")
            .bind(ecole.enseignant_b.user_id)
            .fetch_one(&banc.admin)
            .await
            .expect("invitation");
    assert_eq!(invitation, "revoked");
    assert_eq!(
        acces(&banc, &ecole.enseignant_b).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(
        cours_accessibles(&banc, &ecole.enseignant_b)
            .await
            .is_empty()
    );
    let vue = lire(
        &banc,
        &direction,
        &format!("/assignments/overview?class_id={}", ecole.classe_a),
    )
    .await;
    assert_eq!(vue["items"][0]["unassigned_count"], 1, "cours à pourvoir");
    // Aucune nouvelle affectation tant qu'il est suspendu.
    refuser(
        &banc,
        &direction,
        "POST",
        "/assignments/homeroom",
        json!({ "class_id": ecole.classe_a, "teacher_id": ecole.enseignant_b_id }),
        (StatusCode::CONFLICT, "TEACHER_NOT_ASSIGNABLE"),
    )
    .await;

    let repris = changer(
        &banc,
        employe,
        json!({ "status": "active", "account_action": "restore" }),
    )
    .await;
    assert_eq!(repris["status"], "active");
    assert_eq!(repris["status_reason"], Value::Null);
    assert_eq!(repris["effects"]["courses"][0]["effect"], "restored");
    assert_eq!(repris["effects"]["account_effect"], "restored");
    assert_eq!(repris["current_contract"]["state"], "in_force");
    assert_eq!(repris["account"]["status"], "active");
    assert_eq!(
        cours_accessibles(&banc, &ecole.enseignant_b).await,
        [informatique]
    );
    // L'ancienne session reste révoquée : il doit se reconnecter.
    assert_eq!(
        acces(&banc, &ecole.enseignant_b).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_confie_a_un_autre_pendant_la_suspension_n_est_pas_repris() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let employe = employe_de(&banc, &ecole.enseignant).await;
    changer(
        &banc,
        employe,
        json!({ "status": "suspended", "reason": "Enquête" }),
    )
    .await;
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/assignments/courses",
        json!({ "class_subject_id": ecole.cours_a[0], "teacher_id": ecole.enseignant_b_id }),
    )
    .await;
    let repris = changer(&banc, employe, json!({ "status": "active" })).await;
    let effets: Vec<(Value, Value)> = repris["effects"]["courses"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|cours| (cours["subject"]["name"].clone(), cours["effect"].clone()))
        .collect();
    assert_eq!(
        effets,
        [
            (json!("Français"), json!("restored")),
            (json!("Mathématiques"), json!("ended")),
        ]
    );
    // Sans demande explicite, l'accès n'est pas rouvert.
    assert_eq!(repris["effects"]["account_effect"], "none");
    assert_eq!(repris["account"]["status"], "suspended");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_fin_de_collaboration_termine_tout_et_garde_l_historique() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let employe = enseignant_sous_contrat(&banc, &ecole).await;
    let chemin = format!("/employees/{employe}/status");
    let refus = refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        json!({
            "status": "terminated", "effective_date": "2099-01-01",
            "version": version(&banc, employe).await,
        }),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert!(details(&refus).contains("reason") && details(&refus).contains("effective_date"));
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        json!({ "status": "terminated", "reason": "Démission", "version": 0 }),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;

    let parti = changer(
        &banc,
        employe,
        json!({ "status": "terminated", "reason": "Démission", "effective_date": "2026-12-15" }),
    )
    .await;
    assert_eq!(
        (parti["status"].clone(), parti["end_date"].clone()),
        (json!("terminated"), json!("2026-12-15"))
    );
    assert_eq!(parti["current_contract"], Value::Null);
    assert_eq!(
        acces(&banc, &ecole.enseignant_b).await,
        StatusCode::UNAUTHORIZED
    );
    let termines = compter(
        &banc.admin,
        "SELECT (SELECT count(*) FROM teaching_assignments WHERE tenant_id = $1 AND teacher_id = $2
                    AND status = 'ended' AND end_date = DATE '2026-12-15')
              + (SELECT count(*) FROM homeroom_assignments WHERE tenant_id = $1 AND teacher_id = $2
                    AND status = 'ended' AND end_date = DATE '2026-12-15')",
        banc.tenant,
        ecole.enseignant_b_id,
    )
    .await;
    assert_eq!(termines, 2);
    let contrats = lire(
        &banc,
        &banc.directeur,
        &format!("/employees/{employe}/contracts"),
    )
    .await;
    assert_eq!(contrats["items"][0]["status"], "terminated");
    assert_eq!(contrats["items"][0]["end_reason"], "Démission");
    // Plus de contrat ni de compte pour un employé parti.
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/contracts"),
        json!({}),
        (StatusCode::CONFLICT, "EMPLOYEE_NOT_ACTIVE"),
    )
    .await;

    // Archivage, restauration, puis réembauche.
    changer(&banc, employe, json!({ "status": "archived" })).await;
    let fiche = lire(&banc, &banc.directeur, &format!("/employees/{employe}")).await;
    let mut identite = json!({
        "last_name": "Ngoy", "first_name": "Henri", "function_title": "Enseignant",
        "hire_date": "2024-09-02",
    });
    identite["version"] = fiche["version"].clone();
    refuser(
        &banc,
        &banc.directeur,
        "PUT",
        &format!("/employees/{employe}"),
        identite,
        (StatusCode::CONFLICT, "EMPLOYEE_ARCHIVED"),
    )
    .await;
    let restaure = changer(&banc, employe, json!({ "status": "terminated" })).await;
    assert_eq!(
        restaure["end_date"], "2026-12-15",
        "date de départ conservée"
    );
    let reembauche = changer(&banc, employe, json!({ "status": "active" })).await;
    assert_eq!(reembauche["end_date"], Value::Null);
    assert_eq!(reembauche["teacher"]["status"], "active");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_transitions_sont_controlees() {
    let banc = banc().await;
    let gestionnaire = role_sur_mesure(&banc, &["employee.read", "employee.update"]).await;
    let paul = id(&employe(&banc, "Kasongo", "Paul", "Gardien").await);
    let chemin = format!("/employees/{paul}/status");
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        json!({ "status": "archived", "version": version(&banc, paul).await }),
        (StatusCode::CONFLICT, "INVALID_TRANSITION"),
    )
    .await;
    // Un congé ne touche pas aux contrats : il s'enregistre sans droit sur eux.
    let conge = reussir(
        &banc,
        &gestionnaire,
        "POST",
        &chemin,
        json!({ "status": "on_leave", "reason": "Maternité", "version": version(&banc, paul).await }),
    )
    .await;
    assert_eq!(
        (
            conge["status"].clone(),
            conge["effects"]["contract_count"].clone()
        ),
        (json!("on_leave"), json!(0))
    );
    refuser(
        &banc,
        &banc.directeur,
        "GET",
        &format!("/employees/{paul}/status-impact?status=on_leave"),
        Value::Null,
        (StatusCode::CONFLICT, "INVALID_TRANSITION"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn on_ne_se_suspend_pas_soi_meme_ni_le_dernier_administrateur() {
    let banc = banc().await;
    let direction = banc.compte("DIRECTEUR").await;
    let rattacher = async |nom: &str, compte: Uuid| {
        let fiche = employe(&banc, nom, "Jean", "Direction").await;
        reussir(
            &banc,
            &banc.directeur,
            "POST",
            &format!("/employees/{}/account", id(&fiche)),
            json!({ "user_id": compte }),
        )
        .await;
        id(&fiche)
    };
    let promoteur = rattacher("Kabongo", banc.directeur.user_id).await;
    let directeur = rattacher("Mulamba", direction.user_id).await;
    let suspension = async |employe: Uuid| {
        json!({
            "status": "suspended", "reason": "Essai", "version": version(&banc, employe).await,
        })
    };
    refuser(
        &banc,
        &direction,
        "POST",
        &format!("/employees/{directeur}/status"),
        suspension(directeur).await,
        (StatusCode::CONFLICT, "SELF_STATUS_CHANGE"),
    )
    .await;
    refuser(
        &banc,
        &direction,
        "POST",
        &format!("/employees/{promoteur}/status"),
        suspension(promoteur).await,
        (StatusCode::CONFLICT, "LAST_ACTIVE_ADMIN"),
    )
    .await;
    assert_eq!(acces(&banc, &banc.directeur).await, StatusCode::OK);
    let fiche = lire(&banc, &direction, &format!("/employees/{promoteur}")).await;
    assert_eq!(fiche["status"], "active", "rien n'a été écrit");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_d_eleve_garde_l_espace_famille_s_il_n_a_plus_de_role_professionnel() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    // Irène Kabila, parent vérifiée, est aussi employée et comptable.
    let personne: Uuid =
        sqlx::query_scalar("SELECT id FROM persons WHERE tenant_id = $1 AND user_id = $2")
            .bind(banc.tenant)
            .bind(ecole.parent.user_id)
            .fetch_one(&banc.admin)
            .await
            .expect("personne");
    let role = "INSERT INTO membership_role_assignments
                    (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
                VALUES (gen_random_uuid(), $1, $2, 'system', 'COMPTABLE', $3)";
    sqlx::query(role)
        .bind(banc.tenant)
        .bind(ecole.parent.membership_id)
        .bind(banc.directeur.user_id)
        .execute(&banc.admin)
        .await
        .expect("rôle comptable");
    let employe = id(&reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        json!({ "person_id": personne, "function_title": "Comptable", "hire_date": "2026-09-01" }),
    )
    .await);
    let depart = json!({
        "status": "terminated", "reason": "Fin de mission", "account_action": "keep",
        "version": version(&banc, employe).await,
    });
    let chemin = format!("/employees/{employe}/status");
    let apercu = lire(
        &banc,
        &banc.directeur,
        &format!("{chemin}-impact?status=terminated"),
    )
    .await;
    assert_eq!(apercu["account"]["is_family"], true);
    assert_eq!(apercu["account"]["can_keep_family_access"], false);
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        depart.clone(),
        (StatusCode::UNPROCESSABLE_ENTITY, "ACCOUNT_HAS_STAFF_ROLES"),
    )
    .await;
    sqlx::query(
        "DELETE FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2 AND role_code = 'COMPTABLE'",
    )
    .bind(banc.tenant)
    .bind(ecole.parent.membership_id)
    .execute(&banc.admin)
    .await
    .expect("retrait du rôle");
    let parti = reussir(&banc, &banc.directeur, "POST", &chemin, depart).await;
    assert_eq!(parti["effects"]["account_effect"], "kept");
    assert_eq!(acces(&banc, &ecole.parent).await, StatusCode::OK);
}
