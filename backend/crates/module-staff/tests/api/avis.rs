//! US-16-02 : l'enseignant apprend ses changements d'affectation, et les
//! gestionnaires les contrats qui arrivent à leur terme.

use axum::http::StatusCode;
use chrono::{Days, NaiveDate, Utc};
use module_staff::signaler_contrats;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::outils::{banc, employe, employe_de, id, limiter, refuser, reussir, type_contrat};

const AFFECTATION: &str = "assignment.changed";
const TERME: &str = "contract.expiring";

async fn textes(banc: &Banc, compte: &Compte, type_code: &str) -> Vec<String> {
    banc.notifications(compte, type_code)
        .await
        .into_iter()
        .map(|(texte, ..)| texte)
        .collect()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_enseignant_apprend_ce_qu_il_recoit_et_ce_qu_il_quitte() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let (grace, henri) = (&ecole.enseignant, &ecole.enseignant_b);
    let titulariat = "/assignments/homeroom";
    let saisie = json!({
        "class_id": ecole.classe_b, "teacher_id": ecole.enseignant_id, "start_date": "2026-11-02",
    });
    let designe = reussir(&banc, &banc.directeur, "POST", titulariat, saisie.clone()).await;
    let recues = banc.notifications(grace, AFFECTATION).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    assert!(
        recues[0].0.ends_with(
            "Vous êtes titulaire de la classe 1re Électronique B à partir du 02/11/2026."
        ),
        "{}",
        recues[0].0
    );
    assert_eq!(
        recues[0].1.as_deref(),
        Some(format!("/scolarite/classes/{}", ecole.classe_b).as_str())
    );
    let quittees = textes(&banc, henri, AFFECTATION).await;
    assert_eq!(quittees.len(), 1, "{quittees:?}");
    assert!(
        quittees[0].ends_with(
            "Vous n'êtes plus titulaire de la classe 1re Électronique B après le 01/11/2026."
        ),
        "{}",
        quittees[0]
    );
    // Un renvoi refusé ne prévient personne de plus.
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        titulariat,
        saisie,
        (StatusCode::CONFLICT, "ALREADY_ASSIGNED"),
    )
    .await;
    assert_eq!(textes(&banc, grace, AFFECTATION).await.len(), 1);

    // Un cours repris à un collègue, puis terminé.
    let cours = reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/assignments/courses",
        json!({ "class_subject_id": ecole.cours_a[2], "teacher_id": ecole.enseignant_id }),
    )
    .await;
    let matiere = cours["subject"]["name"].as_str().expect("matière");
    let quittees = textes(&banc, henri, AFFECTATION).await;
    assert_eq!(quittees.len(), 2, "{quittees:?}");
    assert!(
        quittees[1].contains(matiere) && quittees[1].contains("ne vous est plus confié"),
        "{}",
        quittees[1]
    );
    for (chemin, affectation) in [("courses", &cours), ("homeroom", &designe)] {
        reussir(
            &banc,
            &banc.directeur,
            "POST",
            &format!("/assignments/{chemin}/{}/end", id(affectation)),
            json!({}),
        )
        .await;
    }
    let recues = textes(&banc, grace, AFFECTATION).await;
    assert_eq!(recues.len(), 4, "{recues:?}");
    assert!(recues[1].contains("vous est confié"), "{}", recues[1]);
    assert!(
        recues[2].contains("ne vous est plus confié"),
        "{}",
        recues[2]
    );
    assert!(recues[3].contains("n'êtes plus titulaire"), "{}", recues[3]);
    assert!(
        textes(&banc, &banc.directeur, AFFECTATION).await.is_empty(),
        "l'auteur n'est pas prévenu"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_fin_d_un_contrat_annonce_le_retrait_de_tous_les_cours_en_un_message() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let cdd = type_contrat(&banc, "CDD").await;
    let grace = employe_de(&banc, &ecole.enseignant).await;
    let contrat = creer_contrat(&banc, grace, cdd, "2024-09-02", Some("2027-07-02")).await;
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/contracts/{}/end", id(&contrat)),
        json!({
            "end_date": "2026-12-01", "reason": "Accord des parties",
            "version": contrat["version"],
        }),
    )
    .await;
    let recues = textes(&banc, &ecole.enseignant, AFFECTATION).await;
    assert_eq!(
        recues.len(),
        1,
        "deux cours et un titulariat, un seul message : {recues:?}"
    );
    assert!(recues[0].contains("01/12/2026"), "{}", recues[0]);
    assert!(!recues[0].contains("Accord des parties"), "{}", recues[0]);
}

