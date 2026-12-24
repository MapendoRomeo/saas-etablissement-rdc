//! Un test par situation interdite ; chacun essaie les cinq ressources d'un
//! élève et exige partout le même `404`, puis (quand c'est possible) prouve
//! que lever l'obstacle suffit à donner l'accès.

use serde_json::{Value, json};
use socle::banc::{Compte, EleveTest};
use uuid::Uuid;

use crate::jeu::Jeu;

const RESSOURCES: [&str; 5] = [
    "marks",
    "report-cards",
    "attendance",
    "timetable",
    "finance",
];

/// Une école dont tous les élèves de la classe A ont un dossier publié.
async fn ecole_remplie() -> Jeu {
    let jeu = Jeu::nouveau().await;
    for eleve in &jeu.ecole.eleves_a {
        jeu.dossier_publie(eleve).await;
    }
    jeu.emploi_du_temps(jeu.ecole.classe_a, jeu.ecole.cours_a[0], "published")
        .await;
    jeu
}

/// Les cinq lectures échouent avec un corps identique à celui d'un élève qui
/// n'existe pas, et l'élève n'apparaît pas dans la liste.
async fn refuse_partout(jeu: &Jeu, compte: &Compte, eleve: &str) {
    for ressource in RESSOURCES {
        let essai = |id: String| async move {
            let (statut, mut corps) = jeu
                .lire(compte, &format!("/api/v1/family/children/{id}/{ressource}"))
                .await;
            for champ in ["request_id", "trace_id"] {
                corps.as_object_mut().expect("objet").remove(champ);
            }
            (statut, corps)
        };
        let refus = essai(eleve.to_string()).await;
        assert_eq!(refus.0, 404, "{ressource} : {}", refus.1);
        assert_eq!(refus.1["code"], "NOT_FOUND", "{ressource}");
        assert_eq!(
            refus,
            essai(Uuid::now_v7().to_string()).await,
            "{ressource}"
        );
    }
    let visibles = jeu.enfants(compte).await;
    assert!(
        visibles
            .iter()
            .all(|enfant| enfant["student"]["id"] != eleve),
        "élève listé : {visibles:?}"
    );
}

async fn autorise_partout(jeu: &Jeu, compte: &Compte, eleve: &EleveTest) {
    for ressource in RESSOURCES {
        jeu.ressource(compte, eleve.id, ressource).await;
    }
    let visibles = jeu.enfants(compte).await;
    assert!(
        visibles
            .iter()
            .any(|enfant| enfant["student"]["id"] == json!(eleve.id)),
        "élève absent de la liste : {visibles:?}"
    );
}

