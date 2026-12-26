//! US-16-02 : les parents sont prévenus d'une échéance dépassée, une seule fois.

use axum::http::StatusCode;
use module_finance::signaler_retards;
use serde_json::json;
use socle::banc::Compte;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::{Contexte, FACTURES, contexte, id};

const RETARD: &str = "invoice.overdue";

/// La tâche parcourt tous les établissements de la base d'essai : ces tests
/// passent l'un après l'autre.
static PASSAGE: Mutex<()> = Mutex::const_new(());

impl Contexte {
    /// Deux workers en même temps, puis un redémarrage : comme en production.
    async fn passer_les_echeances(&self) {
        let base = &self.banc.etat.tenant_db;
        let (un, deux) = tokio::join!(signaler_retards(base), signaler_retards(base));
        un.expect("premier worker");
        deux.expect("second worker");
        signaler_retards(base).await.expect("reprise");
    }

    async fn retards(&self, compte: &Compte) -> Vec<(String, Option<String>, serde_json::Value)> {
        self.banc.notifications(compte, RETARD).await
    }

    async fn verifier_le_lien(&self, eleve: Uuid) {
        sqlx::query(
            "UPDATE guardian_students SET verified_at = now(), verified_by = $3
             WHERE tenant_id = $1 AND student_id = $2",
        )
        .bind(self.banc.tenant)
        .bind(eleve)
        .bind(self.banc.directeur.user_id)
        .execute(&self.banc.admin)
        .await
        .expect("lien vérifié");
    }

    /// Fait passer `jours` sur les échéanciers : leurs dates, immuables, ne se
    /// déplacent que sans les déclencheurs.
    async fn laisser_passer(&self, jours: i32) {
        let mut tx = self.banc.admin.begin().await.expect("transaction");
        sqlx::query("SET LOCAL session_replication_role = replica")
            .execute(&mut *tx)
            .await
            .expect("sans déclencheurs");
        sqlx::query(
            "UPDATE payment_plan_installments SET due_date = due_date - $2 WHERE tenant_id = $1",
        )
        .bind(self.banc.tenant)
        .bind(jours)
        .execute(&mut *tx)
        .await
        .expect("dates avancées");
        tx.commit().await.expect("validation");
    }

