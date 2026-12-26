//! Frais d'une classe, versions d'un frais et échéance par ligne (US-13-01,
//! US-13-02).

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Compte, EleveTest};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::{APERCU, Contexte, FACTURES, FRAIS, LOT, contexte, id, taille, uuid};

impl Contexte {
    async fn modifier_frais(&self, frais: &Value, mut saisie: Value) -> (StatusCode, Value) {
        saisie["version"] = frais["version"].clone();
        let chemin = format!("{FRAIS}/{}", id(frais));
        self.banc
            .appeler("PUT", &chemin, &self.comptable, Some(saisie))
            .await
    }

    async fn versions(&self, frais: &Value, compte: &Compte) -> (StatusCode, Value) {
        self.lire(&format!("{FRAIS}/{}/versions", id(frais)), compte)
            .await
    }

    async fn frais_de_classes(&self, code: &str, montant: i64, criteres: Value) -> Value {
        let mut saisie = self.saisie_frais(code, "USD", &[(20, montant)]);
        saisie["applicabilities"] = criteres;
        self.creer_frais(saisie).await
    }

    /// Codes des frais que l'aperçu facturerait à un élève.
    async fn frais_proposes(&self, eleve: Uuid) -> Vec<String> {
        let (statut, apercu) = self
            .poster(APERCU, &self.comptable, json!({ "student_id": eleve }))
            .await;
        assert_eq!(statut, StatusCode::OK, "{apercu}");
        let mut codes: Vec<String> = apercu["students"][0]["invoices"]
            .as_array()
            .expect("factures")
            .iter()
            .flat_map(|facture| facture["lines"].as_array().expect("lignes"))
            .map(|ligne| {
                let libelle = ligne["description"].as_str().expect("libellé");
                libelle.replace("Frais ", "")
            })
            .collect();
        codes.sort();
        codes
    }

    /// Version du frais et montant écrits sur les lignes d'une facture.
    async fn versions_facturees(&self, facture: &Value) -> Vec<(Option<i64>, i64)> {
        sqlx::query_as(
            "SELECT fee_version, unit_amount_minor FROM invoice_lines
             WHERE tenant_id = $1 AND invoice_id = $2 ORDER BY id",
        )
        .bind(self.banc.tenant)
        .bind(id(facture))
        .fetch_all(&self.banc.admin)
        .await
        .expect("lignes")
    }

    async fn executer(&self, sql: &'static str, cible: Uuid) -> Result<u64, sqlx::Error> {
        sqlx::query(sql)
            .bind(self.banc.tenant)
            .bind(cible)
            .execute(&self.banc.admin)
            .await
            .map(|resultat| resultat.rows_affected())
    }

