//! Temps de réponse du tableau de bord et des rapports sur un établissement
//! réaliste (`volume.sql`). `VOLUME_TENANT` réutilise un établissement déjà
//! chargé ; sinon il est créé, ce qui prend environ une minute.

use std::time::Instant;

use socle::banc::{Banc, Compte};
use uuid::Uuid;

const MESURES: usize = 5;

#[tokio::main]
async fn main() {
    let mut banc = Banc::nouveau(module_reporting::routes()).await;
    match std::env::var("VOLUME_TENANT") {
        Ok(tenant) => banc.tenant = Uuid::parse_str(&tenant).expect("VOLUME_TENANT"),
        Err(_) => charger(&banc).await,
    }
    let promoteur = banc.compte("PROMOTEUR").await;
    let comptable = banc.compte("COMPTABLE").await;
    let prefet = banc.compte("PREFET_ETUDES").await;
    let enseignant = banc.compte("ENSEIGNANT").await;
    rattacher_enseignant(&banc, &enseignant).await;

    println!(
        "{:<38} {:>10} {:>10} {:>9}",
        "appel", "médiane", "maximum", "octets"
    );
    for (nom, chemin, compte) in [
        ("accueil, promoteur", "dashboard", &promoteur),
        ("accueil, préfet", "dashboard", &prefet),
        ("accueil, comptable", "dashboard", &comptable),
        ("accueil, enseignant", "dashboard", &enseignant),
        ("effectifs", "enrollments", &promoteur),
        ("assiduité", "attendance", &promoteur),
        ("résultats", "results", &promoteur),
        ("finances", "finance", &promoteur),
        ("personnel", "staff", &promoteur),
        ("paie", "payroll", &promoteur),
        (
            "CSV, liste des élèves",
            "enrollments/export?format=csv&table=students",
            &promoteur,
        ),
        (
            "CSV, assiduité par élève",
            "attendance/export?format=csv&table=by_student",
            &promoteur,
        ),
        (
            "CSV, journal des encaissements",
            "finance/export?format=csv&table=payments",
            &promoteur,
        ),
        ("PDF, finances", "finance/export?format=pdf", &promoteur),
    ] {
        mesurer(&banc, nom, chemin, compte).await;
    }
}

async fn charger(banc: &Banc) {
    let mut connexion = banc.admin.acquire().await.expect("connexion");
    for (cle, valeur) in [
        ("volume.tenant", banc.tenant),
        ("volume.auteur", banc.directeur.user_id),
    ] {
        sqlx::query("SELECT set_config($1, $2, false)")
            .bind(cle)
            .bind(valeur.to_string())
            .execute(&mut *connexion)
            .await
            .expect("paramètre du volume");
    }
    sqlx::raw_sql(include_str!("volume.sql"))
        .execute(&mut *connexion)
        .await
        .expect("chargement du volume");
}

async fn rattacher_enseignant(banc: &Banc, compte: &Compte) {
    sqlx::query(
        "UPDATE persons SET user_id = $2 WHERE id = (
             SELECT t.person_id FROM teachers t
             JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
             WHERE t.tenant_id = $1 AND p.user_id IS NULL ORDER BY t.code LIMIT 1)",
    )
    .bind(banc.tenant)
    .bind(compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("enseignant rattaché");
}

async fn mesurer(banc: &Banc, nom: &str, chemin: &str, compte: &Compte) {
    let mut durees = Vec::with_capacity(MESURES);
    let mut taille = 0;
    for _ in 0..MESURES {
        let debut = Instant::now();
        let (statut, _, octets) = banc
            .appeler_brut(
                "GET",
                &format!("/api/v1/reports/{chemin}"),
                Some(compte),
                None,
                &[],
            )
            .await;
        durees.push(debut.elapsed());
        taille = octets.len();
        if !statut.is_success() {
            println!("{nom:<38} {statut} {}", String::from_utf8_lossy(&octets));
            return;
        }
    }
    durees.sort();
    println!(
        "{nom:<38} {:>7.0} ms {:>7.0} ms {taille:>9}",
        durees[MESURES / 2].as_secs_f64() * 1000.0,
        durees[MESURES - 1].as_secs_f64() * 1000.0,
    );
}
