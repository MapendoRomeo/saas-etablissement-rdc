//! Exports préparés en arrière-plan (US-17-04). Le stockage est la doublure
//! locale des documents : elle vérifie la signature de chaque requête.

#[allow(dead_code)]
#[path = "../../module-document/tests/api/faux_services.rs"]
mod faux_services;

use std::sync::Arc;

use axum::http::StatusCode;
use faux_services::FauxS3;
use module_document::analyse::{Demande, Issue};
use module_document::stockage::Stockage;
use module_reporting::arriere_plan::{
    EVENEMENT_EXPORT, Fichiers, abandonner, effacer_echus, traiter,
};
use module_reporting::routes_avec;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use socle::banc::{Banc, Compte, Ecole, feuilles_du_classeur};
use tenant_db::storage::StorageConfig;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

const BASE: &str = "/api/v1/reports";

struct Atelier {
    banc: Banc,
    ecole: Ecole,
    s3: FauxS3,
    fichiers: Fichiers,
}

/// Exécute une préparation ; `$1` est l'établissement, `$2`… les références.
async fn sql(banc: &Banc, requete: &'static str, references: &[Uuid]) {
    let mut preparee = sqlx::query(requete).bind(banc.tenant);
    for reference in references {
        preparee = preparee.bind(*reference);
    }
    preparee
        .execute(&banc.admin)
        .await
        .unwrap_or_else(|err| panic!("préparation : {err}\n{requete}"));
}

fn stockage(config: StorageConfig) -> Fichiers {
    Some(Arc::new(Stockage::nouveau(config).expect("client")))
}

/// Stockage configuré, mais que personne ne sert.
fn stockage_en_panne() -> Fichiers {
    stockage(
        StorageConfig::nouveau(
            "http://127.0.0.1:1",
            "us-east-1",
            "documents-test",
            "acces-de-test",
            "secret-de-test-non-reel",
        )
        .expect("configuration"),
    )
}

/// Lit l'adresse signée comme le ferait un navigateur, sans session.
async fn suivre(url: &str) -> (String, Vec<u8>) {
    let (hote, chemin) = url
        .strip_prefix("http://")
        .and_then(|reste| reste.split_once('/'))
        .expect("URL");
    let mut flux = tokio::net::TcpStream::connect(hote)
        .await
        .expect("connexion");
    let requete = format!("GET /{chemin} HTTP/1.1\r\nHost: {hote}\r\nConnection: close\r\n\r\n");
    flux.write_all(requete.as_bytes()).await.expect("envoi");
    let mut reponse = Vec::new();
    flux.read_to_end(&mut reponse).await.expect("réponse");
    let fin = reponse
        .windows(4)
        .position(|fenetre| fenetre == b"\r\n\r\n")
        .expect("en-têtes");
    let corps = reponse.split_off(fin + 4);
    (String::from_utf8(reponse).expect("en-têtes"), corps)
}

impl Atelier {
    async fn nouveau() -> Self {
        let s3 = FauxS3::demarrer().await;
        let fichiers = stockage(s3.config.clone());
        let banc = Banc::nouveau(routes_avec(fichiers.clone())).await;
        let ecole = banc.ecole().await;
        Self {
            banc,
            ecole,
            s3,
            fichiers,
        }
    }