    async fn changer_de_statut(&self, statut: &str) {
        sqlx::query("UPDATE tenants SET status = $2 WHERE id = $1")
            .bind(self.banc.tenant)
            .bind(statut)
            .execute(&self.banc.admin)
            .await
            .expect("statut de l'établissement");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_echeance_depassee_previent_les_parents_verifies_une_seule_fois() {
    let _seul = PASSAGE.lock().await;
    let c = contexte().await;
    let (aline, benoit) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    let facture = c.facture_ancienne(aline).await;
    // Le lien du même parent avec Benoît n'est pas vérifié.
    c.facture_ancienne(benoit).await;
    c.passer_les_echeances().await;

    let recues = c.retards(&c.ecole.parent).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    let (texte, lien, donnees) = &recues[0];
    let echeance = c.dans(-10).format("%d/%m/%Y").to_string();
    assert!(texte.contains(&echeance), "{texte}");
    assert!(texte.contains(&format!("ANC-{}", id(&facture))), "{texte}");
    assert!(
        !["USD", "6000", "6 000", "60,00"]
            .iter()
            .any(|montant| texte.contains(montant)),
        "aucun montant dans le message : {texte}"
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
        assert!(c.retards(compte).await.is_empty());
    }

    // Une autre facture en retard est une autre échéance.
    c.frais_simple("CARTE", "CDF", 20_000).await;
    c.facture_ancienne(aline).await;
    c.passer_les_echeances().await;
    assert_eq!(c.retards(&c.ecole.parent).await.len(), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_fratrie_en_retard_ne_fait_qu_un_message() {
    let _seul = PASSAGE.lock().await;
    let c = contexte().await;
    let (aline, benoit) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    c.verifier_le_lien(benoit).await;
    c.frais_simple("MIN", "USD", 10_000).await;
    c.facture_ancienne(aline).await;
    c.facture_ancienne(benoit).await;
    c.passer_les_echeances().await;
    let recues = c.retards(&c.ecole.parent).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    assert!(recues[0].0.contains("2 factures"), "{}", recues[0].0);
    assert_eq!(recues[0].1.as_deref(), Some("/famille"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seule_une_echeance_encore_due_est_signalee() {
    let _seul = PASSAGE.lock().await;
    let c = contexte().await;
    let aline = c.ecole.eleves_a[0].id;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    // Tranche échue réglée, facture annulée ou tranche couverte par un avoir :
    // rien à signaler.
    let reglee = c.facture_ancienne(aline).await;
    c.encaisser(&reglee, 6_000).await;
    c.frais_simple("CARTE", "USD", 2_000).await;
    let annulee = c.facture_ancienne(aline).await;
    let (statut, corps) = c
        .poster(
            &format!("{FACTURES}/{}/void", id(&annulee)),
            &c.comptable,
            json!({ "reason": "Émise par erreur" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    c.creer_frais(c.saisie_frais("SORTIE", "USD", &[(5, 2_000), (90, 3_000)]))
        .await;
    let corrigee = c.facture_ancienne(aline).await;
    c.avoir(&corrigee, 2_000).await;
    c.passer_les_echeances().await;
    assert!(c.retards(&c.ecole.parent).await.is_empty());

    // Un acompte ne règle pas la tranche ; un établissement suspendu n'écrit à
    // personne, mais l'échéance n'est pas perdue pour autant.
    c.frais_simple("TENUE", "USD", 3_000).await;
    let entamee = c.facture_ancienne(aline).await;
    c.encaisser(&entamee, 1_000).await;
    c.changer_de_statut("suspended").await;
    c.passer_les_echeances().await;
    assert!(c.retards(&c.ecole.parent).await.is_empty());
    c.changer_de_statut("active").await;
    c.passer_les_echeances().await;
    assert_eq!(c.retards(&c.ecole.parent).await.len(), 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_rappel_suit_l_echeancier_accorde_a_la_famille() {
    let _seul = PASSAGE.lock().await;
    let c = contexte().await;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    let facture = c.facture_ancienne(c.ecole.eleves_a[0].id).await;
    c.echeancier(&facture, &[(15, 3_333), (45, 6_667)]).await;
    c.passer_les_echeances().await;
    assert!(
        c.retards(&c.ecole.parent).await.is_empty(),
        "la date des frais ne compte plus"
    );

    // La première date accordée est passée sans paiement : un seul rappel.
    c.laisser_passer(16).await;
    c.passer_les_echeances().await;
    let recus = c.retards(&c.ecole.parent).await;
    assert_eq!(recus.len(), 1, "{recus:?}");
    let jour = c.dans(-1).format("%d/%m/%Y").to_string();
    assert!(recus[0].0.contains(&jour), "{}", recus[0].0);

    // Réglée, elle n'en vaut plus d'autre ; l'échéancier retiré, la date des
    // frais compte de nouveau.
    c.encaisser(&facture, 3_333).await;
    let vue = c.relire(&facture).await;
    assert_eq!(vue["overdue"], false);
    let (statut, corps) = c.retirer_echeancier(&c.comptable, &vue).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    c.passer_les_echeances().await;
    assert_eq!(c.retards(&c.ecole.parent).await.len(), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_echeance_proche_est_rappelee_une_seule_fois_avant_sa_date() {
    let _seul = PASSAGE.lock().await;
    let c = contexte().await;
    let aline = c.ecole.eleves_a[0].id;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    let facture = c.facture_ancienne(aline).await;
    // Dates accordées : dans deux jours, puis dans deux mois.
    c.echeancier(&facture, &[(2, 6_000), (60, 4_000)]).await;
    // Émise aujourd'hui et due demain : la famille vient d'en recevoir l'avis.
    c.creer_frais(c.saisie_frais("CARTE", "USD", &[(1, 2_000)]))
        .await;
    c.facture_emise(aline).await;
    c.passer_les_echeances().await;

    let rappels = c
        .banc
        .notifications(&c.ecole.parent, "invoice.due_soon")
        .await;
    assert_eq!(rappels.len(), 1, "{rappels:?}");
    let (texte, lien, donnees) = &rappels[0];
    let jour = c.dans(2).format("%d/%m/%Y").to_string();
    assert!(
        texte.contains(&jour) && !texte.contains("USD") && !texte.contains("60,00"),
        "{texte}"
    );
    assert!(
        lien.as_deref()
            .is_some_and(|l| l.ends_with("?onglet=paiements"))
    );
    assert_eq!(donnees["invoice_id"], json!(id(&facture)));
    assert!(c.retards(&c.ecole.parent).await.is_empty());

    // Réglée avant sa date, l'échéance n'est pas signalée en retard ensuite.
    c.encaisser(&facture, 6_000).await;
    c.laisser_passer(3).await;
    c.passer_les_echeances().await;
    assert!(c.retards(&c.ecole.parent).await.is_empty());
}
