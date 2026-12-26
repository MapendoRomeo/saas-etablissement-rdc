//! US-05-06 : un accès support n'existe que si l'établissement l'autorise,
//! s'arrête seul, se révoque aussitôt et laisse une trace chez l'établissement.
//! Contrôle aussi le cloisonnement des tables et des fonctions de la plateforme.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::commun::{Client, Plateforme, donner_role_global, texte, uuid};

const SUPPORT: &str = "/api/v1/platform/support";

impl Plateforme {
    async fn demander(&self, client: &Client, agent: &Compte) -> (StatusCode, Value) {
        self.banc
            .appeler(
                "POST",
                SUPPORT,
                agent,
                Some(json!({
                    "tenant_id": client.id, "ticket": "TCK-1042",
                    "reason": "Bulletins introuvables après publication", "duration_minutes": 60,
                })),
            )
            .await
    }

    async fn decider_acces(
        &self,
        compte: &Compte,
        acces: &Value,
        decision: &str,
        note: Value,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                &format!(
                    "/api/v1/subscriptions/support/{}/{decision}",
                    texte(&acces["id"])
                ),
                compte,
                Some(json!({ "note": note })),
                &[("X-Step-Up-Token", &self.banc.confirmation(compte))],
            )
            .await
    }

    async fn diagnostiquer(&self, agent: &Compte, acces: &Value) -> (StatusCode, Value) {
        self.banc
            .appeler(
                "GET",
                &format!("{SUPPORT}/{}/diagnostic", texte(&acces["id"])),
                agent,
                None,
            )
            .await
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_acces_support_s_autorise_se_trace_et_se_revoque() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let (statut, acces) = p.demander(&client, &p.admin).await;
    assert_eq!(statut, StatusCode::CREATED, "{acces}");
    assert_eq!(acces["status"], "requested");
    assert_eq!(acces["scope"], "read_only");
    assert!(acces["expires_at"].is_null());
    assert_eq!(p.audits(&client, "support.access_requested").await, 1);
    assert_eq!(
        p.notifications(&client, "support.access_requested").await,
        1
    );

    // Une demande ne donne aucun droit.
    let (statut, corps) = p.diagnostiquer(&p.admin, &acces).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::FORBIDDEN, "SUPPORT_ACCESS_INACTIVE")
    );
    let (statut, corps) = p.demander(&client, &p.admin).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "SUPPORT_ACCESS_PENDING")
    );

    // L'école voit qui demande, pourquoi et pour combien de temps.
    let (statut, vus) = p
        .banc
        .appeler(
            "GET",
            "/api/v1/subscriptions/support",
            &client.direction,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(vus["items"][0]["agent"]["label"], json!(p.admin.email));
    assert_eq!(vus["items"][0]["duration_minutes"], 60);

    let (statut, autorise) = p
        .decider_acces(&client.direction, &acces, "approve", json!(null))
        .await;
    assert_eq!(statut, StatusCode::OK, "{autorise}");
    assert_eq!(autorise["status"], "active");
    assert_eq!(p.audits(&client, "support.access_granted").await, 1);
    let (statut, corps) = p
        .decider_acces(&client.direction, &acces, "approve", json!(null))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "SUPPORT_REQUEST_CLOSED")
    );

    // Chaque lecture est comptée et inscrite dans le journal de l'école.
    for lecture in 1..=2 {
        let (statut, corps) = p.diagnostiquer(&p.admin, &acces).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        assert_eq!(corps["access"]["use_count"], lecture);
        assert_eq!(
            corps["diagnostic"]["establishment"]["name"],
            "École du banc"
        );
        assert_eq!(corps["diagnostic"]["counts"]["members"], 1);
        assert_eq!(p.audits(&client, "support.access_used").await, lecture);
    }
    let (_, corps) = p.diagnostiquer(&p.admin, &acces).await;
    let activite = corps["diagnostic"]["recent_activity"].to_string();
    assert!(activite.contains("support.access_used"));
    assert!(
        !activite.contains('@'),
        "aucune adresse dans le diagnostic : {activite}"
    );
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events WHERE tenant_id = $1 AND action = 'support.access_used'
          ORDER BY created_at LIMIT 1",
    )
    .bind(client.id)
    .fetch_one(&p.banc.admin)
    .await
    .expect("trace");
    assert_eq!(trace["support_access_id"], acces["id"]);
    assert_eq!(trace["ticket"], "TCK-1042");

    let (statut, _) = p
        .decider_acces(&client.direction, &acces, "revoke", json!(null))
        .await;
    assert_eq!(
        statut,
        StatusCode::UNPROCESSABLE_ENTITY,
        "le motif est obligatoire"
    );
    let (statut, revoque) = p
        .decider_acces(
            &client.direction,
            &acces,
            "revoke",
            json!("Incident résolu"),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{revoque}");
    assert_eq!(revoque["status"], "revoked");
    assert_eq!(revoque["revoked_by_platform"], false);
    assert_eq!(p.audits(&client, "support.access_revoked").await, 1);
    let (statut, _) = p.diagnostiquer(&p.admin, &acces).await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "la révocation est immédiate");
    assert_eq!(p.audits(&client, "support.access_used").await, 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_acces_expire_seul_se_refuse_et_se_rend() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let (_, acces) = p.demander(&client, &p.admin).await;
    p.decider_acces(&client.direction, &acces, "approve", json!("D'accord"))
        .await;
    p.vieillir(
        "UPDATE support_access_grants SET starts_at = starts_at - interval '61 minutes',
                expires_at = expires_at - interval '61 minutes' WHERE id = $1",
        uuid(&acces["id"]),
    )
    .await;
    // Aucune tâche planifiée n'est passée : l'heure suffit.
    let (statut, _) = p.diagnostiquer(&p.admin, &acces).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (_, liste) = p
        .banc
        .appeler(
            "GET",
            &format!("{SUPPORT}?status=expired&page_size=100"),
            &p.admin,
            None,
        )
        .await;
    assert!(
        liste["items"]
            .as_array()
            .expect("liste")
            .iter()
            .any(|a| a["id"] == acces["id"])
    );

    let (_, refuse) = p.demander(&client, &p.admin).await;
    let (statut, corps) = p
        .decider_acces(
            &client.direction,
            &refuse,
            "refuse",
            json!("Pas pendant les examens"),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "refused");
    assert_eq!(p.audits(&client, "support.access_refused").await, 1);
    let (statut, _) = p.diagnostiquer(&p.admin, &refuse).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);

    let (_, rendu) = p.demander(&client, &p.admin).await;
    let (statut, corps) = p
        .banc
        .appeler(
            "POST",
            &format!("{SUPPORT}/{}/close", texte(&rendu["id"])),
            &p.admin,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["revoked_by_platform"], true);
    let (statut, corps) = p
        .decider_acces(&client.direction, &rendu, "approve", json!(null))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "SUPPORT_REQUEST_CLOSED")
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn personne_n_obtient_un_acces_qui_ne_lui_est_pas_accorde() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let (statut, _) = p.demander(&client, &p.comptable).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, corps) = p
        .banc
        .appeler(
            "POST",
            SUPPORT,
            &p.admin,
            Some(json!({
                "tenant_id": client.id, "ticket": "", "reason": "court", "duration_minutes": 481,
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        corps["details"].as_array().expect("détails").len(),
        3,
        "{corps}"
    );

    let (_, acces) = p.demander(&client, &p.admin).await;
    // Un autre agent, même habilité, ne se sert pas de l'accès d'un collègue.
    let collegue = p.banc.compte_sans_role().await;
    donner_role_global(&p.banc, &collegue, "SUPER_ADMIN").await;
    let (statut, _) = p.diagnostiquer(&collegue, &acces).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    // Ni une autre école, ni l'agent lui-même, ne décident à la place du client.
    for compte in [&p.banc.directeur, &p.admin] {
        let (statut, _) = p
            .decider_acces(compte, &acces, "approve", json!(null))
            .await;
        assert!(
            matches!(statut, StatusCode::NOT_FOUND | StatusCode::FORBIDDEN),
            "{statut}"
        );
    }
    // Un agent qui dirige l'école visée ne s'autorise pas lui-même.
    donner_role_global(&p.banc, &p.banc.directeur, "SUPER_ADMIN").await;
    let sienne = Client {
        id: p.banc.tenant,
        direction: p.banc.directeur.clone(),
    };
    let (statut, propre) = p.demander(&sienne, &sienne.direction).await;
    assert_eq!(statut, StatusCode::CREATED, "{propre}");
    let (statut, corps) = p
        .decider_acces(&sienne.direction, &propre, "approve", json!(null))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::FORBIDDEN, "SUPPORT_SELF_APPROVAL")
    );
    // Un enseignant ne décide pas et ne voit pas l'abonnement.
    let enseignant = p.banc.compte("ENSEIGNANT").await;
    let (statut, _) = p
        .decider_acces(&enseignant, &propre, "approve", json!(null))
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    for chemin in ["current", "invoices", "support"] {
        let (statut, _) = p
            .banc
            .appeler(
                "GET",
                &format!("/api/v1/subscriptions/{chemin}"),
                &enseignant,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{chemin}");
    }
    // Un rôle de direction sans propriété décide.
    let directeur = p.banc.compte("DIRECTEUR").await;
    let (statut, corps) = p
        .decider_acces(&directeur, &propre, "approve", json!(null))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    // La permission de plateforme retirée, l'accès autorisé ne sert plus.
    sqlx::query("DELETE FROM global_role_assignments WHERE user_id = $1")
        .bind(p.banc.directeur.user_id)
        .execute(&p.banc.admin)
        .await
        .expect("retrait du rôle");
    let (statut, _) = p.diagnostiquer(&p.banc.directeur, &propre).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    assert_eq!(p.banc.audits("support.access_used").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn app_rw_n_atteint_ces_donnees_que_par_les_fonctions_prevues() {
    let p = Plateforme::nouvelle().await;
    for table in [
        "saas_modules",
        "saas_plans",
        "saas_plan_modules",
        "saas_subscriptions",
        "saas_subscription_modules",
        "saas_subscription_events",
        "saas_document_sequences",
        "saas_invoices",
        "saas_exchange_rates",
        "saas_payments",
        "saas_credit_notes",
        "support_access_grants",
        "saas_settings",
        "saas_expenses",
        "saas_messages",
        "saas_message_schools",
    ] {
        for privilege in ["SELECT", "INSERT", "UPDATE", "DELETE", "TRUNCATE"] {
            let accorde: bool = sqlx::query_scalar("SELECT has_table_privilege('app_rw', $1, $2)")
                .bind(table)
                .bind(privilege)
                .fetch_one(&p.banc.admin)
                .await
                .expect("privilège");
            assert!(!accorde, "{privilege} sur {table}");
        }
    }
    // Appelable par `app_rw` ⇔ SECURITY DEFINER avec `search_path` fixé ; rien
    // n'est ouvert à PUBLIC.
    let ecarts: Vec<String> = sqlx::query_scalar(
        "SELECT p.oid::regprocedure::text FROM pg_proc p
           JOIN pg_namespace n ON n.oid = p.pronamespace
          WHERE n.nspname = 'public' AND p.proname ~ '^(saas|support)_'
            AND (EXISTS (SELECT 1 FROM aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
                          WHERE a.grantee = 0)
                 OR NOT coalesce(p.proconfig::text LIKE '%search_path=public, pg_temp%', false)
                 OR (has_function_privilege('app_rw', p.oid, 'EXECUTE') AND NOT p.prosecdef))",
    )
    .fetch_all(&p.banc.admin)
    .await
    .expect("fonctions");
    assert!(ecarts.is_empty(), "fonctions non conformes : {ecarts:?}");

    // La base refuse elle-même un acteur sans permission globale, quel que soit
    // l'appelant.
    let pool = p.banc.etat.pool();
    let directeur = p.banc.directeur.user_id;
    for sql in [
        "SELECT saas_lister_plans($1)",
        "SELECT saas_lister_abonnements($1, NULL, NULL, NULL, 10, 0)",
        "SELECT saas_lister_factures($1, NULL, NULL, NULL, NULL, 10, 0)",
        "SELECT saas_lister_taux($1)",
        "SELECT support_lister_acces($1, NULL, 10, 0)",
        "SELECT to_jsonb(saas_etablissement_concerne($1, 'tenant', gen_random_uuid()))",
        "SELECT saas_vue_d_ensemble($1)",
        "SELECT saas_fiche_etablissement($1, gen_random_uuid())",
        "SELECT saas_lister_depenses($1, NULL, NULL, NULL, NULL, NULL, NULL, 10, 0)",
        "SELECT saas_resultat($1, DATE '2026-01-01', DATE '2026-12-31')",
        "SELECT saas_enregistrer_parametres($1, 1, 'Nom', NULL, NULL, 30, 15, 60)",
        "SELECT saas_lister_messages($1, NULL, 10, 0)",
        "SELECT saas_reprendre_message($1, gen_random_uuid())",
        "SELECT saas_imprimer($1, 'invoice', gen_random_uuid())",
        "SELECT saas_lister_comptes($1, 10, 0)",
        "SELECT saas_donner_role($1, 'x@example.cd', 'SUPER_ADMIN', '!')",
        "SELECT saas_retirer_role($1, gen_random_uuid(), 'SUPER_ADMIN')",
        "SELECT saas_journal($1, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 10, 0)",
    ] {
        let erreur = sqlx::query_scalar::<_, Value>(sql)
            .bind(directeur)
            .fetch_one(pool)
            .await
            .expect_err(sql);
        let code = erreur
            .as_database_error()
            .and_then(|bd| bd.code())
            .map(|code| code.to_string());
        assert_eq!(code.as_deref(), Some("SA403"), "{sql}");
    }
    let valide: bool = sqlx::query_scalar("SELECT support_acces_valide($1, $2, $3)")
        .bind(Uuid::now_v7())
        .bind(p.admin.user_id)
        .bind(p.banc.tenant)
        .fetch_one(pool)
        .await
        .expect("contrôle");
    assert!(!valide);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_ecole_s_ouvre_au_support_avec_un_role_d_ecole_entiere() {
    let p = Plateforme::nouvelle().await;
    let ecole = p.banc.ecole().await;
    let client = Client {
        id: p.banc.tenant,
        direction: p.banc.compte("DIRECTEUR").await,
    };
    let limite = p.banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let (statut, acces) = p.demander(&client, &p.admin).await;
    assert_eq!(statut, StatusCode::CREATED, "{acces}");
    for decision in ["approve", "refuse", "revoke"] {
        let (statut, corps) = p
            .decider_acces(&limite, &acces, decision, json!("Motif du test"))
            .await;
        assert_eq!(
            (statut, texte(&corps["code"])),
            (StatusCode::FORBIDDEN, "FORBIDDEN"),
            "{decision}"
        );
    }
    let (statut, corps) = p
        .decider_acces(&client.direction, &acces, "approve", json!(null))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn ouvrir_l_ecole_au_support_demande_de_confirmer_son_identite() {
    let p = Plateforme::nouvelle().await;
    let client = Client {
        id: p.banc.tenant,
        direction: p.banc.compte("DIRECTEUR").await,
    };
    let (statut, acces) = p.demander(&client, &p.admin).await;
    assert_eq!(statut, StatusCode::CREATED, "{acces}");
    let decider = |decision: &str| {
        format!(
            "/api/v1/subscriptions/support/{}/{decision}",
            texte(&acces["id"])
        )
    };
    let (statut, corps) = p
        .banc
        .appeler(
            "POST",
            &decider("approve"),
            &client.direction,
            Some(json!({ "note": null })),
        )
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::UNAUTHORIZED, "STEP_UP_REQUIRED")
    );
    assert_eq!(p.audits(&client, "support.access_granted").await, 0);
    let (statut, _) = p.diagnostiquer(&p.admin, &acces).await;
    assert_ne!(statut, StatusCode::OK, "rien ne s'est ouvert");
    // Fermer reste immédiat, avec ou sans confirmation.
    let (statut, corps) = p
        .banc
        .appeler(
            "POST",
            &decider("refuse"),
            &client.direction,
            Some(json!({ "note": "Pas aujourd'hui" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_des_acces_d_une_ecole_s_arrete_aux_cent_derniers_et_le_dit() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let lire = async || {
        let chemin = "/api/v1/subscriptions/support";
        let (statut, corps) = p.banc.appeler("GET", chemin, &client.direction, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    };
    assert_eq!(lire().await, json!({ "items": [], "limit": 100 }));
    sqlx::query(
        "INSERT INTO support_access_grants
             (id, tenant_id, agent_user_id, ticket, reason, duration_minutes, requested_at,
              request_expires_at)
         SELECT gen_random_uuid(), $1, $2, 'TCK-' || n, 'Demande restée sans réponse', 60,
                now() - make_interval(days => 10 + n), now() - make_interval(days => 3 + n)
         FROM generate_series(1, 101) n",
    )
    .bind(client.id)
    .bind(p.admin.user_id)
    .execute(&p.banc.admin)
    .await
    .expect("anciennes demandes");
    let corps = lire().await;
    let acces = corps["items"].as_array().expect("accès");
    assert_eq!((acces.len(), &corps["limit"]), (100, &json!(100)));
    assert_eq!(
        (&acces[0]["ticket"], &acces[99]["ticket"]),
        (&json!("TCK-1"), &json!("TCK-100")),
        "les plus récents d'abord"
    );
}
