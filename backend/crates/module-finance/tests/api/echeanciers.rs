//! US-13-06 : un échéancier répartit le reste à payer d'une famille, et tout ce
//! qui parle d'échéance le suit.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::avoirs::refuse;
use crate::{Contexte, FACTURES, SOLDES, contexte, id, somme, taille};

const AVIS: &str = "invoice.payment_plan";

/// État des échéances : `(rang, jours depuis aujourd'hui, montant, réglé)`.
type Etat = Vec<(i64, i64, i64, i64)>;

impl Contexte {
    fn saisie_echeancier(&self, vue: &Value, echeances: &[(i64, i64)]) -> Value {
        json!({
            "reason": "Perte d'emploi du père",
            "version": vue["version"],
            "installments": echeances.iter().map(|(jours, montant)| json!({
                "due_date": self.dans(*jours), "amount_minor": montant,
            })).collect::<Vec<_>>(),
        })
    }

    async fn echelonner_avec(
        &self,
        compte: &Compte,
        vue: &Value,
        echeances: &[(i64, i64)],
        cle: &str,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler_avec(
                "POST",
                &format!("{FACTURES}/{}/payment-plan", id(vue)),
                compte,
                Some(self.saisie_echeancier(vue, echeances)),
                &[("Idempotency-Key", cle)],
            )
            .await
    }

    async fn echelonner(&self, vue: &Value, echeances: &[(i64, i64)]) -> (StatusCode, Value) {
        self.echelonner_avec(&self.comptable, vue, echeances, &Uuid::now_v7().to_string())
            .await
    }

    /// Échéancier accordé sur l'état actuel de la facture.
    pub async fn echeancier(&self, facture: &Value, echeances: &[(i64, i64)]) -> Value {
        let vue = self.relire(facture).await;
        let (statut, accorde) = self.echelonner(&vue, echeances).await;
        assert_eq!(statut, StatusCode::CREATED, "{accorde}");
        accorde
    }

    pub async fn retirer_echeancier(&self, compte: &Compte, vue: &Value) -> (StatusCode, Value) {
        self.banc
            .appeler(
                "DELETE",
                &format!("{FACTURES}/{}/payment-plan", id(vue)),
                compte,
                Some(json!({ "reason": "Situation rétablie", "version": vue["version"] })),
            )
            .await
    }

    /// Échéances relues par l'API. Leur reste à payer est toujours celui de la
    /// facture : l'échéancier ne réclame ni plus, ni moins que la dette.
    async fn etat(&self, facture: &Value) -> Etat {
        let vue = self.relire(facture).await;
        let echeances = &vue["installments"];
        assert_eq!(
            somme(echeances, "amount_minor") - somme(echeances, "paid_minor"),
            vue["balance_minor"].as_i64().expect("solde"),
            "{vue}"
        );
        echeances
            .as_array()
            .expect("échéances")
            .iter()
            .map(|e| {
                let jour: chrono::NaiveDate =
                    e["due_date"].as_str().expect("date").parse().expect("date");
                let entier = |champ: &str| e[champ].as_i64().expect("entier");
                (
                    entier("sequence"),
                    (jour - self.jour).num_days(),
                    entier("amount_minor"),
                    entier("paid_minor"),
                )
            })
            .collect()
    }

    /// Textes de la facture imprimée.
    async fn imprimer(&self, facture: &Value) -> String {
        let chemin = format!("{FACTURES}/{}/pdf", id(facture));
        let (statut, _, octets) = self
            .banc
            .appeler_brut("GET", &chemin, Some(&self.comptable), None, &[])
            .await;
        assert_eq!(statut, StatusCode::OK);
        socle::banc::textes_du_pdf(&octets).join(" ")
    }