    /// `nombre` paiements d'un dollar par jour, pendant cinq jours.
    async fn encaisser(&self, nombre: i32) {
        let especes = Uuid::now_v7();
        sql(
            &self.banc,
            "INSERT INTO payment_methods (tenant_id, id, code, name, kind)
             VALUES ($1, $2, 'ESP', 'Espèces', 'cash')",
            &[especes],
        )
        .await;
        sqlx::query(
            "INSERT INTO payments (tenant_id, id, academic_year_id, number, student_id, payer_name,
                                   amount_minor, currency, payment_method_id, base_currency,
                                   base_amount_minor, cashier_user_id, paid_at)
             SELECT $1, gen_random_uuid(), $2, 'LOT-' || j || '-' || n, $3, 'Lot', 100, 'USD', $4,
                    'USD', 100, $5,
                    (DATE '2026-09-10' + j + time '10:00') AT TIME ZONE 'Africa/Kinshasa'
             FROM generate_series(0, 4) j, generate_series(1, $6) n",
        )
        .bind(self.banc.tenant)
        .bind(self.ecole.annee)
        .bind(self.ecole.eleves_a[0].id)
        .bind(especes)
        .bind(self.banc.directeur.user_id)
        .bind(nombre)
        .execute(&self.banc.admin)
        .await
        .expect("paiements");
    }

    async fn demander_avec(
        &self,
        compte: &Compte,
        rapport: &str,
        corps: Value,
        cle: &str,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                &format!("{BASE}/{rapport}/exports"),
                compte,
                Some(corps),
                &[
                    ("Idempotency-Key", cle),
                    ("X-Step-Up-Token", &self.banc.confirmation(compte)),
                ],
            )
            .await
    }

    /// Demande acceptée ; renvoie son identifiant.
    async fn demander(&self, compte: &Compte, rapport: &str, corps: Value) -> Uuid {
        let cle = Uuid::now_v7().to_string();
        let (statut, corps) = self.demander_avec(compte, rapport, corps, &cle).await;
        assert_eq!(statut, StatusCode::ACCEPTED, "{corps}");
        assert_eq!(corps["status"], "queued");
        corps["id"].as_str().expect("id").parse().expect("UUID")
    }

    /// Joue l'événement de la demande comme le worker.
    async fn preparer_avec(&self, id: Uuid, fichiers: &Fichiers) -> Result<Issue, String> {
        let payload = json!({ "export_id": id });
        let demande = Demande {
            event_id: Uuid::now_v7(),
            event_type: EVENEMENT_EXPORT,
            tenant_id: self.banc.tenant,
            payload: &payload,
        };
        traiter(&self.banc.etat, fichiers, &demande).await
    }

    async fn preparer(&self, id: Uuid) {
        assert_eq!(
            self.preparer_avec(id, &self.fichiers).await,
            Ok(Issue::Termine)
        );
    }

    async fn suivi(&self, compte: &Compte, id: Uuid) -> Value {
        let (statut, corps) = self
            .banc
            .appeler("GET", &format!("{BASE}/exports"), compte, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps["items"]
            .as_array()
            .expect("exports")
            .iter()
            .find(|export| export["id"] == json!(id))
            .cloned()
            .unwrap_or(Value::Null)
    }

    async fn telecharger(&self, compte: &Compte, id: Uuid) -> (StatusCode, Value) {
        self.banc
            .appeler(
                "GET",
                &format!("{BASE}/exports/{id}/download"),
                compte,
                None,
            )
            .await
    }

    async fn refus(&self, compte: &Compte, id: Uuid) -> String {
        let (statut, corps) = self.telecharger(compte, id).await;
        format!(
            "{} {}",
            statut.as_u16(),
            corps["code"].as_str().unwrap_or_default()
        )
    }

    /// État, échec et nombre d'essais en base.
    async fn travail(&self, id: Uuid) -> (String, Option<String>, i32) {
        sqlx::query_as("SELECT status, error, attempts FROM export_jobs WHERE id = $1")
            .bind(id)
            .fetch_one(&self.banc.admin)
            .await
            .expect("travail")
    }

    /// Contenu du seul fichier rangé.
    fn fichier(&self) -> String {
        let cles = self.s3.cles();
        assert_eq!(cles.len(), 1, "{cles:?}");
        let objet = self.s3.objet(&cles[0]).expect("fichier");
        String::from_utf8(objet.contenu).expect("UTF-8")
    }

    /// Compte dont le rôle ne vaut que pour une classe.
    async fn compte_limite(&self, classe: Uuid, permissions: &[&str]) -> (Compte, Uuid) {
        let compte = self.banc.compte_sans_role().await;
        let role = Uuid::now_v7();
        let auteur = self.banc.directeur.user_id;
        sql(
            &self.banc,
            "INSERT INTO custom_roles
                 (tenant_id, id, code, name, description, created_by, updated_by)
             VALUES ($1, $2, 'R' || upper(replace($2::text, '-', '')), 'Limité', 'Une classe',
                     $3, $3)",
            &[role, auteur],
        )
        .await;
        for permission in permissions {
            sqlx::query(
                "INSERT INTO custom_role_permissions (id, tenant_id, role_id, permission_code)
                 VALUES (gen_random_uuid(), $1, $2, $3)",
            )
            .bind(self.banc.tenant)
            .bind(role)
            .bind(permission)
            .execute(&self.banc.admin)
            .await
            .expect("permission");
        }
        sql(
            &self.banc,
            "INSERT INTO custom_role_scopes (id, tenant_id, role_id, scope_type, scope_id)
             VALUES (gen_random_uuid(), $1, $2, 'class', $3)",
            &[role, classe],
        )
        .await;
        sql(
            &self.banc,
            "INSERT INTO membership_role_assignments
                 (id, tenant_id, membership_id, role_kind, custom_role_id, assigned_by)
             VALUES (gen_random_uuid(), $1, $2, 'custom', $3, $4)",
            &[compte.membership_id, role, auteur],
        )
        .await;
        (compte, role)
    }
}

