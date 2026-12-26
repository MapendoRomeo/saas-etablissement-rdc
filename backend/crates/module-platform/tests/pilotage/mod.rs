//! La plateforme se pilote (FR-SAAS-006 à 008, 010, 012) : tableau de bord, fiche d'une
//! école, dépenses et résultat, messages, réglages.

use axum::http::StatusCode;
use chrono::Days;
use serde_json::{Value, json};
use socle::banc::{Compte, textes_du_pdf};
use uuid::Uuid;

use crate::commun::{Client, Plateforme, aujourdhui, cle, texte, uuid};

const VUE: &str = "/api/v1/platform/overview";
const DEPENSES: &str = "/api/v1/platform/expenses";
const RESULTAT: &str = "/api/v1/platform/reports/result";
const REGLAGES: &str = "/api/v1/platform/settings";
const MESSAGES: &str = "/api/v1/platform/messages";

impl Plateforme {
    async fn lire_ok(&self, chemin: &str, compte: &Compte) -> Value {
        let (statut, corps) = self.banc.appeler("GET", chemin, compte, None).await;
        assert_eq!(statut, StatusCode::OK, "{chemin} : {corps}");
        corps
    }

    async fn ecrire(
        &self,
        chemin: &str,
        compte: &Compte,
        cle: &str,
        corps: Value,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                chemin,
                compte,
                Some(corps),
                &[("idempotency-key", cle)],
            )
            .await
    }

    /// Ce que le journal garde d'une action sur une ressource, où qu'elle soit écrite.
    async fn traces(&self, action: &str, ressource: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM audit_events WHERE action = $1 AND resource_id = $2",
        )
        .bind(action)
        .bind(ressource)
        .fetch_one(&self.banc.admin)
        .await
        .expect("audit")
    }

    /// Avis reçus par le propriétaire de l'école : `titre texte`, dans l'ordre.
    async fn avis(&self, client: &Client, type_code: &str) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT title || ' ' || body FROM notifications
              WHERE tenant_id = $1 AND recipient_user_id = $2 AND notification_type = $3
              ORDER BY created_at, id",
        )
        .bind(client.id)
        .bind(client.direction.user_id)
        .bind(type_code)
        .fetch_all(&self.banc.admin)
        .await
        .expect("avis")
    }
}

