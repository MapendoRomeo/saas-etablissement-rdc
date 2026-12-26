//! Comptes de la plateforme (FR-SAAS-011) et son journal (FR-AUD-005).

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::commun::{Plateforme, donner_role_global, texte, uuid};

const COMPTES: &str = "/api/v1/platform/accounts";
const JOURNAL: &str = "/api/v1/platform/audit/events";

impl Plateforme {
    /// L'espace qui accueille ces comptes, tel que `compte-plateforme` le crée.
    async fn espace(&self) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO tenants (id, code, name, status, activated_at)
             VALUES ($1, 'plateforme', 'Administration de la plateforme', 'active', now())
             ON CONFLICT (code) DO UPDATE SET code = excluded.code RETURNING id",
        )
        .bind(Uuid::now_v7())
        .fetch_one(&self.banc.admin)
        .await
        .expect("espace technique")
    }

    /// Avec une identité confirmée, comme le site l'envoie.
    async fn confirmer(&self, chemin: &str, compte: &Compte, corps: Value) -> (StatusCode, Value) {
        let jeton = self.banc.confirmation(compte);
        self.banc
            .appeler_avec(
                "POST",
                chemin,
                compte,
                Some(corps),
                &[("x-step-up-token", &jeton)],
            )
            .await
    }

    async fn roles_de(&self, compte: Uuid) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT role_code FROM global_role_assignments WHERE user_id = $1 ORDER BY role_code",
        )
        .bind(compte)
        .fetch_all(&self.banc.admin)
        .await
        .expect("rôles")
    }

    async fn journal(&self, filtres: &str) -> Value {
        let (statut, corps) = self
            .banc
            .appeler("GET", &format!("{JOURNAL}?{filtres}"), &self.admin, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }
}