fn journal() -> Value {
    json!({ "format": "csv", "table": "payments", "filters": {} })
}

fn liste_des_eleves() -> Value {
    json!({ "format": "csv", "table": "students" })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_export_trop_long_pour_l_ecran_se_prepare_puis_se_telecharge_par_adresse_signee() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    // Au-delà d'une lecture du journal ; la doublure refuse un fichier de plus de 2 Mo.
    atelier.encaisser(4_100).await;
    let (statut, corps) = atelier
        .banc
        .appeler(
            "GET",
            &format!("{BASE}/finance/export?format=csv&table=payments"),
            directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        (&corps["code"], &corps["data"]["max_rows"]),
        (&json!("EXPORT_TOO_LARGE"), &json!(20_000))
    );

    let id = atelier.demander(directeur, "finance", journal()).await;
    assert_eq!(atelier.banc.audits("report.export_requested").await, 1);
    let evenements: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox_events
         WHERE tenant_id = $1 AND event_type = $2 AND payload ->> 'export_id' = $3",
    )
    .bind(atelier.banc.tenant)
    .bind(EVENEMENT_EXPORT)
    .bind(id.to_string())
    .fetch_one(&atelier.banc.admin)
    .await
    .expect("événements");
    assert_eq!(evenements, 1);
    let suivi = atelier.suivi(directeur, id).await;
    assert_eq!(
        (&suivi["status"], &suivi["downloadable"]),
        (&json!("queued"), &json!(false))
    );
    assert_eq!(atelier.refus(directeur, id).await, "409 EXPORT_NOT_READY");

    atelier.preparer(id).await;
    assert_eq!(atelier.banc.audits("report.exported").await, 1);
    let recues = atelier.banc.notifications(directeur, "report.ready").await;
    assert_eq!(recues.len(), 1);
    assert_eq!(recues[0].1.as_deref(), Some("/rapports#fichiers"));
    let suivi = atelier.suivi(directeur, id).await;
    assert_eq!(suivi["status"], "completed");
    assert_eq!(suivi["row_count"], 20_500);
    assert_eq!(suivi["downloadable"], true);
    assert_eq!(
        suivi["file_name"],
        "rapport-finances-journal-des-encaissements-2026-2027.csv"
    );

    let (statut, corps) = atelier.telecharger(directeur, id).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let url = corps["url"].as_str().expect("URL");
    let prefixe = format!("/tenants/{}/exports/", atelier.banc.tenant);
    assert!(url.contains(&prefixe), "{url}");
    assert!(url.contains("X-Amz-Expires=300"), "{url}");
    let (entetes, contenu) = suivre(url).await;
    assert!(entetes.starts_with("HTTP/1.1 200"), "{entetes}");
    assert!(entetes.contains("attachment; filename=\"rapport-finances-"));
    assert_eq!(suivi["size_bytes"], json!(contenu.len()));
    let empreinte: String = sqlx::query_scalar("SELECT sha256 FROM export_jobs WHERE id = $1")
        .bind(id)
        .fetch_one(&atelier.banc.admin)
        .await
        .expect("empreinte");
    assert_eq!(empreinte, hex::encode(Sha256::digest(&contenu)));

    // Lu en plusieurs fois, le journal n'a ni trou, ni doublon, ni désordre.
    let csv = String::from_utf8(contenu).expect("UTF-8");
    let lignes: Vec<Vec<&str>> = csv
        .lines()
        .skip(1)
        .map(|ligne| ligne.split(';').take(2).collect())
        .collect();
    let numeros: std::collections::BTreeSet<&str> = lignes.iter().map(|ligne| ligne[1]).collect();
    assert_eq!((lignes.len(), numeros.len()), (20_500, 20_500));
    let mut jours: Vec<&str> = lignes.iter().map(|ligne| ligne[0]).collect();
    jours.dedup();
    assert_eq!(
        jours,
        [
            "14/09/2026",
            "13/09/2026",
            "12/09/2026",
            "11/09/2026",
            "10/09/2026"
        ]
    );
    assert_eq!(atelier.banc.audits("report.export_downloaded").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_pdf_long_se_prepare_aussi() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    atelier.encaisser(420).await;
    let demande = json!({ "format": "pdf", "table": "payments" });
    let id = atelier.demander(directeur, "finance", demande).await;
    atelier.preparer(id).await;
    let suivi = atelier.suivi(directeur, id).await;
    assert_eq!(
        (&suivi["status"], &suivi["row_count"]),
        (&json!("completed"), &json!(2_100))
    );
    let cle = atelier.s3.cles().pop().expect("fichier");
    let objet = atelier.s3.objet(&cle).expect("fichier");
    assert!(objet.contenu.starts_with(b"%PDF-"));
    assert_eq!(objet.mime, "application/pdf");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_classeur_excel_se_prepare_aussi_avec_toutes_ses_lignes() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    atelier.encaisser(420).await;
    let demande = json!({ "format": "xlsx", "table": "payments" });
    let id = atelier.demander(directeur, "finance", demande).await;
    atelier.preparer(id).await;
    let suivi = atelier.suivi(directeur, id).await;
    assert_eq!(
        (&suivi["status"], &suivi["format"], &suivi["row_count"]),
        (&json!("completed"), &json!("xlsx"), &json!(2_100))
    );
    assert_eq!(
        suivi["file_name"],
        "rapport-finances-journal-des-encaissements-2026-2027.xlsx"
    );
    let cle = atelier.s3.cles().pop().expect("fichier");
    let objet = atelier.s3.objet(&cle).expect("fichier");
    assert_eq!(
        objet.mime,
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    let feuilles = feuilles_du_classeur(&objet.contenu);
    let (nom, lignes) = &feuilles[0];
    assert_eq!(nom, "Journal des encaissements");
    // Titre, rappel des filtres et en-tête ; puis chaque paiement, et leur total.
    assert_eq!(lignes.len(), 3 + 2_100 + 1);
    let total = lignes.last().expect("total");
    assert_eq!((&*total[0], &*total[7]), ("Total USD", "2100.00"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_droits_sont_relus_a_la_preparation_et_un_retrait_n_ecrit_aucun_fichier() {
    let atelier = Atelier::nouveau().await;
    let banc = &atelier.banc;
    let comptable = banc.compte("COMPTABLE").await;
    let id = atelier.demander(&comptable, "finance", journal()).await;
    sql(
        banc,
        "DELETE FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $2",
        &[comptable.membership_id],
    )
    .await;
    atelier.preparer(id).await;
    assert_eq!(
        atelier.travail(id).await,
        ("failed".to_string(), Some("FORBIDDEN".to_string()), 1)
    );

    // La paie demande aussi le droit de voir les salaires.
    let paie = json!({ "format": "csv", "table": "by_employee" });
    let permissions = [
        "report.read",
        "report.export",
        "payroll.read",
        "salary.read",
    ];
    let (compte, role) = atelier
        .compte_limite(atelier.ecole.classe_a, &permissions)
        .await;
    // Un rôle limité à une classe n'ouvre jamais la paie : le refus ne prouverait
    // rien. Celui-ci vaut pour toute l'école.
    sql(
        banc,
        "DELETE FROM custom_role_scopes WHERE tenant_id = $1 AND role_id = $2",
        &[role],
    )
    .await;
    let permis = atelier.demander(&compte, "payroll", paie.clone()).await;
    atelier.preparer(permis).await;
    assert_eq!(
        atelier.travail(permis).await.1.as_deref(),
        Some("REPORT_EMPTY")
    );
    let id = atelier.demander(&compte, "payroll", paie.clone()).await;
    sql(
        banc,
        "DELETE FROM custom_role_permissions
         WHERE tenant_id = $1 AND role_id = $2 AND permission_code = 'salary.read'",
        &[role],
    )
    .await;
    atelier.preparer(id).await;
    let suivi = atelier.suivi(&compte, id).await;
    assert_eq!(suivi["status"], "failed");
    assert!(
        suivi["error"]
            .as_str()
            .is_some_and(|raison| raison.starts_with("Vos droits ont changé")),
        "{suivi}"
    );
    let (statut, _) = atelier
        .demander_avec(&compte, "payroll", paie, "cle-sans-salaire")
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);

    assert!(atelier.s3.cles().is_empty(), "{:?}", atelier.s3.cles());
    assert_eq!(banc.audits("report.exported").await, 0);
    // Chaque échec se dit à la personne : l'écran lui promet une réponse.
    for (compte, echecs) in [(&comptable, 1), (&compte, 2)] {
        let avis = banc.notifications(compte, "report.ready").await;
        assert_eq!(avis.len(), echecs, "{avis:?}");
        assert!(
            avis.iter()
                .all(|(texte, ..)| texte.starts_with("Fichier non préparé")),
            "{avis:?}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_n_exporte_qu_elle_et_perd_le_fichier_si_elle_change() {
    let atelier = Atelier::nouveau().await;
    sql(
        &atelier.banc,
        "UPDATE persons SET last_name = '=CMD(\"calc\");x' WHERE tenant_id = $1 AND id = $2",
        &[atelier.ecole.eleves_a[0].personne],
    )
    .await;
    let permissions = [
        "report.read",
        "report.export",
        "enrollment.read",
        "student.read",
    ];
    let (compte, role) = atelier
        .compte_limite(atelier.ecole.classe_a, &permissions)
        .await;
    let id = atelier
        .demander(&compte, "enrollments", liste_des_eleves())
        .await;
    atelier.preparer(id).await;
    let csv = atelier.fichier();
    assert_eq!(
        csv.lines().count(),
        atelier.ecole.eleves_a.len() + 1,
        "{csv}"
    );
    assert!(csv.contains("1re Électronique A;") && !csv.contains("1re Électronique B;"));
    assert!(
        csv.contains("\"'=CMD(\"\"calc\"\");x "),
        "formule neutralisée : {csv}"
    );
    assert_eq!(atelier.telecharger(&compte, id).await.0, StatusCode::OK);

    sql(
        &atelier.banc,
        "UPDATE custom_role_scopes SET scope_id = $3 WHERE tenant_id = $1 AND role_id = $2",
        &[role, atelier.ecole.classe_b],
    )
    .await;
    assert_eq!(
        atelier.refus(&compte, id).await,
        "409 EXPORT_RIGHTS_CHANGED"
    );
    sql(
        &atelier.banc,
        "DELETE FROM custom_role_permissions
         WHERE tenant_id = $1 AND role_id = $2 AND permission_code = 'enrollment.read'",
        &[role],
    )
    .await;
    assert_eq!(atelier.refus(&compte, id).await, "403 FORBIDDEN");
    assert_eq!(atelier.banc.audits("report.export_downloaded").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_fichier_n_appartient_qu_a_son_demandeur() {
    let atelier = Atelier::nouveau().await;
    let banc = &atelier.banc;
    let id = atelier
        .demander(&banc.directeur, "enrollments", liste_des_eleves())
        .await;
    atelier.preparer(id).await;
    let collegue = banc.compte("DIRECTEUR").await;
    let (_, voisin) = banc.autre_etablissement().await;
    for compte in [&collegue, &voisin] {
        assert_eq!(atelier.refus(compte, id).await, "404 NOT_FOUND");
        assert_eq!(atelier.suivi(compte, id).await, Value::Null);
    }
    assert_eq!(
        atelier.refus(&atelier.ecole.parent, id).await,
        "403 FORBIDDEN"
    );
    let (statut, _, _) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/exports/{id}/download"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_panne_du_stockage_est_reprise_trois_fois_puis_expliquee() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    let panne = stockage_en_panne();
    let repris = atelier
        .demander(directeur, "enrollments", liste_des_eleves())
        .await;
    assert!(atelier.preparer_avec(repris, &panne).await.is_err());
    assert_eq!(atelier.travail(repris).await, ("queued".into(), None, 1));
    atelier.preparer(repris).await;
    assert_eq!(atelier.travail(repris).await, ("completed".into(), None, 2));

    let perdu = atelier
        .demander(directeur, "enrollments", liste_des_eleves())
        .await;
    for _ in 0..2 {
        assert!(atelier.preparer_avec(perdu, &panne).await.is_err());
    }
    assert_eq!(
        atelier.preparer_avec(perdu, &panne).await,
        Ok(Issue::Termine)
    );
    assert_eq!(
        atelier.travail(perdu).await,
        ("failed".into(), Some("EXPORT_FAILED".into()), 3)
    );
    let suivi = atelier.suivi(directeur, perdu).await;
    assert!(
        suivi["error"]
            .as_str()
            .is_some_and(|raison| raison.contains("plusieurs essais"))
    );
    assert_eq!(atelier.refus(directeur, perdu).await, "409 EXPORT_FAILED");
    let avis = atelier.banc.notifications(directeur, "report.ready").await;
    assert_eq!(avis.len(), 2, "{avis:?}");
    assert!(avis[0].0.starts_with("Fichier prêt"), "{avis:?}");
    assert!(avis[1].0.starts_with("Fichier non préparé"), "{avis:?}");
    // Un travail conclu n'est jamais repris.
    atelier.preparer(perdu).await;
    assert_eq!(atelier.travail(perdu).await.2, 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_gros_export_demande_de_confirmer_son_identite() {
    let atelier = Atelier::nouveau().await;
    let (statut, corps) = atelier
        .banc
        .appeler_avec(
            "POST",
            &format!("{BASE}/enrollments/exports"),
            &atelier.banc.directeur,
            Some(liste_des_eleves()),
            &[("Idempotency-Key", "sans-confirmation")],
        )
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED, "{corps}");
    assert_eq!(corps["code"], "STEP_UP_REQUIRED");
    assert_eq!(atelier.banc.audits("report.export_requested").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_stockage_du_worker_un_fichier_n_attend_pas_plus_d_un_jour() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    let id = atelier
        .demander(directeur, "enrollments", liste_des_eleves())
        .await;
    assert!(matches!(
        atelier.preparer_avec(id, &None).await,
        Ok(Issue::Reporte { .. })
    ));
    sql(
        &atelier.banc,
        "UPDATE export_jobs SET requested_at = now() - interval '25 hours'
         WHERE tenant_id = $1 AND id = $2",
        &[id],
    )
    .await;
    assert_eq!(atelier.preparer_avec(id, &None).await, Ok(Issue::Termine));
    assert_eq!(
        atelier.travail(id).await,
        ("failed".into(), Some("EXPORT_FAILED".into()), 0)
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_travail_n_est_pris_qu_une_fois_et_survit_a_l_arret_de_son_worker() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    let id = atelier
        .demander(directeur, "enrollments", liste_des_eleves())
        .await;
    let (un, deux) = tokio::join!(
        atelier.preparer_avec(id, &atelier.fichiers),
        atelier.preparer_avec(id, &atelier.fichiers)
    );
    assert!(un.is_ok() && deux.is_ok(), "{un:?} {deux:?}");
    assert_eq!(atelier.travail(id).await, ("completed".into(), None, 1));
    assert_eq!(atelier.banc.audits("report.exported").await, 1);
    assert_eq!(
        atelier
            .banc
            .notifications(directeur, "report.ready")
            .await
            .len(),
        1
    );

    let interrompre = async |id: Uuid, essais: i32, secondes: i32| {
        sqlx::query(
            "UPDATE export_jobs SET status = 'running', attempts = $2,
                    started_at = now() - make_interval(secs => $3)
             WHERE id = $1",
        )
        .bind(id)
        .bind(essais)
        .bind(secondes)
        .execute(&atelier.banc.admin)
        .await
        .expect("interruption");
    };
    let id = atelier
        .demander(directeur, "enrollments", liste_des_eleves())
        .await;
    interrompre(id, 1, 30).await;
    assert!(matches!(
        atelier.preparer_avec(id, &atelier.fichiers).await,
        Ok(Issue::Reporte { .. })
    ));
    interrompre(id, 1, 300).await;
    atelier.preparer(id).await;
    assert_eq!(atelier.travail(id).await, ("completed".into(), None, 2));

    let id = atelier
        .demander(directeur, "enrollments", liste_des_eleves())
        .await;
    interrompre(id, 3, 300).await;
    atelier.preparer(id).await;
    assert_eq!(
        atelier.travail(id).await,
        ("failed".into(), Some("EXPORT_FAILED".into()), 3)
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_fichier_echu_est_efface_et_sa_trace_reste() {
    let atelier = Atelier::nouveau().await;
    let banc = &atelier.banc;
    let id = atelier
        .demander(&banc.directeur, "enrollments", liste_des_eleves())
        .await;
    atelier.preparer(id).await;
    let sept_jours: bool = sqlx::query_scalar(
        "SELECT expires_at - completed_at = interval '7 days' FROM export_jobs WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&banc.admin)
    .await
    .expect("échéance");
    assert!(sept_jours);
    sql(
        banc,
        "UPDATE export_jobs SET expires_at = now() - interval '1 minute'
         WHERE tenant_id = $1 AND id = $2",
        &[id],
    )
    .await;
    assert_eq!(
        atelier.refus(&banc.directeur, id).await,
        "409 EXPORT_EXPIRED"
    );

    let db = &banc.etat.tenant_db;
    assert_eq!(effacer_echus(db, &None).await.expect("entretien"), 0);
    assert!(!atelier.fichier().is_empty());
    assert_eq!(
        effacer_echus(db, &atelier.fichiers)
            .await
            .expect("entretien"),
        1
    );
    assert!(atelier.fichier().is_empty(), "contenu effacé");
    assert_eq!(
        effacer_echus(db, &atelier.fichiers)
            .await
            .expect("entretien"),
        0
    );
    let suivi = atelier.suivi(&banc.directeur, id).await;
    assert_eq!(
        (&suivi["status"], &suivi["downloadable"]),
        (&json!("expired"), &json!(false))
    );
    assert_eq!(
        suivi["row_count"],
        atelier.ecole.eleves_a.len() + atelier.ecole.eleves_b.len()
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_demandes_simultanees_respectent_le_nombre_de_fichiers_en_preparation() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    let demander = async |cle: &'static str| {
        atelier
            .demander_avec(directeur, "enrollments", liste_des_eleves(), cle)
            .await
            .0
    };
    let (a, b, c, d) = tokio::join!(
        demander("cle-export-1001"),
        demander("cle-export-1002"),
        demander("cle-export-1003"),
        demander("cle-export-1004"),
    );
    let mut statuts = [a, b, c, d].map(|statut| statut.as_u16());
    statuts.sort_unstable();
    assert_eq!(statuts, [202, 202, 202, 409]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_demande_repetee_n_ouvre_qu_un_travail_et_leur_nombre_est_borne() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    let demander = async |corps: Value, cle: &'static str| {
        let (statut, corps) = atelier
            .demander_avec(directeur, "enrollments", corps, cle)
            .await;
        (statut.as_u16(), corps)
    };
    let premiere = demander(liste_des_eleves(), "cle-export-0001").await;
    assert_eq!(premiere.0, 202, "{}", premiere.1);
    assert_eq!(
        demander(liste_des_eleves(), "cle-export-0001").await,
        premiere
    );
    let (statut, corps) = demander(json!({ "format": "pdf" }), "cle-export-0001").await;
    assert_eq!(
        (statut, &corps["code"]),
        (409, &json!("IDEMPOTENCY_KEY_REUSED"))
    );
    assert_eq!(atelier.banc.audits("report.export_requested").await, 1);

    for cle in ["cle-export-0002", "cle-export-0003"] {
        assert_eq!(demander(liste_des_eleves(), cle).await.0, 202);
    }
    let (statut, corps) = demander(liste_des_eleves(), "cle-export-0004").await;
    assert_eq!((statut, &corps["code"]), (409, &json!("TOO_MANY_EXPORTS")));

    let (statut, corps) = demander(
        json!({ "format": "xlsx", "filters": { "class_id": "42" } }),
        "cle-export-0005",
    )
    .await;
    assert_eq!((statut, &corps["code"]), (422, &json!("VALIDATION_ERROR")));
    let (statut, corps) = atelier
        .banc
        .appeler(
            "POST",
            &format!("{BASE}/enrollments/exports"),
            directeur,
            Some(liste_des_eleves()),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::BAD_REQUEST, &json!("IDEMPOTENCY_KEY_REQUIRED"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_stockage_la_preparation_est_refusee_et_l_export_immediat_reste() {
    let banc = Banc::nouveau(routes_avec(None)).await;
    banc.ecole().await;
    let (statut, corps) = banc
        .appeler_avec(
            "POST",
            &format!("{BASE}/enrollments/exports"),
            &banc.directeur,
            Some(liste_des_eleves()),
            &[("Idempotency-Key", "cle-sans-stockage")],
        )
        .await;
    assert_eq!(statut, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(corps["code"], "STORAGE_UNAVAILABLE");
    let travaux: i64 = sqlx::query_scalar("SELECT count(*) FROM export_jobs WHERE tenant_id = $1")
        .bind(banc.tenant)
        .fetch_one(&banc.admin)
        .await
        .expect("travaux");
    assert_eq!(travaux, 0);
    let (statut, _, _) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/enrollments/export?format=csv&table=students"),
            Some(&banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_travail_abandonne_ne_laisse_pas_son_fichier_derriere_lui() {
    let atelier = Atelier::nouveau().await;
    let id = atelier
        .demander(&atelier.banc.directeur, "enrollments", liste_des_eleves())
        .await;
    let payload = json!({ "export_id": id });
    let demande = Demande {
        event_id: Uuid::now_v7(),
        event_type: EVENEMENT_EXPORT,
        tenant_id: atelier.banc.tenant,
        payload: &payload,
    };
    // Repris une fois de trop, puis abandonné par la file elle-même.
    for par_la_file in [false, true] {
        sql(
            &atelier.banc,
            "UPDATE export_jobs SET status = 'queued', attempts = 0, started_at = NULL
             WHERE tenant_id = $1 AND id = $2",
            &[id],
        )
        .await;
        atelier.preparer(id).await;
        assert!(!atelier.fichier().is_empty());
        // Trois workers se sont arrêtés juste après avoir écrit le fichier.
        sql(
            &atelier.banc,
            "UPDATE export_jobs
                SET status = 'running', attempts = 3, started_at = now() - interval '5 minutes',
                    storage_path = NULL, expires_at = NULL, completed_at = NULL
              WHERE tenant_id = $1 AND id = $2",
            &[id],
        )
        .await;
        if par_la_file {
            abandonner(&atelier.banc.etat.tenant_db, &atelier.fichiers, &demande)
                .await
                .expect("abandon");
        } else {
            atelier.preparer(id).await;
        }
        assert_eq!(
            atelier.travail(id).await,
            ("failed".into(), Some("EXPORT_FAILED".into()), 3)
        );
        assert!(atelier.fichier().is_empty(), "contenu effacé");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn cinquante_exports_immediats_ne_cachent_pas_un_fichier_disponible() {
    let atelier = Atelier::nouveau().await;
    let directeur = &atelier.banc.directeur;
    let id = atelier
        .demander(directeur, "enrollments", liste_des_eleves())
        .await;
    atelier.preparer(id).await;
    sql(
        &atelier.banc,
        "INSERT INTO export_jobs (id, tenant_id, requested_by, report_type, format, filters,
                                  row_count, status, completed_at)
         SELECT gen_random_uuid(), $1, $2, 'finance', 'csv', '{}', 1, 'completed', now()
         FROM generate_series(1, 50)",
        &[directeur.user_id],
    )
    .await;
    assert_eq!(atelier.suivi(directeur, id).await["downloadable"], true);
}