    /// Passage en classe B, pas encore validé.
    async fn changer_de_classe(&self, eleve: &EleveTest) -> Transaction<'static, Postgres> {
        let mut changement = self.banc.admin.begin().await.expect("transaction");
        sqlx::query("UPDATE enrollments SET class_id = $2 WHERE id = $1")
            .bind(eleve.inscription)
            .bind(self.ecole.classe_b)
            .execute(&mut *changement)
            .await
            .expect("changement en cours");
        changement
    }

    /// Lance une facturation pendant un changement, et ne valide celui-ci
    /// qu'une fois la facturation bloquée : après une pause fixe, une machine
    /// lente ferait passer un code sans verrou.
    async fn facturer_pendant<T>(
        &self,
        mut changement: Transaction<'static, Postgres>,
        facturation: impl Future<Output = T>,
    ) -> T {
        let processus: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *changement)
            .await
            .expect("processus");
        let validation = async {
            for _ in 0..200 {
                let bloquee: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                                     WHERE $1 = ANY(pg_blocking_pids(pid)))",
                )
                .bind(processus)
                .fetch_one(&self.banc.admin)
                .await
                .expect("attente");
                if bloquee {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            changement.commit().await.expect("changement validé");
        };
        tokio::join!(facturation, validation).0
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_de_frais_ne_vaut_que_pour_les_factures_a_venir() {
    let c = contexte().await;
    let (aline, benoit) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    let frais = c
        .creer_frais(c.saisie_frais("MIN", "USD", &[(30, 6_000), (90, 4_000)]))
        .await;
    let ancienne = c.facture_emise(aline).await;
    assert_eq!(ancienne["total_minor"], 10_000);

    let mut saisie = c.saisie_frais("MIN", "USD", &[(60, 12_000)]);
    saisie["name"] = json!("Minerval relevé");
    let (statut, modifie) = c.modifier_frais(&frais, saisie).await;
    assert_eq!(statut, StatusCode::OK, "{modifie}");
    assert_eq!(
        (&modifie["version"], &modifie["used_by_invoices"]),
        (&json!(2), &json!(1))
    );

    // La facture émise se relit à l'identique, l'élève suivant paie le nouveau
    // montant.
    let (_, relue) = c
        .lire(&format!("{FACTURES}/{}", id(&ancienne)), &c.comptable)
        .await;
    assert_eq!(relue, ancienne);
    let nouvelle = c.facture_emise(benoit).await;
    assert_eq!(
        (
            &nouvelle["total_minor"],
            &nouvelle["lines"][0]["description"]
        ),
        (&json!(12_000), &json!("Minerval relevé"))
    );
    assert_eq!(nouvelle["lines"][0]["due_date"], json!(c.dans(60)));
    assert_eq!(c.versions_facturees(&ancienne).await, [(Some(1), 10_000)]);
    assert_eq!(c.versions_facturees(&nouvelle).await, [(Some(2), 12_000)]);

    // Changer un frais ne le rend pas facturable une seconde fois.
    let (statut, refus) = c
        .facturer(FACTURES, json!({ "student_id": aline, "issue": true }))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("ALREADY_INVOICED"))
    );
    let (_, lot) = c
        .facturer(LOT, json!({ "class_id": c.ecole.classe_a }))
        .await;
    assert_eq!(
        (&lot["created_count"], &lot["up_to_date_count"]),
        (&json!(2), &json!(2)),
        "{lot}"
    );
    let (_, grille) = c.lire(FRAIS, &c.comptable).await;
    assert_eq!(grille["items"][0]["used_by_invoices"], 4);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_etat_remplace_d_un_frais_reste_lisible_et_ne_se_reecrit_pas() {
    let c = contexte().await;
    let frais = c
        .frais_de_classes("LAB", 1_000, json!([{ "class_id": c.ecole.classe_a }]))
        .await;
    let (_, vide) = c.versions(&frais, &c.comptable).await;
    assert_eq!(taille(&vide["items"]), 0);

    let saisie = c.saisie_frais("LAB", "CDF", &[(40, 30_000)]);
    let (_, modifie) = c.modifier_frais(&frais, saisie.clone()).await;
    // Un refus ne laisse pas de version.
    let (statut, _) = c.modifier_frais(&frais, saisie.clone()).await;
    assert_eq!(statut, StatusCode::CONFLICT);
    let (_, archive) = c
        .poster(
            &format!("{FRAIS}/{}/archive", id(&frais)),
            &c.comptable,
            json!({}),
        )
        .await;
    let mut reactivation = saisie;
    reactivation["active"] = json!(true);
    let (statut, actif) = c.modifier_frais(&archive, reactivation).await;
    assert_eq!(
        (statut, &actif["version"], &actif["active"]),
        (StatusCode::OK, &json!(4), &json!(true)),
        "{actif}"
    );
    c.executer(
        "UPDATE classes SET display_name = 'Renommée' WHERE tenant_id = $1 AND id = $2",
        c.ecole.classe_a,
    )
    .await
    .expect("classe renommée");

    let (statut, historique) = c.versions(&frais, &c.banc.directeur).await;
    assert_eq!(statut, StatusCode::OK, "{historique}");
    let etats: Vec<(&Value, &Value, &Value)> = historique["items"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|v| {
            (
                &v["version"],
                &v["content"]["currency"],
                &v["content"]["active"],
            )
        })
        .collect();
    assert_eq!(
        etats,
        [
            (&json!(3), &json!("CDF"), &json!(false)),
            (&json!(2), &json!("CDF"), &json!(true)),
            (&json!(1), &json!("USD"), &json!(true)),
        ]
    );
    let premiere = &historique["items"][2];
    assert_eq!(
        premiere["changed_by"]["user_id"],
        json!(c.comptable.user_id)
    );
    assert!(premiere["changed_at"].is_string());
    let mut attendu = frais.clone();
    let champs = attendu.as_object_mut().expect("frais");
    for exclu in ["id", "academic_year_id", "version", "used_by_invoices"] {
        champs.remove(exclu);
    }
    assert_eq!(
        premiere["content"], attendu,
        "la classe garde son nom d'alors"
    );
    assert_eq!(modifie["version"], 2);

    for sql in [
        "UPDATE fee_versions SET content = '{}' WHERE tenant_id = $1 AND fee_id = $2",
        "DELETE FROM fee_versions WHERE tenant_id = $1 AND fee_id = $2",
    ] {
        assert!(c.executer(sql, id(&frais)).await.is_err(), "{sql}");
    }
    // Une famille lit la grille, pas son histoire ; une autre école, rien.
    let (_, etranger) = c.banc.autre_etablissement().await;
    for compte in [&c.ecole.parent, &etranger] {
        let (statut, _) = c.versions(&frais, compte).await;
        assert_eq!(statut, StatusCode::NOT_FOUND);
    }
    let (statut, _) = c.versions(&frais, &c.banc.compte_sans_role().await).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_frais_de_classe_se_combine_avec_les_autres_criteres() {
    let c = contexte().await;
    let (aline, benoit) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    let esther = c.ecole.eleves_b[0].id;
    let (classe_a, classe_b) = (c.ecole.classe_a, c.ecole.classe_b);
    let internes = Uuid::now_v7();
    c.executer(
        "INSERT INTO student_categories (tenant_id, id, code, name) VALUES ($1, $2, 'INT', 'Internes')",
        internes,
    )
    .await
    .expect("catégorie");
    sqlx::query("UPDATE students SET category_id = $1 WHERE id = ANY($2)")
        .bind(internes)
        .bind([aline, esther])
        .execute(&c.banc.admin)
        .await
        .expect("internes");
    let labo = c
        .frais_de_classes("LABO", 1_000, json!([{ "class_id": classe_a }]))
        .await;
    assert_eq!(
        labo["applicabilities"],
        json!([{
            "class": { "id": classe_a, "display_name": "1re Électronique A" }, "level": null,
            "grade": null, "section": null, "student_category": null, "campus": null,
        }])
    );
    c.frais_de_classes(
        "INTERNAT",
        2_000,
        json!([{ "class_id": classe_a, "student_category_id": internes }]),
    )
    .await;
    c.frais_de_classes(
        "SORTIE",
        3_000,
        json!([{ "class_id": classe_a }, { "class_id": classe_b }]),
    )
    .await;
    assert_eq!(
        c.frais_proposes(aline).await,
        ["INTERNAT", "LABO", "SORTIE"]
    );
    assert_eq!(c.frais_proposes(benoit).await, ["LABO", "SORTIE"]);
    assert_eq!(c.frais_proposes(esther).await, ["SORTIE"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_qui_change_de_classe_suit_la_nouvelle_et_garde_ses_factures() {
    let c = contexte().await;
    let eleve = &c.ecole.eleves_a[0];
    c.frais_de_classes("ANCIENNE", 1_000, json!([{ "class_id": c.ecole.classe_a }]))
        .await;
    c.frais_de_classes("NOUVELLE", 2_000, json!([{ "class_id": c.ecole.classe_b }]))
        .await;
    let premiere = c.facture_emise(eleve.id).await;
    assert_eq!(premiere["total_minor"], 1_000);
    sqlx::query("UPDATE enrollments SET class_id = $2 WHERE id = $1")
        .bind(eleve.inscription)
        .bind(c.ecole.classe_b)
        .execute(&c.banc.admin)
        .await
        .expect("changement de classe");

    let (_, relue) = c
        .lire(&format!("{FACTURES}/{}", id(&premiere)), &c.comptable)
        .await;
    for champ in ["lines", "installments", "total_minor", "status"] {
        assert_eq!(relue[champ], premiere[champ], "{champ}");
    }
    assert_eq!(c.frais_proposes(eleve.id).await, ["NOUVELLE"]);
    let seconde = c.facture_emise(eleve.id).await;
    assert_eq!(seconde["total_minor"], 2_000);
    let (statut, refus) = c
        .facturer(FACTURES, json!({ "student_id": eleve.id }))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("ALREADY_INVOICED"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_classe_d_un_critere_appartient_a_l_annee_du_frais() {
    let c = contexte().await;
    let (annee, classe) = (Uuid::now_v7(), Uuid::now_v7());
    c.executer(
        "INSERT INTO academic_years (tenant_id, id, name, start_date, end_date, status)
         VALUES ($1, $2, '2030-2031', DATE '2030-09-01', DATE '2031-07-01', 'planned')",
        annee,
    )
    .await
    .expect("autre année");
    sqlx::query(
        "INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, section_id, parallel_code,
                              display_name)
         VALUES ($1, $2, $3, $4, $5, 'Z', '1re Électronique Z')",
    )
    .bind(classe)
    .bind(c.banc.tenant)
    .bind(annee)
    .bind(c.ecole.grade)
    .bind(c.ecole.section)
    .execute(&c.banc.admin)
    .await
    .expect("classe de l'autre année");
    let mut saisie = c.saisie_frais("LAB", "USD", &[(20, 1_000)]);
    for (criteres, attendu) in [
        (
            json!([{ "class_id": classe }]),
            "applicabilities : classe de cette année introuvable.",
        ),
        (
            json!([{ "class_id": c.ecole.classe_a }, { "class_id": c.ecole.classe_a }]),
            "applicabilities : la même combinaison figure deux fois.",
        ),
    ] {
        saisie["applicabilities"] = criteres;
        let (statut, refus) = c.poster(FRAIS, &c.comptable, saisie.clone()).await;
        assert_eq!(
            (statut, &refus["details"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!([attendu]))
        );
    }
    let frais = c
        .frais_de_classes("LAB", 1_000, json!([{ "class_id": c.ecole.classe_a }]))
        .await;
    saisie["applicabilities"] = json!([{ "class_id": classe }]);
    let (statut, _) = c.modifier_frais(&frais, saisie.clone()).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);

    // Une autre école ne vise pas une classe de celle-ci.
    let (autre, etranger) = c.banc.autre_etablissement().await;
    sqlx::query(
        "INSERT INTO academic_years (tenant_id, id, name, start_date, end_date, status)
         SELECT $1, gen_random_uuid(), name, start_date, end_date, status
         FROM academic_years WHERE id = $2",
    )
    .bind(autre)
    .bind(c.ecole.annee)
    .execute(&c.banc.admin)
    .await
    .expect("année de l'autre école");
    saisie["applicabilities"] = json!([{ "class_id": c.ecole.classe_a }]);
    let (statut, refus) = c.poster(FRAIS, &etranger, saisie).await;
    assert_eq!(
        (statut, &refus["details"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!(["applicabilities : classe de cette année introuvable."])
        )
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_ligne_porte_l_echeance_de_son_frais() {
    let c = contexte().await;
    let (aline, benoit) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    let minerval = c
        .creer_frais(c.saisie_frais("AMIN", "USD", &[(30, 6_000), (90, 4_000)]))
        .await;
    c.creer_frais(c.saisie_frais("BINS", "USD", &[(10, 2_500)]))
        .await;
    c.remise_approuvee(json!({
        "student_id": benoit, "fee_id": id(&minerval),
        "discount_type": "percentage", "percentage": 100,
    }))
    .await;

    let echeances = |facture: &Value| -> Vec<Value> {
        let lignes = facture["lines"].as_array().expect("lignes");
        lignes
            .iter()
            .map(|ligne| ligne["due_date"].clone())
            .collect()
    };
    let (_, brouillon) = c.facturer(FACTURES, json!({ "student_id": aline })).await;
    assert_eq!(
        echeances(&brouillon),
        [json!(c.dans(90)), json!(c.dans(10))],
        "{brouillon}"
    );
    // Rien à payer sur la première ligne : elle ne dépasse pas la facture.
    let remise = c.facture_emise(benoit).await;
    assert_eq!(remise["due_date"], json!(c.dans(10)));
    assert_eq!(echeances(&remise), [json!(c.dans(10)), json!(c.dans(10))]);

    // Brouillon émis après sa première échéance : elle devient celle du jour.
    // Une ligne d'avant la migration, sans échéance, suit la facture.
    for sql in [
        "UPDATE invoice_lines SET due_date = CASE WHEN total_minor = 2500 THEN current_date - 30 END
          WHERE tenant_id = $1 AND invoice_id = $2",
        "UPDATE invoice_installments SET due_date = current_date - 30
          WHERE tenant_id = $1 AND invoice_id = $2 AND sequence = 1",
    ] {
        c.executer(sql, id(&brouillon)).await.expect("brouillon");
    }
    let (statut, emise) = c
        .poster(
            &format!("{FACTURES}/{}/issue", id(&brouillon)),
            &c.comptable,
            json!({}),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{emise}");
    assert_eq!(emise["due_date"], json!(c.dans(90)));
    assert_eq!(echeances(&emise), [json!(c.dans(90)), json!(c.jour)]);
    let force = c
        .executer(
            "UPDATE invoice_lines SET due_date = current_date WHERE tenant_id = $1 AND invoice_id = $2",
            id(&emise),
        )
        .await;
    assert!(force.is_err(), "une ligne émise est immuable");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facturation_attend_la_fin_d_un_changement_de_frais() {
    let c = contexte().await;
    let frais = c.frais_simple("MIN", "USD", 10_000).await;
    let mut changement = c.banc.admin.begin().await.expect("transaction");
    for sql in [
        "UPDATE fees SET amount_minor = 12000, version = version + 1 WHERE id = $1",
        "UPDATE fee_installments SET amount_minor = 12000 WHERE fee_id = $1",
    ] {
        sqlx::query(sql)
            .bind(id(&frais))
            .execute(&mut *changement)
            .await
            .expect("changement en cours");
    }
    let facture = c
        .facturer_pendant(changement, c.facture_emise(c.ecole.eleves_a[0].id))
        .await;
    assert_eq!(facture["total_minor"], 12_000);
    assert_eq!(uuid(&facture["lines"][0]["fee_id"]), id(&frais));
    assert_eq!(c.versions_facturees(&facture).await, [(Some(2), 12_000)]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facturation_attend_la_fin_d_un_changement_de_classe() {
    let c = contexte().await;
    let (partant, voisin) = (&c.ecole.eleves_a[0], &c.ecole.eleves_a[1]);
    c.frais_de_classes("ANCIENNE", 1_000, json!([{ "class_id": c.ecole.classe_a }]))
        .await;
    c.frais_de_classes("NOUVELLE", 2_000, json!([{ "class_id": c.ecole.classe_b }]))
        .await;
    let facture = c
        .facturer_pendant(
            c.changer_de_classe(partant).await,
            c.facture_emise(partant.id),
        )
        .await;
    assert_eq!(facture["total_minor"], 2_000, "{facture}");
    // Le lot de l'ancienne classe ne facture que ceux qui y restent.
    let (_, lot) = c
        .facturer_pendant(
            c.changer_de_classe(voisin).await,
            c.facturer(LOT, json!({ "class_id": c.ecole.classe_a })),
        )
        .await;
    assert_eq!(
        (&lot["student_count"], &lot["created_count"]),
        (&json!(2), &json!(2)),
        "{lot}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_frais_de_niveau_concerne_toutes_ses_classes_et_aucune_autre() {
    let c = contexte().await;
    let secondaire = c
        .frais_de_classes("LABO", 1_000, json!([{ "level": "secondaire" }]))
        .await;
    assert_eq!(secondaire["applicabilities"][0]["level"], "secondaire");
    c.frais_de_classes("GOUTER", 500, json!([{ "level": "primaire" }]))
        .await;
    for classe in [c.ecole.classe_a, c.ecole.classe_b] {
        let (statut, apercu) = c
            .poster(crate::APERCU, &c.comptable, json!({ "class_id": classe }))
            .await;
        assert_eq!(statut, StatusCode::OK, "{apercu}");
        let eleves = apercu["student_count"].as_i64().expect("effectif");
        assert_eq!(
            apercu["totals"],
            json!([{ "currency": "USD", "invoice_count": eleves, "total_minor": eleves * 1_000 }])
        );
    }
    let mut inconnu = c.saisie_frais("AUTRE", "USD", &[(30, 1_000)]);
    inconnu["applicabilities"] = json!([{ "level": "universite" }]);
    let (statut, _) = c.poster(FRAIS, &c.comptable, inconnu).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
}