fn octroi(adresse: &str, role: &str) -> Value {
    json!({ "email": adresse, "role": role, "reason": "Nouvelle recrue" })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn inviter_une_adresse_cree_son_compte_et_lui_ecrit() {
    let p = Plateforme::nouvelle().await;
    let espace = p.espace().await;
    let adresse = format!("agent-{}@example.cd", Uuid::new_v4().simple());
    let saisie = octroi(&adresse.to_uppercase(), "SUPER_COMPTABLE");

    // Une session laissée ouverte ne suffit pas.
    let (statut, corps) = p
        .banc
        .appeler("POST", COMPTES, &p.admin, Some(saisie.clone()))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::UNAUTHORIZED, "STEP_UP_REQUIRED")
    );
    let (statut, corps) = p.confirmer(COMPTES, &p.admin, saisie.clone()).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["email_sent"], true);
    let compte = &corps["account"];
    assert_eq!(compte["email"], json!(adresse));
    assert_eq!(compte["roles"][0]["code"], "SUPER_COMPTABLE");
    assert_eq!(compte["roles"][0]["granted_by"], json!(p.admin.email));
    let id = uuid(&compte["user_id"]);
    let membre: String = sqlx::query_scalar(
        "SELECT status FROM tenant_memberships WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(espace)
    .bind(id)
    .fetch_one(&p.banc.admin)
    .await
    .expect("accès à l'espace");
    assert_eq!(membre, "active");

    // Le lien reçu sert à choisir le mot de passe, et prouve l'adresse.
    let messages = p.banc.emails.attendre(1).await;
    assert_eq!(messages[0].destinataire, adresse);
    assert!(messages[0].corps_texte.contains("super-comptable"));
    let jeton = messages[0]
        .corps_texte
        .split("token=")
        .nth(1)
        .and_then(|suite| suite.split_whitespace().next())
        .expect("lien")
        .to_string();
    let (statut, _, octets) = p
        .banc
        .appeler_brut(
            "POST",
            "/api/v1/auth/reset-password",
            None,
            Some(json!({ "token": jeton, "password": "Un-mot-de-passe-2026" })),
            &[],
        )
        .await;
    assert_eq!(
        statut,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&octets)
    );

    let (statut, corps) = p.confirmer(COMPTES, &p.admin, saisie).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "ROLE_ALREADY_GRANTED")
    );
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
          WHERE action = 'iam.platform_access_granted' AND resource_id = $1",
    )
    .bind(id)
    .fetch_one(&p.banc.admin)
    .await
    .expect("audit");
    assert_eq!(trace["reason"], "Nouvelle recrue");
    assert!(!trace.to_string().contains(&adresse), "adresse masquée");

    let (_, liste) = p
        .banc
        .appeler("GET", &format!("{COMPTES}?page_size=100"), &p.admin, None)
        .await;
    let ligne = liste["items"]
        .as_array()
        .expect("comptes")
        .iter()
        .find(|ligne| ligne["user_id"] == json!(id))
        .expect("nouveau compte")
        .clone();
    assert_eq!(ligne["last_login_at"], Value::Null, "pas encore entré");
    assert_eq!(ligne["mine"], false);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn donner_puis_retirer_un_role_ferme_les_sessions_et_garde_l_ecole() {
    let p = Plateforme::nouvelle().await;
    let espace = p.espace().await;
    let enseignant = p.banc.compte("ENSEIGNANT").await;
    let (statut, corps) = p
        .confirmer(
            COMPTES,
            &p.admin,
            octroi(&enseignant.email, "SUPER_COMPTABLE"),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    // Sa session avait pu s'ouvrir sans second facteur : elle ne porte pas ce rôle.
    let (statut, _) = p.banc.appeler("GET", "/api/v1/me", &enseignant, None).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
    let message = &p.banc.emails.attendre(1).await[0];
    assert!(
        !message.corps_texte.contains("token="),
        "il a déjà un mot de passe"
    );

    // Elle se reconnecte ; retirer son dernier rôle ferme aussi cette session. La version
    // d'avant la fermeture rend valable le jeton que ce test possède déjà.
    sqlx::query(
        "UPDATE sessions SET status = 'active', revoked_at = NULL, revoked_reason = NULL,
                version = version - 1
          WHERE user_id = $1",
    )
    .bind(enseignant.user_id)
    .execute(&p.banc.admin)
    .await
    .expect("nouvelle session");
    let (statut, _) = p.banc.appeler("GET", "/api/v1/me", &enseignant, None).await;
    assert_eq!(statut, StatusCode::OK);

    let chemin = format!("{COMPTES}/{}/revoke", enseignant.user_id);
    let retrait = json!({ "role": "SUPER_COMPTABLE", "reason": "Fin de mission" });
    let (statut, corps) = p
        .banc
        .appeler("POST", &chemin, &p.admin, Some(retrait.clone()))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::UNAUTHORIZED, "STEP_UP_REQUIRED")
    );
    let (statut, corps) = p.confirmer(&chemin, &p.admin, retrait.clone()).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["account"]["roles"], json!([]));
    assert!(p.roles_de(enseignant.user_id).await.is_empty());
    let (statut, _) = p.banc.appeler("GET", "/api/v1/me", &enseignant, None).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
    let messages = p.banc.emails.attendre(2).await;
    assert!(
        messages[1]
            .corps_texte
            .contains("Vous n'êtes plus super-comptable")
    );
    let acces: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT tenant_id, status FROM tenant_memberships WHERE user_id = $1 ORDER BY status",
    )
    .bind(enseignant.user_id)
    .fetch_all(&p.banc.admin)
    .await
    .expect("appartenances");
    assert_eq!(
        acces,
        [
            (p.banc.tenant, "active".to_string()),
            (espace, "revoked".to_string())
        ],
        "son école lui reste"
    );
    let (statut, _) = p.confirmer(&chemin, &p.admin, retrait).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);

    // Ce qui concerne cette personne se retrouve au journal, à son nom.
    let lu = p
        .journal(&format!("target_user_id={}", enseignant.user_id))
        .await;
    let actions: Vec<&str> = lu["items"]
        .as_array()
        .expect("journal")
        .iter()
        .map(|acte| texte(&acte["action"]))
        .collect();
    assert_eq!(
        actions,
        ["iam.platform_access_revoked", "iam.platform_access_granted"]
    );
    assert_eq!(lu["items"][0]["after_data"]["reason"], "Fin de mission");
    assert_eq!(lu["items"][0]["tenant"], Value::Null, "aucune école");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn personne_n_agit_sur_soi_ni_ne_laisse_la_plateforme_sans_administrateur() {
    let p = Plateforme::nouvelle().await;
    p.espace().await;
    let retrait = json!({ "role": "SUPER_ADMIN", "reason": "Départ de l'équipe" });
    for (chemin, corps) in [
        (
            format!("{COMPTES}/{}/revoke", p.admin.user_id),
            retrait.clone(),
        ),
        (
            COMPTES.to_string(),
            octroi(&p.admin.email, "SUPER_COMPTABLE"),
        ),
    ] {
        let (statut, corps) = p.confirmer(&chemin, &p.admin, corps).await;
        assert_eq!(
            (statut, texte(&corps["code"])),
            (StatusCode::CONFLICT, "OWN_ACCOUNT")
        );
    }

    // Deux administrateurs se retirent l'un l'autre au même instant : un seul y parvient.
    let collegue = p.banc.compte_sans_role().await;
    donner_role_global(&p.banc, &collegue, "SUPER_ADMIN").await;
    let vers_collegue = format!("{COMPTES}/{}/revoke", collegue.user_id);
    let vers_admin = format!("{COMPTES}/{}/revoke", p.admin.user_id);
    let (premier, second) = tokio::join!(
        p.confirmer(&vers_collegue, &p.admin, retrait.clone()),
        p.confirmer(&vers_admin, &collegue, retrait.clone()),
    );
    let reussis = [&premier, &second]
        .iter()
        .filter(|(statut, _)| *statut == StatusCode::OK)
        .count();
    assert_eq!(reussis, 1, "{premier:?} {second:?}");
    let restants =
        p.roles_de(p.admin.user_id).await.len() + p.roles_de(collegue.user_id).await.len();
    assert_eq!(restants, 1);
    let dernier = if p.roles_de(p.admin.user_id).await.is_empty() {
        &collegue
    } else {
        &p.admin
    };

    // La base refuse elle-même de retirer le dernier, quel que soit l'appelant.
    let mut tx = p.banc.admin.begin().await.expect("transaction");
    sqlx::query(
        "DELETE FROM global_role_assignments WHERE role_code = 'SUPER_ADMIN' AND user_id <> $1",
    )
    .bind(dernier.user_id)
    .execute(&mut *tx)
    .await
    .expect("il n'en reste qu'un");
    sqlx::query(
        "INSERT INTO saas_role_permissions (role_code, permission_code)
                 VALUES ('SUPER_COMPTABLE', 'saas.admin.manage')",
    )
    .execute(&mut *tx)
    .await
    .expect("autre rôle habilité");
    sqlx::query("SELECT set_config('app.tenant_id', saas_espace_plateforme()::text, true)")
        .execute(&mut *tx)
        .await
        .expect("contexte");
    let refus = sqlx::query_scalar::<_, Value>("SELECT saas_retirer_role($1, $2, 'SUPER_ADMIN')")
        .bind(p.comptable.user_id)
        .bind(dernier.user_id)
        .fetch_one(&mut *tx)
        .await
        .expect_err("dernier administrateur");
    let refus = refus
        .as_database_error()
        .expect("refus métier")
        .constraint();
    assert_eq!(refus, Some("LAST_SUPER_ADMIN"));
    tx.rollback().await.expect("annulation");

    for (compte, attendu) in [
        (&p.comptable, StatusCode::FORBIDDEN),
        (&p.banc.directeur, StatusCode::FORBIDDEN),
    ] {
        let (statut, _) = p.banc.appeler("GET", COMPTES, compte, None).await;
        assert_eq!(statut, attendu);
        let (statut, _) = p
            .confirmer(COMPTES, compte, octroi("x@example.cd", "SUPER_ADMIN"))
            .await;
        assert_eq!(statut, attendu);
    }
    let (statut, corps) = p
        .confirmer(
            COMPTES,
            dernier,
            json!({ "email": "sans-arobase", "role": "DIRECTEUR", "reason": "x" }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["details"].as_array().expect("détails").len(), 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_espace_technique_ne_se_liste_pas_parmi_les_ecoles() {
    let p = Plateforme::nouvelle().await;
    p.espace().await;
    for chemin in [
        "/api/v1/platform/tenants?q=administration",
        "/api/v1/platform/subscriptions/unsubscribed?q=administration",
    ] {
        let (statut, corps) = p.banc.appeler("GET", chemin, &p.admin, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        assert!(
            corps["items"]
                .as_array()
                .expect("écoles")
                .iter()
                .all(|ecole| ecole["code"] != "plateforme"),
            "{chemin}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_journal_de_la_plateforme_ne_montre_que_ses_propres_actes() {
    let p = Plateforme::nouvelle().await;
    let (client, voisine) = (p.client().await, p.client().await);
    let offre = p.offre(json!({})).await;
    p.abonner(&client, &offre, false).await;
    p.abonner(&voisine, &offre, false).await;
    let (statut, _) = p
        .banc
        .appeler(
            "POST",
            &format!("/api/v1/platform/tenants/{}/suspend", client.id),
            &p.admin,
            Some(json!({ "reason": "Vérification du journal" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    // Ce que l'école fait chez elle n'y figure pas, même quand la plateforme le demande :
    // l'heure et l'appareil d'où elle ouvre sa propre facture ne regardent qu'elle.
    let facture = p.factures(&voisine).await.remove(0);
    let (statut, _, _) = p
        .banc
        .appeler_brut(
            "GET",
            &format!(
                "/api/v1/subscriptions/invoices/{}/pdf",
                texte(&facture["id"])
            ),
            Some(&voisine.direction),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(
        p.audits(&voisine, "subscription_invoice.downloaded").await,
        1,
        "elle le lit dans le sien"
    );
    let chez_elle = p.journal(&format!("tenant_id={}", voisine.id)).await;
    assert!(
        chez_elle["items"]
            .as_array()
            .expect("événements")
            .iter()
            .all(|acte| acte["actor_user_id"] != json!(voisine.direction.user_id)),
        "{chez_elle}"
    );
    for (action, metadata) in [
        ("student.created", json!({})),
        ("payment.recorded", json!({})),
        (
            "iam.invitation_created",
            json!({ "is_initial_admin": false }),
        ),
        (
            "iam.invitation_created",
            json!({ "is_initial_admin": true }),
        ),
        ("support.access_refused", json!({})),
    ] {
        sqlx::query(
            "INSERT INTO audit_events
                 (id, tenant_id, actor_user_id, action, resource_type, metadata, request_id)
             VALUES (gen_random_uuid(), $1, $2, $3, 'essai', $4, 'req_essai')",
        )
        .bind(client.id)
        .bind(client.direction.user_id)
        .bind(action)
        .bind(metadata)
        .execute(&p.banc.admin)
        .await
        .expect("trace");
    }
    let ecole = format!("tenant_id={}", client.id);
    let lu = p.journal(&format!("{ecole}&page_size=100")).await;
    let mut actions: Vec<&str> = lu["items"]
        .as_array()
        .expect("événements")
        .iter()
        .map(|evenement| texte(&evenement["action"]))
        .collect();
    actions.sort_unstable();
    assert_eq!(
        actions,
        [
            "iam.invitation_created",
            "saas_invoice.issued",
            "subscription.created",
            "support.access_refused",
            "tenant.suspended",
        ]
    );
    assert_eq!(lu["total"], 5);
    let suspension = &p.journal(&format!("{ecole}&action=tenant.suspended")).await["items"][0];
    assert_eq!(suspension["actor_email"], json!(p.admin.email));
    assert_eq!(suspension["metadata"]["reason"], "Vérification du journal");
    assert_eq!(suspension["tenant"]["id"], json!(client.id));
    assert_eq!(suspension["result"], "success");

    // Mêmes filtres que le journal d'une école.
    let demain = chrono::Utc::now().date_naive() + chrono::Days::new(1);
    for (filtre, total) in [
        ("result=refused".to_string(), 1),
        ("resource_type=saas_invoice".to_string(), 1),
        (format!("actor_user_id={}", client.direction.user_id), 2),
        (format!("resource_id={}", client.id), 1),
        (format!("from={demain}"), 0),
        (format!("to={demain}"), 5),
        ("action=student.created".to_string(), 0),
        ("page_size=2&page=3".to_string(), 5),
    ] {
        let lu = p.journal(&format!("{ecole}&{filtre}")).await;
        assert_eq!(lu["total"], total, "{filtre}");
    }
    let derniere = p.journal(&format!("{ecole}&page_size=2&page=3")).await;
    assert_eq!(derniere["items"].as_array().expect("page").len(), 1);
    assert_eq!(derniere["page"], 3);
    for invalide in ["result=inconnu", "from=2026-02-02&to=2026-02-01"] {
        let (statut, _) = p
            .banc
            .appeler("GET", &format!("{JOURNAL}?{invalide}"), &p.admin, None)
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{invalide}");
    }
    for compte in [&p.comptable, &p.banc.directeur] {
        let (statut, _) = p.banc.appeler("GET", JOURNAL, compte, None).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }

    // Le journal grossit avec les écoles : ces lectures passent par leur propre index.
    let mut tx = p.banc.admin.begin().await.expect("transaction");
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .expect("réglage");
    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT id FROM audit_events
          WHERE split_part(action, '.', 1) IN ('subscription', 'saas_invoice', 'saas_rate',
                    'saas_expense', 'saas_report', 'saas_settings', 'saas_message', 'support')
             OR action IN ('tenant.provisioned', 'tenant.activated', 'tenant.suspended',
                    'tenant.reactivated', 'tenant.archived', 'tenant.application_accepted',
                    'tenant.application_refused', 'tenant.application_held',
                    'iam.platform_access_granted', 'iam.platform_access_revoked',
                    'iam.mfa_replacement_authorized')
             OR (action = 'iam.invitation_created' AND metadata ->> 'is_initial_admin' = 'true')
          ORDER BY created_at DESC, id DESC LIMIT 20",
    )
    .fetch_all(&mut *tx)
    .await
    .expect("plan");
    assert!(
        plan.iter()
            .any(|ligne| ligne.contains("audit_events_plateforme_idx")),
        "{plan:#?}"
    );
}