fn depense(modifications: Value) -> Value {
    let mut saisie = json!({
        "category": "hosting", "beneficiary": "Hébergeur du test", "amount_minor": 12_050,
        "currency": "USD", "spent_on": aujourdhui(), "reference": "FAC-9",
        "reason": "Serveurs du mois",
    });
    for (cle, valeur) in modifications.as_object().expect("objet") {
        saisie[cle] = valeur.clone();
    }
    saisie
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_tableau_de_bord_ne_rend_que_des_totaux_et_ignore_l_espace_technique() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    p.abonner(&client, &offre, false).await;
    let vue = p.lire_ok(VUE, &p.admin).await;
    let mut champs: Vec<&String> = vue.as_object().expect("objet").keys().collect();
    champs.sort();
    assert_eq!(
        champs,
        [
            "accounts",
            "active_students",
            "due_30_days",
            "incidents",
            "receivables",
            "recent_schools",
            "schools",
            "subscriptions",
        ]
    );
    // Le super-comptable lit les échéances et les impayés (UC-SAS-009) ; une école, rien.
    p.lire_ok(VUE, &p.comptable).await;
    for compte in [&client.direction, &p.banc.directeur] {
        let (statut, _) = p.banc.appeler("GET", VUE, compte, None).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }

    // D'autres tests écrivent dans la même base : les totaux se comparent dans une même
    // photographie, recomptés autrement.
    let mut tx = p.banc.admin.begin().await.expect("transaction");
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .expect("isolation");
    sqlx::query(
        "INSERT INTO tenants (id, code, name, status) VALUES ($1, 'plateforme', 'Espace', 'active')
         ON CONFLICT (code) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await
    .expect("espace technique");
    // Un abandon ancien reste dans la file sans rester un incident.
    let abandons: i64 = sqlx::query_scalar(
        "SELECT (saas_vue_d_ensemble($1) -> 'incidents' ->> 'abandoned_tasks')::bigint",
    )
    .bind(p.admin.user_id)
    .fetch_one(&mut *tx)
    .await
    .expect("abandons");
    for jours in [1, 8] {
        sqlx::query(
            "INSERT INTO outbox_events (id, tenant_id, event_type, payload, status, available_at)
             VALUES ($1, $2, 'notification.created', '{}', 'dead', now() - make_interval(days => $3))",
        )
        .bind(Uuid::now_v7())
        .bind(client.id)
        .bind(jours)
        .execute(&mut *tx)
        .await
        .expect("abandon");
    }
    let vue: Value = sqlx::query_scalar("SELECT saas_vue_d_ensemble($1)")
        .bind(p.admin.user_id)
        .fetch_one(&mut *tx)
        .await
        .expect("vue d'ensemble");
    let attendu: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'ecoles', (SELECT count(*) FROM tenants WHERE code <> 'plateforme'),
            'actives', (SELECT count(*) FROM tenants WHERE code <> 'plateforme' AND status = 'active'),
            'suspendues', (SELECT count(*) FROM tenants WHERE status = 'suspended'),
            'sans', (SELECT count(*) FROM tenants t
                       LEFT JOIN saas_subscriptions a
                         ON a.tenant_id = t.id AND a.status NOT IN ('cancelled', 'expired')
                      WHERE a.id IS NULL AND t.status <> 'archived' AND t.code <> 'plateforme'),
            'eleves', (SELECT count(*) FROM enrollments e
                         JOIN academic_years y ON y.id = e.academic_year_id AND y.status = 'active'
                         JOIN tenants t ON t.id = e.tenant_id AND t.status = 'active'
                        WHERE e.status = 'active'),
            'comptes', (SELECT count(DISTINCT m.user_id) FROM tenant_memberships m
                          JOIN tenants t ON t.id = m.tenant_id AND t.status = 'active'
                           AND t.code <> 'plateforme'
                          JOIN users u ON u.id = m.user_id AND u.status = 'active'
                         WHERE m.status = 'active'),
            'du', (SELECT coalesce(sum(balance_minor), 0) FROM saas_invoices
                    WHERE currency = 'USD' AND status IN ('issued', 'partially_paid')),
            'echeances', (SELECT count(*) FROM saas_subscriptions
                           WHERE status IN ('trial', 'active', 'past_due')
                             AND (now() AT TIME ZONE 'Africa/Kinshasa')::date + 30 >= CASE
                                 WHEN status <> 'past_due' THEN current_period_end
                                 WHEN auto_renew AND cancellation_requested_at IS NULL
                                 THEN grace_until ELSE least(current_period_end, grace_until) END))",
    )
    .fetch_one(&mut *tx)
    .await
    .expect("recompte");
    tx.rollback().await.expect("annulation");
    assert_eq!(vue["schools"]["total"], attendu["ecoles"]);
    assert_eq!(vue["schools"]["active"], attendu["actives"]);
    assert_eq!(vue["schools"]["suspended"], attendu["suspendues"]);
    assert_eq!(vue["subscriptions"]["without"], attendu["sans"]);
    assert_eq!(vue["active_students"], attendu["eleves"]);
    assert_eq!(vue["accounts"]["active"], attendu["comptes"]);
    assert_eq!(vue["due_30_days"]["total"], attendu["echeances"]);
    let dollars = vue["receivables"]
        .as_array()
        .expect("impayés")
        .iter()
        .find(|ligne| ligne["currency"] == "USD")
        .expect("dollars");
    assert_eq!(dollars["outstanding_minor"], attendu["du"]);
    assert!(
        vue["due_30_days"]["items"]
            .as_array()
            .expect("échéances")
            .len()
            <= 8
    );
    assert!(
        vue["recent_schools"]
            .as_array()
            .expect("récentes")
            .iter()
            .all(|ecole| ecole["name"] != "Espace")
    );
    assert_eq!(vue["incidents"]["abandoned_tasks"], abandons + 1);
}