/// La tâche parcourt tous les établissements de la base d'essai : ces tests
/// passent l'un après l'autre.
static PASSAGE: Mutex<()> = Mutex::const_new(());

/// Deux workers en même temps, puis un redémarrage : comme en production.
async fn passer_les_echeances(banc: &Banc) {
    let base = &banc.etat.tenant_db;
    let (un, deux) = tokio::join!(signaler_contrats(base), signaler_contrats(base));
    un.expect("premier worker");
    deux.expect("second worker");
    signaler_contrats(base).await.expect("reprise");
}

fn dans(jours: u64) -> NaiveDate {
    Utc::now().date_naive() + Days::new(jours)
}

/// Contrat en vigueur dès sa création.
async fn creer_contrat(
    banc: &Banc,
    employe: Uuid,
    type_contrat: Uuid,
    debut: &str,
    fin: Option<&str>,
) -> Value {
    reussir(
        banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/contracts"),
        json!({
            "contract_type_id": type_contrat, "start_date": debut, "end_date": fin,
            "weekly_hours": 18, "base_salary_minor": 40000, "currency": "USD", "activate": true,
        }),
    )
    .await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_contrat_proche_de_son_terme_est_signale_une_fois_aux_gestionnaires() {
    let _seul = PASSAGE.lock().await;
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let (directeur, comptable) = (
        banc.compte("DIRECTEUR").await,
        banc.compte("COMPTABLE").await,
    );
    let limite = banc.compte("DIRECTEUR").await;
    limiter(&banc, &limite, ecole.classe_a).await;
    let cdd = type_contrat(&banc, "CDD").await;
    let grace = employe_de(&banc, &ecole.enseignant).await;
    let fin = dans(30).to_string();
    let contrat = creer_contrat(&banc, grace, cdd, "2025-01-01", Some(&fin)).await;
    passer_les_echeances(&banc).await;

    for gestionnaire in [&banc.directeur, &directeur] {
        let recues = banc.notifications(gestionnaire, TERME).await;
        assert_eq!(recues.len(), 1, "{recues:?}");
        let (texte, lien, donnees) = &recues[0];
        assert!(
            texte.contains(&dans(30).format("%d/%m/%Y").to_string()),
            "{texte}"
        );
        // Le message peut partir par e-mail : ni nom, ni salaire.
        assert!(
            !texte.contains("Kalala") && !texte.contains("400"),
            "{texte}"
        );
        assert_eq!(
            lien.as_deref(),
            Some(format!("/personnel/{grace}").as_str())
        );
        assert_eq!(donnees["contract_id"], json!(id(&contrat)));
    }
    // Ni celui qui ne fait que lire les contrats, ni un rôle limité à une
    // classe, ni l'employé lui-même.
    for autre in [&comptable, &limite, &ecole.enseignant] {
        assert!(textes(&banc, autre, TERME).await.is_empty());
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seuls_les_contrats_sans_suite_et_proches_sont_signales() {
    let _seul = PASSAGE.lock().await;
    let banc = banc().await;
    let cdd = type_contrat(&banc, "CDD").await;
    let mut employes = Vec::new();
    for prenom in ["Suivi", "Lointain", "Passé", "Premier", "Second"] {
        employes.push(id(&employe(&banc, "Kasongo", prenom, "Gardien").await));
    }
    let [suivi, lointain, passe, premier, second] = employes[..] else {
        panic!("cinq employés");
    };
    let (proche, suite) = (dans(20).to_string(), dans(21).to_string());
    creer_contrat(&banc, suivi, cdd, "2025-01-01", Some(&proche)).await;
    creer_contrat(&banc, suivi, cdd, &suite, None).await;
    creer_contrat(
        &banc,
        lointain,
        cdd,
        "2025-01-01",
        Some(&dans(90).to_string()),
    )
    .await;
    creer_contrat(&banc, passe, cdd, "2025-01-01", Some("2025-12-31")).await;
    passer_les_echeances(&banc).await;
    assert!(textes(&banc, &banc.directeur, TERME).await.is_empty());

    // En fin d'année, les contrats finissent ensemble : un seul message.
    for employe in [premier, second] {
        creer_contrat(&banc, employe, cdd, "2025-01-01", Some(&proche)).await;
    }
    passer_les_echeances(&banc).await;
    let recues = banc.notifications(&banc.directeur, TERME).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    assert!(
        recues[0].0.contains("2 contrats de travail"),
        "{}",
        recues[0].0
    );
    assert_eq!(recues[0].1.as_deref(), Some("/rapports?rapport=staff"));
}
