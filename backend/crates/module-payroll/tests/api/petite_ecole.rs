//! Une école sans trois personnes pour la paie (BR-PAY-05) : l'auteur verse avec un
//! motif, inscrit au journal et signalé au propriétaire ; il n'approuve jamais.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::outils::{CYCLES, MOTIF_BANCAIRE, Paie, uuid};

const AVIS: &str = "payroll.paid_by_author";
const MOTIF: &str = "Une seule comptable, et la propriétaire approuve";

/// Il ne reste que la propriétaire et la comptable.
async fn petite_ecole() -> Paie {
    let paie = Paie::nouvelle().await;
    for compte in [&paie.directeur, &paie.payeuse] {
        sqlx::query("UPDATE tenant_memberships SET status = 'suspended' WHERE id = $1")
            .bind(compte.membership_id)
            .execute(&paie.banc.admin)
            .await
            .expect("départ");
    }
    paie
}

async fn verser(
    paie: &Paie,
    cycle: Uuid,
    compte: &Compte,
    motif: Option<&str>,
) -> (StatusCode, Value) {
    let mut corps = paie.versement(cycle).await;
    corps["exception_reason"] = json!(motif);
    let cle = Uuid::now_v7().to_string();
    paie.verser_avec(cycle, compte, corps, &cle).await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn faute_de_troisieme_personne_l_auteur_verse_avec_un_motif_signale_au_proprietaire() {
    let paie = petite_ecole().await;
    paie.salarie("Kabila", 40_000).await;
    let proprietaire = &paie.banc.directeur;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    let (statut, corps) = paie.approuver_par(cycle, proprietaire).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    // L'écran sait d'avance qu'un motif sera demandé.
    let chemin = format!("{CYCLES}/{cycle}");
    let action = &paie.voir(&chemin).await["actions"]["pay"];
    assert_eq!(
        (&action["allowed"], &action["exception"], &action["reason"]),
        (&json!(true), &json!(true), &Value::Null)
    );
    for motif in [None, Some("  "), Some("court")] {
        let (statut, corps) = verser(&paie, cycle, &paie.comptable, motif).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
        assert!(
            corps["details"].to_string().contains("exception_reason"),
            "{corps}"
        );
    }
    // L'approbatrice, elle, ne verse pas ce qu'elle a approuvé.
    let (statut, corps) = verser(&paie, cycle, proprietaire, Some(MOTIF)).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES"))
    );
    assert!(paie.banc.notifications(proprietaire, AVIS).await.is_empty());

    let (statut, corps) = verser(&paie, cycle, &paie.comptable, Some(MOTIF)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "paid");
    assert_eq!(corps["payment_exception_reason"], MOTIF);
    assert_eq!(corps["paid_by"], corps["created_by"]);
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events WHERE tenant_id = $1 AND action = 'payroll.run_paid'",
    )
    .bind(paie.banc.tenant)
    .fetch_one(&paie.banc.admin)
    .await
    .expect("audit");
    assert_eq!(trace["exception_reason"], MOTIF);
    let avis = paie.banc.notifications(proprietaire, AVIS).await;
    assert_eq!(avis.len(), 1);
    let (texte, lien, _) = &avis[0];
    assert_eq!(lien.as_deref(), Some(&*format!("/personnel/paie/{cycle}")));
    assert!(
        !texte.contains("Kabila") && !texte.contains(MOTIF) && !texte.contains("400"),
        "ni nom, ni motif, ni montant : {texte}"
    );

    // Un virement revenu se note, puis se verse de nouveau, avec un motif lui aussi.
    let fiche = paie.fiches(cycle).await[0];
    let cle = Uuid::now_v7().to_string();
    let retour = json!({ "reason": MOTIF_BANCAIRE });
    let (statut, corps) = paie
        .sur_la_fiche(fiche, "payment/fail", &paie.comptable, retour, &cle)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        paie.voir(&chemin).await["actions"]["pay_payslip"]["exception"],
        true
    );
    let mut versement = json!({ "payment_method_id": paie.mode, "reference": "VIR-2026-0090" });
    let sans = paie
        .sur_la_fiche(
            fiche,
            "payment",
            &paie.comptable,
            versement.clone(),
            &Uuid::now_v7().to_string(),
        )
        .await;
    assert_eq!(
        (sans.0, &sans.1["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("PAYROLL_PAYER_IS_AUTHOR")
        )
    );
    versement["exception_reason"] = json!(MOTIF);
    let (statut, corps) = paie
        .sur_la_fiche(
            fiche,
            "payment",
            &paie.comptable,
            versement,
            &Uuid::now_v7().to_string(),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["payments"][0]["exception_reason"], MOTIF);
    assert_eq!(paie.banc.notifications(proprietaire, AVIS).await.len(), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_auteur_n_approuve_jamais_sa_paie_meme_dans_une_petite_ecole() {
    let paie = petite_ecole().await;
    paie.salarie("Kabila", 40_000).await;
    let proprietaire = &paie.banc.directeur;
    let (statut, corps) = paie.poster(CYCLES, proprietaire, paie.mois()).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let cycle = uuid(&corps["id"]);
    let chemin = format!("{CYCLES}/{cycle}/calculate");
    let (statut, _) = paie.poster(&chemin, proprietaire, json!({})).await;
    assert_eq!(statut, StatusCode::OK);
    let motif = json!({
        "version": paie.version(cycle).await, "exception_reason": MOTIF,
    });
    let (statut, corps) = paie
        .poster(&format!("{CYCLES}/{cycle}/approve"), proprietaire, motif)
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn trois_personnes_habilitees_ferment_la_derogation() {
    // La direction approuve, une seconde comptable verse : personne ne déroge.
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let action = paie.voir(&format!("{CYCLES}/{cycle}")).await["actions"]["pay"].clone();
    assert_eq!(
        (&action["allowed"], &action["exception"]),
        (&json!(false), &json!(false))
    );
    let (statut, corps) = verser(&paie, cycle, &paie.comptable, Some(MOTIF)).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES"))
    );
    assert_eq!(
        paie.voir(&format!("{CYCLES}/{cycle}")).await["status"],
        "approved"
    );
    // La base refuse aussi l'auteur qui verse sans motif.
    let direct = sqlx::query(
        "UPDATE payroll_runs SET status = 'paid', paid_by = created_by, paid_at = now()
         WHERE id = $1",
    )
    .bind(cycle)
    .execute(&paie.banc.admin)
    .await;
    assert!(direct.is_err());
    // Sans la seconde comptable, la propriétaire peut encore verser : trois personnes.
    sqlx::query("UPDATE tenant_memberships SET status = 'suspended' WHERE id = $1")
        .bind(paie.payeuse.membership_id)
        .execute(&paie.banc.admin)
        .await
        .expect("départ");
    let (statut, _) = verser(&paie, cycle, &paie.comptable, Some(MOTIF)).await;
    assert_eq!(statut, StatusCode::CONFLICT);
    let (statut, corps) = verser(&paie, cycle, &paie.banc.directeur, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

/// Propriétaire, directeur, comptable : si la propriétaire approuvait, plus personne ne
/// pourrait verser la paie de la comptable.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_seule_personne_qui_peut_verser_laisse_une_autre_approuver() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let proprietaire = &paie.banc.directeur;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    let chemin = format!("{CYCLES}/{cycle}");
    // Une seconde comptable peut verser : la propriétaire approuve si elle veut.
    let (_, corps) = paie.lire(&chemin, proprietaire).await;
    assert_eq!(corps["actions"]["approve"]["allowed"], true);

    sqlx::query("UPDATE tenant_memberships SET status = 'suspended' WHERE id = $1")
        .bind(paie.payeuse.membership_id)
        .execute(&paie.banc.admin)
        .await
        .expect("départ");
    let (_, corps) = paie.lire(&chemin, proprietaire).await;
    let action = &corps["actions"]["approve"];
    assert_eq!(action["allowed"], false);
    assert!(
        action["reason"]
            .as_str()
            .is_some_and(|raison| raison.contains("laissez une autre personne l'approuver")),
        "dit avant le bouton : {action}"
    );
    let (statut, corps) = paie.approuver_par(cycle, proprietaire).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES"))
    );
    // Le directeur approuve, elle verse : trois personnes, sans exception.
    paie.approuver(cycle).await;
    let (statut, corps) = verser(&paie, cycle, proprietaire, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["payment_exception_reason"], Value::Null);
}