/// En retard de paiement, l'école perd son accès à la fin du délai de grâce, même si sa
/// période court encore des mois : c'est la première échéance à lire.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_impaye_echoit_a_la_fin_de_son_delai_de_grace() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({ "billing_interval": "yearly" })).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    p.vieillir(
        "UPDATE saas_invoices SET issue_date = issue_date - 60, due_date = due_date - 60
          WHERE subscription_id = $1",
        uuid(&abonnement["id"]),
    )
    .await;
    p.traiter_echeances().await;
    let lu = p.lire(&abonnement).await;
    assert_eq!(lu["status"], "past_due");
    assert!(
        texte(&lu["grace_until"]) < texte(&lu["current_period_end"]),
        "la période court encore"
    );

    // Reculée pour passer devant les échéances des autres tests, puis annulée.
    let mut tx = p.banc.admin.begin().await.expect("transaction");
    sqlx::query("UPDATE saas_subscriptions SET grace_until = DATE '1990-01-01' WHERE id = $1")
        .bind(uuid(&abonnement["id"]))
        .execute(&mut *tx)
        .await
        .expect("délai de grâce");
    let premiere: Value =
        sqlx::query_scalar("SELECT saas_vue_d_ensemble($1) #> '{due_30_days,items,0}'")
            .bind(p.admin.user_id)
            .fetch_one(&mut *tx)
            .await
            .expect("vue d'ensemble");
    tx.rollback().await.expect("annulation");
    assert_eq!(premiere["tenant"]["id"], json!(client.id), "{premiere}");
    assert_eq!(premiere["due_on"], "1990-01-01");
    assert_eq!(
        premiere["closes"], true,
        "l'accès se ferme, il ne se renouvelle pas"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_fiche_d_une_ecole_dit_qui_a_change_son_etat_et_pourquoi() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    p.abonner(&client, &offre, false).await;
    let fiche = format!("/api/v1/platform/tenants/{}", client.id);
    for (transition, motif) in [
        ("suspend", "Contrôle des documents."),
        ("reactivate", "Documents reçus"),
    ] {
        let (statut, corps) = p
            .banc
            .appeler(
                "POST",
                &format!("{fiche}/{transition}"),
                &p.admin,
                Some(json!({ "reason": motif })),
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
    }
    let lue = p.lire_ok(&fiche, &p.admin).await;
    assert_eq!(lue["id"], json!(client.id));
    assert_eq!(lue["status"], "active");
    assert_eq!(lue["owners"], json!([client.direction.email]));
    assert_eq!(lue["student_count"], 0);
    assert_eq!(lue["account_count"], 1);
    assert_eq!(lue["subscription"]["plan"]["name"], "Offre du test");
    assert_eq!(lue["invoices"]["total"], 1);
    assert_eq!(lue["invoices"]["items"][0]["balance_minor"], 10_000);
    assert_eq!(lue["application_contact"], Value::Null);
    let suite = lue["history"].as_array().expect("historique");
    assert_eq!(suite[0]["action"], "tenant.reactivated");
    assert_eq!(suite[0]["reason"], "Documents reçus");
    assert_eq!(suite[1]["action"], "tenant.suspended");
    assert_eq!(suite[1]["reason"], "Contrôle des documents.");
    assert_eq!(suite[1]["actor"], json!(p.admin.email));
    assert_eq!(suite[1]["automatic"], false);

    // La direction l'a appris, avec le motif, sans avoir à se connecter.
    let avis = p.avis(&client, "subscription.access_changed").await;
    assert_eq!(avis.len(), 2, "{avis:?}");
    assert!(
        avis[0].contains("suspendu") && avis[0].contains("Motif : Contrôle des documents. Vos")
    );
    assert!(avis[1].contains("rétabli"));

    // Le contact vient aussi de la demande d'inscription, tant qu'elle n'est pas effacée.
    sqlx::query(
        "INSERT INTO school_applications
             (id, reference, tracking_hash, school_name, levels, province, city, address,
              student_estimate, contact_name, contact_role, contact_email, contact_phone,
              status, decided_by, decided_at, tenant_id)
         VALUES ($1, $2, $3, 'École', '{primaire}', 'Kinshasa', 'Kinshasa', 'Avenue du Test 1',
                 100, 'Mme Responsable', 'Directrice', 'responsable@example.cd', '0812345678',
                 'accepted', $4, now(), $5)",
    )
    .bind(Uuid::now_v7())
    .bind(reference())
    .bind(format!("{:0>64}", client.id.simple().to_string()))
    .bind(p.admin.user_id)
    .bind(client.id)
    .execute(&p.banc.admin)
    .await
    .expect("demande acceptée");
    let lue = p.lire_ok(&fiche, &p.admin).await;
    assert_eq!(lue["application_contact"]["phone"], "0812345678");

    for compte in [&p.comptable, &p.banc.directeur] {
        let (statut, _) = p.banc.appeler("GET", &fiche, compte, None).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    let inconnue = format!("/api/v1/platform/tenants/{}", Uuid::now_v7());
    let (statut, _) = p.banc.appeler("GET", &inconnue, &p.admin, None).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
}

/// `K7QM-2XRT`, sans les signes que la contrainte refuse.
fn reference() -> String {
    let lettres: Vec<char> = Uuid::new_v4()
        .simple()
        .to_string()
        .bytes()
        .map(|octet| char::from(b"ABCDEFGHJKMNPQRSTUVWXYZ23456789"[usize::from(octet) % 31]))
        .collect();
    let groupe = |debut: usize| lettres[debut..debut + 4].iter().collect::<String>();
    format!("{}-{}", groupe(0), groupe(4))
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_echeance_qui_ferme_l_ecole_la_previent_et_se_lit_sur_sa_fiche() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    let essai = p.abonner(&client, &offre, true).await;
    p.vieillir(
        "UPDATE saas_subscriptions SET trial_end = trial_end - 25,
                current_period_start = current_period_start - 25,
                current_period_end = current_period_end - 25 WHERE id = $1",
        uuid(&essai["id"]),
    )
    .await;
    p.traiter_echeances().await;
    let rappels = p.avis(&client, "subscription.changed").await;
    assert_eq!(rappels.len(), 1, "{rappels:?}");
    assert!(
        rappels[0].contains("L'essai se termine le") && rappels[0].contains("se fermera"),
        "le rappel dit que l'accès se ferme : {rappels:?}"
    );

    p.vieillir(
        "UPDATE saas_subscriptions SET trial_end = trial_end - 25,
                current_period_start = current_period_start - 25,
                current_period_end = current_period_end - 25 WHERE id = $1",
        uuid(&essai["id"]),
    )
    .await;
    p.traiter_echeances().await;
    assert_eq!(p.statut_etablissement(&client).await, "suspended");
    let avis = p.avis(&client, "subscription.access_changed").await;
    assert_eq!(avis.len(), 1, "{avis:?}");
    assert!(avis[0].contains("L'essai est terminé") && avis[0].contains("données sont conservées"));
    let fiche = p
        .lire_ok(&format!("/api/v1/platform/tenants/{}", client.id), &p.admin)
        .await;
    assert_eq!(fiche["history"][0]["action"], "tenant.suspended");
    assert_eq!(fiche["history"][0]["cause"], "expired");
    assert_eq!(fiche["history"][0]["automatic"], true);

    // Un nouvel abonnement rouvre l'accès : l'école en est prévenue une seule fois.
    p.abonner(&client, &offre, false).await;
    assert_eq!(p.statut_etablissement(&client).await, "active");
    let avis = p.avis(&client, "subscription.access_changed").await;
    assert_eq!(avis.len(), 2, "{avis:?}");
    assert!(avis[1].contains("rétabli"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_depense_ne_s_efface_pas_elle_s_annule_par_une_ecriture_inverse() {
    let p = Plateforme::nouvelle().await;
    let unique = cle();
    let saisie = depense(json!({ "beneficiary": "  Société du câble  " }));
    let (premier, second) = tokio::join!(
        p.ecrire(DEPENSES, &p.comptable, &unique, saisie.clone()),
        p.ecrire(DEPENSES, &p.comptable, &unique, saisie.clone()),
    );
    assert_eq!(premier.0, StatusCode::CREATED, "{}", premier.1);
    assert_eq!(
        premier.1, second.1,
        "un double clic n'enregistre qu'une dépense"
    );
    let depense_lue = premier.1;
    let id = uuid(&depense_lue["id"]);
    assert!(texte(&depense_lue["number"]).starts_with("DS-"));
    assert_eq!(depense_lue["beneficiary"], "Société du câble");
    assert_eq!(depense_lue["recorded_by"], json!(p.comptable.email));
    assert_eq!(p.traces("saas_expense.recorded", id).await, 1);
    let (statut, corps) = p
        .ecrire(
            DEPENSES,
            &p.comptable,
            &unique,
            depense(json!({ "amount_minor": 1 })),
        )
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "IDEMPOTENCY_KEY_REUSED")
    );

    let annuler = format!("{DEPENSES}/{id}/reverse");
    let motif = json!({ "reason": "Saisie en double" });
    let annulation = cle();
    let (statut, corps) = p
        .ecrire(&annuler, &p.comptable, &annulation, motif.clone())
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["reversal"]["amount_minor"], -12_050);
    assert_eq!(corps["reversal"]["reverses"]["id"], json!(id));
    assert_eq!(
        corps["expense"]["reversed_by"]["reason"],
        "Saisie en double"
    );
    assert_eq!(p.traces("saas_expense.reversed", id).await, 1);
    let (_, rejouee) = p
        .ecrire(&annuler, &p.comptable, &annulation, motif.clone())
        .await;
    assert_eq!(rejouee, corps, "rejouer ne crée pas de seconde écriture");
    assert_eq!(p.traces("saas_expense.reversed", id).await, 1);
    let (statut, corps) = p
        .ecrire(&annuler, &p.comptable, &cle(), motif.clone())
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "EXPENSE_ALREADY_REVERSED")
    );
    let inverse = format!("{DEPENSES}/{}/reverse", texte(&rejouee["reversal"]["id"]));
    let (statut, corps) = p.ecrire(&inverse, &p.comptable, &cle(), motif).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "EXPENSE_IS_REVERSAL")
    );
    for interdit in [
        "DELETE FROM saas_expenses WHERE id = $1",
        "UPDATE saas_expenses SET amount_minor = 1 WHERE id = $1",
    ] {
        assert!(
            sqlx::query(interdit)
                .bind(id)
                .execute(&p.banc.admin)
                .await
                .is_err(),
            "{interdit}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_depenses_se_filtrent_se_trient_et_restent_au_super_comptable() {
    let p = Plateforme::nouvelle().await;
    let mot = Uuid::new_v4().simple().to_string();
    for (nom, montant, jour) in [("Bêta", 300, 2), ("Alpha", 100, 1), ("Gamma", 200, 3)] {
        let (statut, corps) = p
            .ecrire(
                DEPENSES,
                &p.comptable,
                &cle(),
                depense(json!({
                    "beneficiary": format!("{nom} {mot}"), "amount_minor": montant,
                    "spent_on": aujourdhui() - Days::new(jour),
                    "category": if nom == "Gamma" { "taxes" } else { "travel" },
                })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
    }
    let noms = async |suite: &str| -> Vec<String> {
        let corps = p
            .lire_ok(&format!("{DEPENSES}?q={mot}{suite}"), &p.comptable)
            .await;
        corps["items"]
            .as_array()
            .expect("dépenses")
            .iter()
            .map(|ligne| texte(&ligne["beneficiary"]).replace(&format!(" {mot}"), ""))
            .collect()
    };
    assert_eq!(
        noms("").await,
        ["Alpha", "Bêta", "Gamma"],
        "la plus récente"
    );
    assert_eq!(noms("&sort=spent_on").await, ["Gamma", "Bêta", "Alpha"]);
    assert_eq!(noms("&sort=-beneficiary").await, ["Gamma", "Bêta", "Alpha"]);
    assert_eq!(noms("&sort=amount").await, ["Alpha", "Gamma", "Bêta"]);
    assert_eq!(noms("&category=taxes").await, ["Gamma"]);
    let hier = aujourdhui() - Days::new(1);
    assert_eq!(noms(&format!("&from={hier}")).await, ["Alpha"]);
    assert_eq!(noms("&page_size=2&page=2").await, ["Gamma"]);
    assert!(noms("&page=9").await.is_empty());
    for suite in ["?sort=inconnu", "?category=inconnue", "?currency=EUR"] {
        let (statut, _) = p
            .banc
            .appeler("GET", &format!("{DEPENSES}{suite}"), &p.comptable, None)
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{suite}");
    }
    let (statut, corps) = p
        .ecrire(
            DEPENSES,
            &p.comptable,
            &cle(),
            json!({ "category": "x", "beneficiary": "", "amount_minor": 0, "currency": "EUR",
                    "spent_on": aujourdhui(), "reason": "non" }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["details"].as_array().expect("détails").len(), 5);
    let demain = depense(json!({ "spent_on": aujourdhui() + Days::new(2) }));
    let (statut, corps) = p.ecrire(DEPENSES, &p.comptable, &cle(), demain).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::UNPROCESSABLE_ENTITY, "EXPENSE_DATE_INVALID")
    );
    for compte in [&p.admin, &p.banc.directeur] {
        for chemin in [DEPENSES, RESULTAT, "/api/v1/platform/reports/result/csv"] {
            let (statut, _) = p.banc.appeler("GET", chemin, compte, None).await;
            assert_eq!(statut, StatusCode::FORBIDDEN, "{chemin}");
        }
        let (statut, _) = p.ecrire(DEPENSES, compte, &cle(), depense(json!({}))).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_resultat_suit_les_mois_les_devises_et_les_contre_ecritures() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    p.abonner(&client, &offre, false).await;
    let facture = p.factures(&client).await.remove(0);
    let (statut, regle) = p
        .encaisser(
            &facture,
            &cle(),
            json!({ "amount_minor": 6_000, "currency": "USD", "method": "cash",
                    "reference": null, "paid_on": aujourdhui() }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{regle}");
    let (statut, avoir) = p
        .ecrire(
            &format!(
                "/api/v1/platform/invoices/{}/credit-notes",
                texte(&facture["id"])
            ),
            &p.comptable,
            &cle(),
            json!({ "amount_minor": 1_500, "reason": "Geste commercial" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{avoir}");
    // Un trimestre qu'aucun autre test n'utilise : ses totaux sont exacts.
    p.vieillir(
        "UPDATE saas_invoices SET issue_date = DATE '1987-02-10', due_date = DATE '1987-02-20'
          WHERE id = $1",
        uuid(&facture["id"]),
    )
    .await;
    p.vieillir(
        "UPDATE saas_payments SET paid_on = DATE '1987-03-05' WHERE id = $1",
        uuid(&regle["payment"]["id"]),
    )
    .await;
    p.vieillir(
        "UPDATE saas_credit_notes SET created_at = TIMESTAMPTZ '1987-02-28 23:30+01' WHERE id = $1",
        uuid(&avoir["credit_note"]["id"]),
    )
    .await;
    for (montant, devise, categorie, jour) in [
        (2_000, "USD", "hosting", "1987-02-15"),
        (5_500, "USD", "staff", "1987-03-31"),
        (90_000, "CDF", "travel", "1987-03-01"),
    ] {
        let (statut, corps) = p
            .ecrire(
                DEPENSES,
                &p.comptable,
                &cle(),
                depense(json!({ "amount_minor": montant, "currency": devise,
                                "category": categorie, "spent_on": jour })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
    }
    let periode = "from=1987-02&to=1987-04";
    let lu = p
        .lire_ok(&format!("{RESULTAT}?{periode}"), &p.comptable)
        .await;
    assert_eq!(
        (&lu["from"], &lu["to"]),
        (&json!("1987-02-01"), &json!("1987-04-30"))
    );
    let dollars = &lu["currencies"][0];
    assert_eq!(dollars["currency"], "USD");
    assert_eq!(dollars["invoiced_minor"], 8_500, "facture moins avoir");
    assert_eq!(dollars["collected_minor"], 6_000);
    assert_eq!(dollars["spent_minor"], 7_500);
    assert_eq!(dollars["result_minor"], -1_500);
    assert_eq!(
        dollars["months"],
        json!([
            { "month": "1987-02", "invoiced_minor": 8_500, "collected_minor": 0,
              "spent_minor": 2_000, "result_minor": -2_000 },
            { "month": "1987-03", "invoiced_minor": 0, "collected_minor": 6_000,
              "spent_minor": 5_500, "result_minor": 500 },
            { "month": "1987-04", "invoiced_minor": 0, "collected_minor": 0,
              "spent_minor": 0, "result_minor": 0 },
        ])
    );
    assert_eq!(
        dollars["spent_by_category"],
        json!([{ "category": "staff", "amount_minor": 5_500 },
               { "category": "hosting", "amount_minor": 2_000 }])
    );
    assert_eq!(lu["currencies"][1]["currency"], "CDF");
    assert_eq!(lu["currencies"][1]["result_minor"], -90_000);

    let (statut, entetes, octets) = p
        .banc
        .appeler_brut(
            "GET",
            &format!("{RESULTAT}/csv?{periode}"),
            Some(&p.comptable),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert!(
        entetes["content-disposition"]
            .to_str()
            .expect("nom")
            .contains("resultat-1987-02-1987-04.csv")
    );
    let csv = String::from_utf8(octets).expect("UTF-8");
    assert!(
        csv.contains("03/1987;USD;0,00;60,00;55,00;5,00\r\n"),
        "{csv}"
    );
    assert!(csv.contains("03/1987;CDF;0;0;90000;-90000\r\n"), "{csv}");
    let (statut, _, pdf) = p
        .banc
        .appeler_brut(
            "GET",
            &format!("{RESULTAT}/pdf?{periode}"),
            Some(&p.comptable),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let textes = textes_du_pdf(&pdf).join("\n");
    for attendu in [
        "RÉSULTAT",
        "Du 01/02/1987 au 30/04/1987",
        "Hébergement",
        "02/1987",
    ] {
        assert!(textes.contains(attendu), "{attendu} : {textes}");
    }
    let exports: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = $1 AND actor_user_id = $2",
    )
    .bind("saas_report.exported")
    .bind(p.comptable.user_id)
    .fetch_one(&p.banc.admin)
    .await
    .expect("audit");
    assert_eq!(exports, 2);
    for invalide in [
        "from=1987-13",
        "from=1987-05&to=1987-02",
        "from=1980-01&to=1987-01",
    ] {
        let (statut, _) = p
            .banc
            .appeler("GET", &format!("{RESULTAT}?{invalide}"), &p.comptable, None)
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{invalide}");
    }
}

/// Un seul test touche aux réglages : ils sont communs à toute la base.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_reglage_a_un_effet_et_deux_personnes_ne_s_ecrasent_pas() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let avant = p.lire_ok(REGLAGES, &p.admin).await;
    let saisie = json!({
        "publisher_name": "Éditeur du test", "publisher_details": "Avenue du Commerce 12\nKinshasa",
        "support_email": "Aide@Example.cd", "default_trial_days": 21, "default_grace_days": 9,
        // Plus haut que toute durée demandée par les autres tests.
        "support_max_minutes": 470, "version": avant["version"],
    });
    // Le compte où payer se change ici : une session laissée ouverte ne suffit pas.
    let (statut, corps) = p
        .banc
        .appeler("PUT", REGLAGES, &p.admin, Some(saisie.clone()))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::UNAUTHORIZED, "STEP_UP_REQUIRED")
    );
    assert_eq!(
        p.lire_ok(REGLAGES, &p.admin).await,
        avant,
        "rien n'a changé"
    );
    let ecrire = async |compte: &Compte, saisie: Value| {
        let jeton = p.banc.confirmation(compte);
        p.banc
            .appeler_avec(
                "PUT",
                REGLAGES,
                compte,
                Some(saisie),
                &[("x-step-up-token", &jeton)],
            )
            .await
    };
    let (statut, apres) = ecrire(&p.admin, saisie.clone()).await;
    assert_eq!(statut, StatusCode::OK, "{apres}");
    assert_eq!(apres["support_email"], "aide@example.cd");
    let (statut, corps) = ecrire(&p.admin, saisie.clone()).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
        "la seconde personne ne recouvre pas la première"
    );

    // Les délais se proposent à la création d'une offre.
    let offres = p.lire_ok("/api/v1/platform/plans", &p.admin).await;
    assert_eq!(
        offres["defaults"],
        json!({ "trial_days": 21, "grace_days": 9 })
    );
    // L'école sait où écrire, à l'écran et dans l'avis de fermeture.
    let abonnement = p
        .lire_ok("/api/v1/subscriptions/current", &client.direction)
        .await;
    assert_eq!(abonnement["support_email"], "aide@example.cd");
    let (statut, _) = p
        .banc
        .appeler(
            "POST",
            &format!("/api/v1/platform/tenants/{}/suspend", client.id),
            &p.admin,
            Some(json!({ "reason": "Test des réglages" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let avis = p.avis(&client, "subscription.access_changed").await;
    assert!(avis[0].ends_with("écrivez à aide@example.cd."), "{avis:?}");
    // Un accès de support plus long que le réglage ne se demande pas.
    let support = "/api/v1/platform/support";
    let autre = p.client().await;
    let demande = json!({
        "tenant_id": autre.id, "ticket": "TCK-1", "reason": "Vérifier la durée admise",
        "duration_minutes": 480,
    });
    let (statut, corps) = p
        .banc
        .appeler("POST", support, &p.admin, Some(demande))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
    assert!(
        corps["details"][0]
            .as_str()
            .expect("détail")
            .contains("470")
    );
    let liste = p.lire_ok(support, &p.admin).await;
    assert_eq!(liste["max_duration_minutes"], 470);
    // L'identité s'imprime sur les factures.
    let offre = p.offre(json!({})).await;
    p.abonner(&autre, &offre, false).await;
    let facture = p.factures(&autre).await.remove(0);
    let (_, _, pdf) = p
        .banc
        .appeler_brut(
            "GET",
            &format!(
                "/api/v1/subscriptions/invoices/{}/pdf",
                texte(&facture["id"])
            ),
            Some(&autre.direction),
            None,
            &[],
        )
        .await;
    let textes = textes_du_pdf(&pdf).join("\n");
    for attendu in [
        "Éditeur du test",
        "Avenue du Commerce 12",
        "aide@example.cd",
    ] {
        assert!(textes.contains(attendu), "{attendu} : {textes}");
    }

    let trace: (Value, Value) = sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
          WHERE action = $1 AND actor_user_id = $2",
    )
    .bind("saas_settings.updated")
    .bind(p.admin.user_id)
    .fetch_one(&p.banc.admin)
    .await
    .expect("audit");
    assert_eq!(trace.0["default_trial_days"], avant["default_trial_days"]);
    assert_eq!(trace.1["default_trial_days"], 21);

    let mut invalide = saisie;
    invalide["publisher_name"] = "".into();
    invalide["support_email"] = "sans-arobase".into();
    invalide["default_trial_days"] = 400.into();
    invalide["default_grace_days"] = (-1).into();
    invalide["support_max_minutes"] = 5.into();
    let (statut, corps) = ecrire(&p.admin, invalide).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["details"].as_array().expect("détails").len(), 5);
    for compte in [&p.comptable, &client.direction] {
        let (statut, _) = p.banc.appeler("GET", REGLAGES, compte, None).await;
        assert!(
            [StatusCode::FORBIDDEN, StatusCode::UNAUTHORIZED].contains(&statut),
            "{statut}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_message_d_incident_atteint_les_ecoles_choisies_une_seule_fois() {
    let p = Plateforme::nouvelle().await;
    let (premiere, seconde, temoin) = (p.client().await, p.client().await, p.client().await);
    // Une école suspendue reçoit aussi le message : il part par e-mail.
    let (statut, _) = p
        .banc
        .appeler(
            "POST",
            &format!("/api/v1/platform/tenants/{}/suspend", seconde.id),
            &p.admin,
            Some(json!({ "reason": "École fermée du test" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let saisie = json!({
        "title": "Interruption ce soir", "body": "Le service s'arrête de 20 h à 21 h.",
        "tenant_ids": [premiere.id, seconde.id],
    });
    let unique = cle();
    let (statut, envoye) = p.ecrire(MESSAGES, &p.admin, &unique, saisie.clone()).await;
    assert_eq!(statut, StatusCode::CREATED, "{envoye}");
    assert_eq!(envoye["school_count"], 2);
    assert_eq!(envoye["recipient_count"], 2);
    assert_eq!(envoye["pending_count"], 0);
    assert_eq!(envoye["to_all"], false);
    assert_eq!(envoye["sent_by"], json!(p.admin.email));
    let (statut, rejoue) = p.ecrire(MESSAGES, &p.admin, &unique, saisie.clone()).await;
    assert_eq!((statut, &rejoue), (StatusCode::CREATED, &envoye));
    for ecole in [&premiere, &seconde] {
        assert_eq!(
            p.avis(ecole, "platform.message").await,
            ["Interruption ce soir Le service s'arrête de 20 h à 21 h."]
        );
        assert_eq!(p.audits(ecole, "saas_message.sent").await, 1);
    }
    assert!(p.avis(&temoin, "platform.message").await.is_empty());

    // Un envoi coupé en route se termine : seule l'école qui manquait le reçoit.
    sqlx::query(
        "UPDATE saas_message_schools SET recipients = NULL WHERE message_id = $1 AND tenant_id = $2",
    )
    .bind(uuid(&envoye["id"]))
    .bind(premiere.id)
    .execute(&p.banc.admin)
    .await
    .expect("envoi interrompu");
    let reprendre = format!("{MESSAGES}/{}/resume", texte(&envoye["id"]));
    for _ in 0..2 {
        let (statut, repris) = p.ecrire(&reprendre, &p.admin, &cle(), json!({})).await;
        assert_eq!((statut, &repris), (StatusCode::OK, &envoye));
    }
    assert_eq!(p.avis(&premiere, "platform.message").await.len(), 2);
    assert_eq!(p.avis(&seconde, "platform.message").await.len(), 1);
    let (statut, _) = p.ecrire(&reprendre, &p.comptable, &cle(), json!({})).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    // Un autre texte, ou d'autres écoles, avec la même clé : rien ne part, et rien ne dit que
    // l'école ajoutée a été prévenue.
    for (champ, valeur) in [
        ("body", json!("Un autre texte.")),
        ("tenant_ids", json!([premiere.id, temoin.id])),
    ] {
        let mut autre = saisie.clone();
        autre[champ] = valeur;
        let (statut, corps) = p.ecrire(MESSAGES, &p.admin, &unique, autre).await;
        assert_eq!(
            (statut, texte(&corps["code"])),
            (StatusCode::CONFLICT, "IDEMPOTENCY_KEY_REUSED"),
            "{champ}"
        );
    }
    let mut melange = saisie.clone();
    melange["tenant_ids"] = json!([seconde.id, premiere.id, seconde.id]);
    let (statut, rejoue) = p.ecrire(MESSAGES, &p.admin, &unique, melange).await;
    assert_eq!(
        (statut, &rejoue),
        (StatusCode::CREATED, &envoye),
        "les mêmes écoles"
    );
    let liste = p.lire_ok(MESSAGES, &p.admin).await;
    assert!(
        liste["items"]
            .as_array()
            .expect("messages")
            .iter()
            .any(|message| message["id"] == envoye["id"])
    );

    // « Toutes » : les écoles ouvertes ou suspendues, ni archivée, ni en configuration, ni
    // l'espace technique. Préparé puis annulé : d'autres tests partagent la base.
    sqlx::query("UPDATE tenants SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(temoin.id)
        .execute(&p.banc.admin)
        .await
        .expect("archivage");
    let mut tx = p.banc.admin.begin().await.expect("transaction");
    let prepare: Value =
        sqlx::query_scalar("SELECT saas_preparer_message($1, 'À toutes', 'Un message', NULL, $2)")
            .bind(p.admin.user_id)
            .bind(cle())
            .fetch_one(&mut *tx)
            .await
            .expect("préparation");
    let espace: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tenants t
          WHERE $1::jsonb ? t.id::text
            AND (t.code = 'plateforme' OR t.status IN ('archived', 'configuration'))",
    )
    .bind(&prepare["pending"])
    .fetch_one(&mut *tx)
    .await
    .expect("écoles visées");
    tx.rollback().await.expect("annulation");
    let visees = prepare["pending"].as_array().expect("écoles");
    assert!(visees.contains(&json!(premiere.id)) && visees.contains(&json!(seconde.id)));
    assert_eq!(espace, 0);

    for (ids, code) in [
        (json!([temoin.id]), "NO_SCHOOL_TO_NOTIFY"),
        (json!([premiere.id, temoin.id]), "SCHOOL_NOT_REACHABLE"),
        (json!([]), "VALIDATION_ERROR"),
    ] {
        let mut refusee = saisie.clone();
        refusee["tenant_ids"] = ids;
        let (statut, corps) = p.ecrire(MESSAGES, &p.admin, &cle(), refusee).await;
        assert_eq!(
            (statut, texte(&corps["code"])),
            (StatusCode::UNPROCESSABLE_ENTITY, code)
        );
    }
    for compte in [&p.comptable, &premiere.direction] {
        let (statut, _) = p.ecrire(MESSAGES, compte, &cle(), saisie.clone()).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_abonnements_et_les_factures_se_trient_par_leurs_colonnes() {
    let p = Plateforme::nouvelle().await;
    let mot = Uuid::new_v4().simple().to_string();
    let offre = p.offre(json!({})).await;
    let chere = p.offre(json!({ "price_minor": 90_000 })).await;
    for (nom, offre) in [("Zèbre", &offre), ("Abeille", &chere)] {
        let client = p.client().await;
        sqlx::query("UPDATE tenants SET name = $2 WHERE id = $1")
            .bind(client.id)
            .bind(format!("{nom} {mot}"))
            .execute(&p.banc.admin)
            .await
            .expect("nom");
        p.abonner(&client, offre, false).await;
    }
    let noms = async |chemin: &str, compte: &Compte| -> Vec<String> {
        let corps = p.lire_ok(chemin, compte).await;
        assert_eq!(corps["total"], 2);
        corps["items"]
            .as_array()
            .expect("lignes")
            .iter()
            .map(|ligne| texte(&ligne["tenant"]["name"]).replace(&format!(" {mot}"), ""))
            .collect()
    };
    for (liste, tri, compte, attendu) in [
        ("subscriptions", "tenant", &p.admin, ["Abeille", "Zèbre"]),
        ("subscriptions", "-tenant", &p.admin, ["Zèbre", "Abeille"]),
        ("invoices", "tenant", &p.comptable, ["Abeille", "Zèbre"]),
        ("invoices", "amount", &p.comptable, ["Zèbre", "Abeille"]),
        ("invoices", "-balance", &p.comptable, ["Abeille", "Zèbre"]),
        ("invoices", "number", &p.comptable, ["Zèbre", "Abeille"]),
        ("invoices", "-number", &p.comptable, ["Abeille", "Zèbre"]),
    ] {
        let chemin = format!("/api/v1/platform/{liste}?q={mot}&sort={tri}");
        assert_eq!(noms(&chemin, compte).await, attendu, "{chemin}");
    }
    // Le super-administrateur lit la facturation ; il ne l'écrit pas.
    let factures = format!("/api/v1/platform/invoices?q={mot}");
    let lues = p.lire_ok(&factures, &p.admin).await;
    assert!(lues["collected"].is_array());
    let facture = &lues["items"][0];
    let (statut, _) = p
        .ecrire(
            &format!(
                "/api/v1/platform/invoices/{}/payments",
                texte(&facture["id"])
            ),
            &p.admin,
            &cle(),
            json!({ "amount_minor": 100, "currency": "USD", "method": "cash",
                    "reference": null, "paid_on": aujourdhui() }),
        )
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    for liste in ["subscriptions", "invoices"] {
        let (statut, _) = p
            .banc
            .appeler(
                "GET",
                &format!("/api/v1/platform/{liste}?sort=inconnu"),
                &p.admin,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    }
}