async fn changer_lien(jeu: &Jeu, eleve: Uuid, verifie: bool, statut: &str) {
    jeu.sql(
        "UPDATE guardian_students
            SET verified_at = CASE WHEN ($2 ->> 'verifie')::boolean THEN now() END,
                status = $2 ->> 'statut'
          WHERE tenant_id = $1 AND student_id = ($2 ->> 'eleve')::uuid",
        json!({ "eleve": eleve, "verifie": verifie, "statut": statut }),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_non_lie_est_introuvable() {
    let jeu = ecole_remplie().await;
    let etranger = &jeu.ecole.eleves_a[2];
    refuse_partout(&jeu, &jeu.ecole.parent, &etranger.id.to_string()).await;
    jeu.rattacher(&jeu.ecole.parent, etranger.id).await;
    autorise_partout(&jeu, &jeu.ecole.parent, etranger).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_non_verifie_n_ouvre_rien() {
    let jeu = ecole_remplie().await;
    let eleve = &jeu.ecole.eleves_a[1];
    refuse_partout(&jeu, &jeu.ecole.parent, &eleve.id.to_string()).await;
    changer_lien(&jeu, eleve.id, true, "active").await;
    autorise_partout(&jeu, &jeu.ecole.parent, eleve).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_termine_ferme_l_acces_immediatement() {
    let jeu = ecole_remplie().await;
    let enfant = &jeu.ecole.eleves_a[0];
    autorise_partout(&jeu, &jeu.ecole.parent, enfant).await;
    changer_lien(&jeu, enfant.id, true, "ended").await;
    refuse_partout(&jeu, &jeu.ecole.parent, &enfant.id.to_string()).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_tuteur_desactive_perd_l_acces() {
    let jeu = ecole_remplie().await;
    let enfant = &jeu.ecole.eleves_a[0];
    jeu.sql(
        "UPDATE guardians SET status = $2 ->> 'statut' WHERE tenant_id = $1",
        json!({ "statut": "inactive" }),
    )
    .await;
    refuse_partout(&jeu, &jeu.ecole.parent, &enfant.id.to_string()).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_archive_est_introuvable_pour_son_parent_et_pour_lui_meme() {
    let jeu = ecole_remplie().await;
    let enfant = &jeu.ecole.eleves_a[0];
    jeu.sql(
        "UPDATE students SET status = 'archived', archived_at = now()
         WHERE tenant_id = $1 AND id = ($2 ->> 'eleve')::uuid",
        json!({ "eleve": enfant.id }),
    )
    .await;
    refuse_partout(&jeu, &jeu.ecole.parent, &enfant.id.to_string()).await;
    refuse_partout(&jeu, &jeu.ecole.eleve, &enfant.id.to_string()).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_etablissements_restent_etanches() {
    let jeu = ecole_remplie().await;
    let voisine = ecole_remplie().await;
    let ailleurs = voisine.ecole.eleves_a[0].id.to_string();
    // Le parent d'ici vise un élève de l'école voisine, et réciproquement.
    refuse_partout(&jeu, &jeu.ecole.parent, &ailleurs).await;
    refuse_partout(&jeu, &jeu.banc.directeur, &ailleurs).await;
    let ici = jeu.ecole.eleves_a[0].id.to_string();
    refuse_partout(&voisine, &voisine.ecole.parent, &ici).await;
    refuse_partout(&voisine, &voisine.banc.directeur, &ici).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_identifiant_illisible_donne_le_meme_404() {
    let jeu = ecole_remplie().await;
    for identifiant in [
        "abc",
        "0",
        "%27%20OR%201=1--",
        "00000000-0000-0000-0000-000000000000",
    ] {
        refuse_partout(&jeu, &jeu.ecole.parent, identifiant).await;
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_permission_seule_ne_donne_aucun_enfant() {
    let jeu = ecole_remplie().await;
    let enfant = jeu.ecole.eleves_a[0].id.to_string();
    let mut comptes = vec![
        jeu.banc.directeur.clone(),
        // Enseigne à cet élève, et titulaire d'une autre classe.
        jeu.ecole.enseignant.clone(),
        jeu.ecole.enseignant_b.clone(),
        jeu.banc.compte_sans_role().await,
    ];
    for role in [
        "PROMOTEUR",
        "DIRECTEUR",
        "PREFET_ETUDES",
        "COMPTABLE",
        "SURVEILLANT",
        "PARENT",
        "ELEVE",
        "PERSONNEL",
    ] {
        comptes.push(jeu.banc.compte(role).await);
    }
    for compte in &comptes {
        refuse_partout(&jeu, compte, &enfant).await;
        assert!(jeu.enfants(compte).await.is_empty());
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_membre_du_personnel_parent_ne_voit_que_ses_enfants() {
    let jeu = ecole_remplie().await;
    let enfant = &jeu.ecole.eleves_a[2];
    let autre = jeu.ecole.eleves_a[0].id.to_string();
    let directeur_adjoint = jeu.banc.compte("DIRECTEUR").await;
    let comptable = jeu.banc.compte("COMPTABLE").await;
    for compte in [
        &jeu.banc.directeur,
        &directeur_adjoint,
        &comptable,
        &jeu.ecole.enseignant,
    ] {
        jeu.rattacher(compte, enfant.id).await;
        autorise_partout(&jeu, compte, enfant).await;
        assert_eq!(jeu.enfants(compte).await.len(), 1, "un seul enfant");
        refuse_partout(&jeu, compte, &autre).await;
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_ne_consulte_que_son_dossier_sans_les_finances() {
    let jeu = ecole_remplie().await;
    let soi = &jeu.ecole.eleves_a[0];
    let compte = &jeu.ecole.eleve;
    refuse_partout(&jeu, compte, &jeu.ecole.eleves_a[1].id.to_string()).await;

    for ressource in ["marks", "report-cards", "attendance", "timetable"] {
        jeu.ressource(compte, soi.id, ressource).await;
    }
    let (statut, corps) = jeu
        .lire(
            compte,
            &format!("/api/v1/family/children/{}/finance", soi.id),
        )
        .await;
    assert_eq!((statut, &corps["code"]), (403, &json!("FORBIDDEN")));

    let enfants = jeu.enfants(compte).await;
    assert_eq!(enfants.len(), 1);
    assert_eq!(enfants[0]["relationship_type"], "self");
    assert_eq!(enfants[0]["alerts"]["overdue_invoices"], Value::Null);
    assert_eq!(enfants[0]["balances"], Value::Null);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_session_rien_ne_repond() {
    let jeu = Jeu::nouveau().await;
    let eleve = jeu.ecole.eleves_a[0].id;
    let mut chemins = vec!["/api/v1/family/children".to_string()];
    chemins.extend(RESSOURCES.map(|r| format!("/api/v1/family/children/{eleve}/{r}")));
    for chemin in chemins {
        let (statut, _, _) = jeu.banc.appeler_brut("GET", &chemin, None, None, &[]).await;
        assert_eq!(statut.as_u16(), 401, "{chemin}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn aucune_ecriture_n_est_possible() {
    let jeu = Jeu::nouveau().await;
    let eleve = jeu.ecole.eleves_a[0].id;
    for methode in ["POST", "PUT", "PATCH", "DELETE"] {
        for ressource in RESSOURCES {
            let chemin = format!("/api/v1/family/children/{eleve}/{ressource}");
            let (statut, _, _) = jeu
                .banc
                .appeler_brut(methode, &chemin, Some(&jeu.ecole.parent), None, &[])
                .await;
            assert_eq!(statut.as_u16(), 405, "{methode} {chemin}");
        }
    }
}