    /// Annule le paiement de ce montant comme le fait la caisse.
    async fn annuler_paiement(&self, facture: &Value, montant: i64) {
        sqlx::query(
            "WITH annule AS (
                 UPDATE payments SET status = 'reversed', reversed_at = now(), reversed_by = $2,
                        reversal_reason = 'Billets refusés'
                  WHERE tenant_id = $1 AND amount_minor = $3 RETURNING id)
             UPDATE payment_allocations a SET reversed_at = now()
               FROM annule WHERE a.tenant_id = $1 AND a.payment_id = annule.id
                AND a.reversed_at IS NULL",
        )
        .bind(self.banc.tenant)
        .bind(self.comptable.user_id)
        .bind(montant)
        .execute(&self.banc.admin)
        .await
        .expect("annulation");
        sqlx::query("SELECT finance_recalculer_facture($1, $2)")
            .bind(self.banc.tenant)
            .bind(id(facture))
            .execute(&self.banc.admin)
            .await
            .expect("recalcul");
    }

    /// `(en vigueur, clos)` pour tout l'établissement.
    async fn echeanciers_gardes(&self) -> (i64, i64) {
        sqlx::query_as(
            "SELECT count(*) FILTER (WHERE ended_at IS NULL),
                    count(*) FILTER (WHERE ended_at IS NOT NULL)
             FROM payment_plans WHERE tenant_id = $1",
        )
        .bind(self.banc.tenant)
        .fetch_one(&self.banc.admin)
        .await
        .expect("échéanciers")
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_echeancier_repartit_exactement_le_reste_a_payer() {
    let c = contexte().await;
    let aline = c.ecole.eleves_a[0].id;
    // 100,01 dollars en deux tranches, la première déjà passée et payée à moitié.
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 5_001), (60, 5_000)]))
        .await;
    let facture = c.facture_ancienne(aline).await;
    c.encaisser(&facture, 3_334).await;
    let avant = c.relire(&facture).await;
    assert_eq!(
        (&avant["overdue_minor"], &avant["payment_plan"]),
        (&json!(1_667), &Value::Null)
    );

    // Un centime de plus ou de moins que le reste à payer : refusé.
    for total in [6_666, 6_668] {
        let refus = refuse(
            c.echelonner(&avant, &[(20, 2_000), (50, total - 2_000)])
                .await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "PAYMENT_PLAN_AMOUNT",
        );
        assert_eq!(
            refus["data"],
            json!({ "balance_minor": 6_667, "currency": "USD" })
        );
    }
    let (statut, accorde) = c
        .echelonner(&avant, &[(20, 2_223), (50, 2_222), (81, 2_222)])
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{accorde}");
    assert_eq!(
        c.etat(&facture).await,
        [(1, 20, 2_223, 0), (2, 50, 2_222, 0), (3, 81, 2_222, 0)]
    );
    // La facture émise ne change pas ; ses dates suivent l'échéancier.
    for champ in [
        "total_minor",
        "paid_minor",
        "balance_minor",
        "status",
        "lines",
    ] {
        assert_eq!(accorde[champ], avant[champ], "{champ}");
    }
    assert_eq!(accorde["next_due_date"], json!(c.dans(20)));
    assert_eq!(accorde["due_date"], json!(c.dans(81)));
    assert_eq!(accorde["overdue"], false);
    let decision = &accorde["payment_plan"];
    assert_eq!(
        (
            &decision["amount_minor"],
            &decision["reason"],
            &decision["granted_by"]["user_id"],
        ),
        (
            &json!(6_667),
            &json!("Perte d'emploi du père"),
            &json!(c.comptable.user_id),
        )
    );
    assert!(decision["granted_at"].is_string());

    let (avant_audit, apres_audit): (Value, Value) = sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'payment_plan.granted'",
    )
    .bind(c.banc.tenant)
    .fetch_one(&c.banc.admin)
    .await
    .expect("audit");
    assert_eq!(taille(&avant_audit["installments"]), 2);
    assert_eq!(taille(&apres_audit["installments"]), 3);
    assert_eq!(
        (&apres_audit["invoice_id"], &apres_audit["reason"]),
        (&json!(id(&facture)), &json!("Perte d'emploi du père"))
    );

    // La famille est prévenue, sans montant dans le message.
    let avis = c.banc.notifications(&c.ecole.parent, AVIS).await;
    assert_eq!(avis.len(), 1, "{avis:?}");
    let (texte, lien, donnees) = &avis[0];
    assert!(
        texte.contains("3 échéances")
            && !["USD", "22,23", "66,67"].iter().any(|m| texte.contains(m)),
        "{texte}"
    );
    assert_eq!(
        lien.as_deref(),
        Some(format!("/famille/{aline}?onglet=paiements").as_str())
    );
    assert_eq!(
        donnees,
        &json!({ "invoice_id": id(&facture), "student_id": aline })
    );
    for compte in [&c.ecole.eleve, &c.comptable, &c.banc.directeur] {
        assert!(c.banc.notifications(compte, AVIS).await.is_empty());
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_paiement_regle_les_echeances_dans_l_ordre_et_un_avoir_baisse_les_dernieres() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_001).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    // Ni ce paiement, ni cet avoir n'entrent dans l'échéancier : ils le précèdent.
    c.encaisser(&facture, 3_001).await;
    c.avoir(&facture, 333).await;
    c.echeancier(&facture, &[(20, 2_223), (50, 2_222), (81, 2_222)])
        .await;

    c.encaisser(&facture, 3_000).await;
    assert_eq!(
        c.etat(&facture).await,
        [
            (1, 20, 2_223, 2_223),
            (2, 50, 2_222, 777),
            (3, 81, 2_222, 0)
        ]
    );
    let vue = c.avoir(&facture, 1_000).await;
    assert_eq!(
        c.etat(&facture).await,
        [
            (1, 20, 2_223, 2_223),
            (2, 50, 2_222, 777),
            (3, 81, 1_222, 0)
        ]
    );
    assert_eq!(vue["next_due_date"], json!(c.dans(50)));
    // La dernière échéance disparaît, celle d'avant baisse à son tour.
    let vue = c.avoir(&facture, 1_500).await;
    assert_eq!(
        c.etat(&facture).await,
        [(1, 20, 2_223, 2_223), (2, 50, 1_944, 777)]
    );
    assert_eq!(vue["due_date"], json!(c.dans(50)));

    // Annuler un paiement rouvre les échéances qu'il réglait.
    c.annuler_paiement(&facture, 3_000).await;
    assert_eq!(
        c.etat(&facture).await,
        [(1, 20, 2_223, 0), (2, 50, 1_944, 0)]
    );

    // Un avoir plus grand que le reste à payer solde tout, sans rien réclamer.
    c.encaisser(&facture, 4_000).await;
    assert_eq!(
        c.etat(&facture).await,
        [(1, 20, 2_223, 2_223), (2, 50, 1_944, 1_777)]
    );
    let soldee = c.avoir(&facture, 2_000).await;
    assert_eq!(
        (&soldee["status"], &soldee["balance_minor"]),
        (&json!("paid"), &json!(0))
    );
    assert_eq!(
        c.etat(&facture).await,
        [(1, 20, 2_167, 2_167)],
        "4 500 d'avoirs sur 6 667 laissent 2 167"
    );
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn annuler_un_paiement_d_avant_l_echeancier_rend_la_somme_due_a_part() {
    let c = contexte().await;
    c.frais_simple("MIN", "CDF", 100_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.encaisser(&facture, 33_333).await;
    c.echeancier(&facture, &[(10, 22_223), (40, 22_222), (70, 22_222)])
        .await;
    c.annuler_paiement(&facture, 33_333).await;
    assert_eq!(
        c.etat(&facture).await,
        [
            (0, 10, 33_333, 0),
            (1, 10, 22_223, 0),
            (2, 40, 22_222, 0),
            (3, 70, 22_222, 0),
        ],
        "ce qui a été accordé ne change pas"
    );
    let vue = c.relire(&facture).await;
    assert_eq!(vue["installments"][0]["label"], "À régler de nouveau");

    // Le prochain paiement la règle d'abord.
    c.encaisser(&facture, 40_000).await;
    assert_eq!(
        c.etat(&facture).await,
        [
            (1, 10, 22_223, 6_667),
            (2, 40, 22_222, 0),
            (3, 70, 22_222, 0),
        ]
    );
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_avoir_plus_grand_que_l_echeancier_l_efface_sans_cacher_de_dette() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_001).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.encaisser(&facture, 3_334).await;
    c.echeancier(&facture, &[(20, 3_334), (50, 3_333)]).await;
    // 8 000 d'avoir sur 6 667 échelonnés : 1 333 déjà payés sont rendus.
    let soldee = c.avoir(&facture, 8_000).await;
    assert_eq!(soldee["status"], "paid");
    assert!(c.etat(&facture).await.is_empty());
    // Le paiement d'avant l'accord est annulé : ce qu'il couvrait encore est dû.
    c.annuler_paiement(&facture, 3_334).await;
    assert_eq!(c.etat(&facture).await, [(0, 20, 2_001, 0)]);
    c.encaisser(&facture, 2_001).await;
    assert!(c.etat(&facture).await.is_empty());
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_listes_les_soldes_et_la_facture_imprimee_suivent_l_echeancier() {
    let c = contexte().await;
    let aline = c.ecole.eleves_a[0].id;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    let facture = c.facture_ancienne(aline).await;
    let retards = async || {
        let (_, liste) = c
            .lire(&format!("{FACTURES}?overdue=true"), &c.comptable)
            .await;
        let (_, soldes) = c
            .lire(&format!("{SOLDES}?overdue=true"), &c.comptable)
            .await;
        let (_, synthese) = c.lire(&format!("{SOLDES}/overview"), &c.comptable).await;
        let (_, releve) = c
            .lire(&format!("{SOLDES}/students/{aline}"), &c.comptable)
            .await;
        (
            liste["total"].clone(),
            soldes["total"].clone(),
            synthese["currency_totals"][0]["overdue_minor"].clone(),
            releve["currency_totals"][0]["overdue_minor"].clone(),
            releve["invoices"][0]["next_due_date"].clone(),
        )
    };
    assert_eq!(
        retards().await,
        (
            json!(1),
            json!(1),
            json!(6_000),
            json!(6_000),
            json!(c.dans(-10))
        )
    );
    let accorde = c.echeancier(&facture, &[(15, 3_333), (45, 6_667)]).await;
    assert_eq!(
        retards().await,
        (json!(0), json!(0), json!(0), json!(0), json!(c.dans(15)))
    );
    let (_, liste) = c.lire(FACTURES, &c.comptable).await;
    assert_eq!(
        (
            &liste["items"][0]["next_due_date"],
            &liste["items"][0]["due_date"]
        ),
        (&json!(c.dans(15)), &json!(c.dans(45)))
    );

    let textes = c.imprimer(&facture).await;
    assert!(textes.contains("Échéancier accordé pour"), "{textes}");
    for (jours, present) in [(15, true), (45, true), (90, false), (-10, false)] {
        let jour = c.dans(jours).format("%d/%m/%Y").to_string();
        assert_eq!(textes.contains(&jour), present, "{jour} : {textes}");
    }

    // Retiré, il laisse revenir les échéances des frais, retard compris.
    let (statut, rendue) = c.retirer_echeancier(&c.comptable, &accorde).await;
    assert_eq!(statut, StatusCode::OK, "{rendue}");
    assert_eq!(rendue["payment_plan"], Value::Null);
    assert_eq!(
        c.etat(&facture).await,
        [(1, -10, 6_000, 0), (2, 90, 4_000, 0)]
    );
    assert_eq!(retards().await.2, json!(6_000));
    assert_eq!(c.banc.audits("payment_plan.removed").await, 1);
    let avis = c.banc.notifications(&c.ecole.parent, AVIS).await;
    assert_eq!(avis.len(), 2, "{avis:?}");
    let (statut, corps) = c.retirer_echeancier(&c.comptable, &rendue).await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn soldee_la_facture_imprimee_garde_la_derniere_date_accordee() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_001).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.echeancier(&facture, &[(10, 5_001), (75, 5_000)]).await;
    c.encaisser(&facture, 10_001).await;
    let textes = c.imprimer(&facture).await;
    // Le trentième jour est l'échéance des frais, remplacée par l'accord.
    for (jours, present) in [(10, true), (75, true), (30, false)] {
        let jour = c.dans(jours).format("%d/%m/%Y").to_string();
        assert_eq!(textes.contains(&jour), present, "{jour} : {textes}");
    }
    // Un avoir du total efface toutes les échéances : la date des frais, que
    // l'accord a remplacée, ne revient pas pour autant.
    c.avoir(&facture, 10_001).await;
    let textes = c.imprimer(&facture).await;
    assert!(!textes.contains("À régler au plus tard"), "{textes}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_brouillon_annulee_ou_soldee_ne_recoit_pas_d_echeancier() {
    let c = contexte().await;
    let [aline, benoit, ..] = &c.ecole.eleves_a[..] else {
        panic!("deux élèves attendus");
    };
    c.frais_simple("MIN", "USD", 10_000).await;
    let dates = [(10, 5_000), (40, 5_000)];

    let (_, brouillon) = c
        .facturer(FACTURES, json!({ "student_id": aline.id }))
        .await;
    refuse(
        c.echelonner(&brouillon, &dates).await,
        StatusCode::CONFLICT,
        "INVOICE_NOT_ISSUED",
    );
    let (statut, emise) = c
        .poster(
            &format!("{FACTURES}/{}/issue", id(&brouillon)),
            &c.comptable,
            json!({}),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{emise}");
    c.echeancier(&emise, &dates).await;

    // L'annulation clôt aussi l'échéancier.
    let (statut, annulee) = c
        .poster(
            &format!("{FACTURES}/{}/void", id(&emise)),
            &c.comptable,
            json!({ "reason": "Émise par erreur" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{annulee}");
    assert_eq!(annulee["payment_plan"], Value::Null);
    assert_eq!(c.echeanciers_gardes().await, (0, 1));
    refuse(
        c.echelonner(&annulee, &dates).await,
        StatusCode::CONFLICT,
        "INVOICE_NOT_ISSUED",
    );

    let facture = c.facture_emise(benoit.id).await;
    c.encaisser(&facture, 10_000).await;
    let soldee = c.relire(&facture).await;
    refuse(
        c.echelonner(&soldee, &dates).await,
        StatusCode::CONFLICT,
        "INVOICE_ALREADY_PAID",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_a_vingt_quatre_dates_croissantes_a_partir_d_aujourd_hui() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let vingt_cinq: Vec<(i64, i64)> = (1..=25).map(|n| (n, 400)).collect();
    for echeances in [
        &[(10, 10_000)][..],
        &vingt_cinq[..],
        &[(-1, 5_000), (30, 5_000)][..],
        &[(30, 5_000), (30, 5_000)][..],
        &[(30, 5_000), (10, 5_000)][..],
        &[(10, 0), (30, 10_000)][..],
        &[(10, -1), (30, 10_001)][..],
        &[(10, 5_000), (70_000, 5_000)][..],
    ] {
        let refus = refuse(
            c.echelonner(&facture, echeances).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        );
        assert!(
            refus["details"][0]
                .as_str()
                .expect("détail")
                .starts_with("installments : "),
            "{refus}"
        );
    }
    let mut sans_motif = c.saisie_echeancier(&facture, &[(10, 5_000), (30, 5_000)]);
    sans_motif["reason"] = json!("  ");
    let (statut, refus) = c
        .facturer(
            &format!("{FACTURES}/{}/payment-plan", id(&facture)),
            sans_motif,
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
    assert_eq!(c.echeanciers_gardes().await, (0, 0));

    // Aujourd'hui et vingt-quatre dates conviennent.
    let vingt_quatre: Vec<(i64, i64)> = (0..24)
        .map(|n| (n * 30, if n == 0 { 432 } else { 416 }))
        .collect();
    let accorde = c.echeancier(&facture, &vingt_quatre).await;
    assert_eq!(taille(&accorde["installments"]), 24);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_nouvel_echeancier_remplace_l_ancien_qui_reste_garde() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let cle = Uuid::now_v7().to_string();
    let dates = [(10, 5_000), (40, 5_000)];
    let (statut, premier) = c
        .echelonner_avec(&c.comptable, &facture, &dates, &cle)
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{premier}");
    // Le même envoi rejoue la réponse sans second échéancier ni second avis.
    let rejoue = c
        .echelonner_avec(&c.comptable, &facture, &dates, &cle)
        .await;
    assert_eq!(rejoue, (StatusCode::CREATED, premier.clone()));
    assert_eq!(c.echeanciers_gardes().await, (1, 0));
    assert_eq!(c.banc.notifications(&c.ecole.parent, AVIS).await.len(), 1);
    // Un écran resté ouvert sur l'état d'avant est refusé.
    refuse(
        c.echelonner(&facture, &dates).await,
        StatusCode::CONFLICT,
        "VERSION_CONFLICT",
    );
    refuse(
        c.retirer_echeancier(&c.comptable, &facture).await,
        StatusCode::CONFLICT,
        "VERSION_CONFLICT",
    );

    // Ni le rejeu, ni les refus n'ont laissé de décision au journal.
    assert_eq!(c.banc.audits("payment_plan.granted").await, 1);

    // De deux décisions simultanées, une seule passe.
    let (un, deux) = tokio::join!(
        c.echelonner(&premier, &[(5, 1_000), (15, 9_000)]),
        c.echelonner(&premier, &[(5, 9_000), (15, 1_000)]),
    );
    let mut statuts = [un.0, deux.0];
    statuts.sort();
    assert_eq!(statuts, [StatusCode::CREATED, StatusCode::CONFLICT]);
    assert_eq!(c.echeanciers_gardes().await, (1, 1));
    assert_eq!(c.etat(&facture).await.len(), 2);

    // Ni l'échéancier clos, ni ses échéances ne se réécrivent, même en base.
    for force in [
        "UPDATE payment_plans SET end_reason = 'autre' WHERE tenant_id = $1 AND ended_at IS NOT NULL",
        "UPDATE payment_plans SET amount_minor = 1 WHERE tenant_id = $1",
        "DELETE FROM payment_plans WHERE tenant_id = $1",
        "UPDATE payment_plan_installments SET amount_minor = 1 WHERE tenant_id = $1",
    ] {
        let essai = sqlx::query(force)
            .bind(c.banc.tenant)
            .execute(&c.banc.admin)
            .await;
        assert!(essai.is_err(), "{force}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seul_qui_gere_les_frais_de_l_eleve_accorde_un_echeancier() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let dates = [(10, 5_000), (40, 5_000)];
    let cle = || Uuid::now_v7().to_string();
    let limite = c.comptable_limite().await;
    let (_, voisin) = c.banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&c.ecole.parent, StatusCode::FORBIDDEN),
        (&c.ecole.eleve, StatusCode::FORBIDDEN),
        (&limite, StatusCode::NOT_FOUND),
        (&voisin, StatusCode::NOT_FOUND),
    ] {
        let (statut, corps) = c.echelonner_avec(compte, &facture, &dates, &cle()).await;
        assert_eq!(statut, attendu, "{corps}");
        let (statut, corps) = c.retirer_echeancier(compte, &facture).await;
        assert_eq!(statut, attendu, "{corps}");
    }
    let sans_cle = c
        .banc
        .appeler(
            "POST",
            &format!("{FACTURES}/{}/payment-plan", id(&facture)),
            &c.comptable,
            Some(c.saisie_echeancier(&facture, &dates)),
        )
        .await;
    assert_eq!(sans_cle.0, StatusCode::BAD_REQUEST);
    assert_eq!(c.echeanciers_gardes().await, (0, 0));

    // Le parent lit l'échéancier et son motif, pas l'auteur ; un autre parent, rien.
    c.echeancier(&facture, &dates).await;
    let chemin = format!("{FACTURES}/{}", id(&facture));
    let (statut, famille) = c.lire(&chemin, &c.ecole.parent).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(famille["payment_plan"]["reason"], "Perte d'emploi du père");
    assert!(famille["payment_plan"].get("granted_by").is_none());
    assert_eq!(taille(&famille["installments"]), 2);
    let autre_parent = c.banc.compte("PARENT").await;
    let (statut, _) = c.lire(&chemin, &autre_parent).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_echeances_en_vigueur_ne_sortent_pas_de_l_etablissement() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.facture_emise(c.ecole.eleves_a[1].id).await;
    c.echeancier(&facture, &[(10, 5_000), (40, 5_000)]).await;
    let (voisin, _) = c.banc.autre_etablissement().await;
    let pool = c.banc.etat.pool();
    let compter = async |tenant: Uuid| -> i64 {
        let mut tx = pool.begin().await.expect("transaction");
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .expect("contexte");
        sqlx::query_scalar("SELECT count(*) FROM echeances_en_vigueur")
            .fetch_one(&mut *tx)
            .await
            .expect("lecture")
    };
    // Deux échéances accordées, et celle des frais de l'autre élève.
    assert_eq!(compter(c.banc.tenant).await, 3);
    assert_eq!(compter(voisin).await, 0);
    let sans_contexte = sqlx::query("SELECT 1 FROM echeances_en_vigueur LIMIT 1")
        .fetch_optional(pool)
        .await;
    assert!(sans_contexte.is_err(), "lisible sans contexte");
}
