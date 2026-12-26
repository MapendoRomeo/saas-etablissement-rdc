//! Périmètre d'accès (DM-INV-022) : qui voit quels élèves, classes et cours.

use axum::Router;
use serde_json::Value;

use crate::banc::{Banc, Compte};
use crate::perimetre::{Perimetre, charger, charger_au};

async fn perimetre(banc: &Banc, compte: &Compte, permission: &str) -> Perimetre {
    let mut tx = banc
        .etat
        .tenant_db
        .begin(kernel::TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    charger(&mut tx, banc.tenant, compte.user_id, permission)
        .await
        .expect("périmètre")
}

fn trie(mut ids: Vec<uuid::Uuid>) -> Vec<uuid::Uuid> {
    ids.sort();
    ids
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_role_ne_voit_que_son_perimetre() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;

    assert!(
        perimetre(&banc, &banc.directeur, "student.read")
            .await
            .complet
    );
    let comptable = banc.compte("COMPTABLE").await;
    assert!(perimetre(&banc, &comptable, "student.read").await.complet);
    // Permission non détenue : périmètre vide, même pour un rôle étendu.
    assert!(
        perimetre(&banc, &comptable, "grade.update")
            .await
            .est_vide()
    );

    // Parent : seul l'enfant dont le lien est vérifié.
    let parent = perimetre(&banc, &ecole.parent, "student.read").await;
    assert_eq!(parent.eleves, vec![ecole.eleves_a[0].id]);
    assert!(!parent.complet && parent.classes_visibles().is_empty());

    // Élève : lui-même.
    let eleve = perimetre(&banc, &ecole.eleve, "grade.read").await;
    assert_eq!(eleve.eleves, vec![ecole.eleves_a[0].id]);

    // Enseignant : ses deux cours de la classe A, rien de la classe B.
    let prof = perimetre(&banc, &ecole.enseignant, "grade.read").await;
    assert_eq!(
        trie(prof.cours.clone()),
        trie(vec![ecole.cours_a[0], ecole.cours_a[1]])
    );
    assert_eq!(prof.classes_enseignees, vec![ecole.classe_a]);
    assert!(prof.couvre_classe(ecole.classe_a) && !prof.couvre_classe(ecole.classe_b));
    assert!(!prof.couvre_cours(ecole.cours_a[2]));

    // Titulaire : tous les cours de sa classe, plus son cours en classe A.
    let titulaire = perimetre(&banc, &ecole.enseignant_b, "grade.read").await;
    assert_eq!(titulaire.classes, vec![ecole.classe_b]);
    let mut attendus = ecole.cours_b.to_vec();
    attendus.push(ecole.cours_a[2]);
    assert_eq!(trie(titulaire.cours), trie(attendus));

    // Sans rôle : rien.
    let personne = banc.compte_sans_role().await;
    assert!(perimetre(&banc, &personne, "student.read").await.est_vide());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_termine_ou_un_eleve_archive_ferme_l_acces_immediatement() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    sqlx::query(
        "UPDATE guardian_students SET status = 'ended' WHERE tenant_id = $1 AND student_id = $2",
    )
    .bind(banc.tenant)
    .bind(ecole.eleves_a[0].id)
    .execute(&banc.admin)
    .await
    .expect("fin du lien");
    assert!(
        perimetre(&banc, &ecole.parent, "student.read")
            .await
            .est_vide()
    );
    sqlx::query("UPDATE students SET status = 'archived' WHERE tenant_id = $1 AND id = $2")
        .bind(banc.tenant)
        .bind(ecole.eleves_a[0].id)
        .execute(&banc.admin)
        .await
        .expect("archivage");
    assert!(
        perimetre(&banc, &ecole.eleve, "student.read")
            .await
            .est_vide()
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remplacant_tient_le_cours_a_ses_dates_et_le_remplace_garde_la_lecture() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let (remplacant, remplacant_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    let (maths, francais) = (ecole.cours_a[0], ecole.cours_a[1]);
    let maths_de_a = (ecole.classe_a, Some(maths));
    let cours = async |compte: &Compte, permission: &str| {
        trie(perimetre(&banc, compte, permission).await.cours)
    };
    assert!(cours(&remplacant, "grade.read").await.is_empty());

    // Avant et après ses dates, rien ne s'ouvre et rien ne se ferme.
    for dates in [(1, 5), (-5, -1)] {
        banc.remplacer(maths_de_a, ecole.enseignant_id, remplacant_id, dates)
            .await;
    }
    for permission in [
        "student.read",
        "grade.read",
        "attendance.create",
        "grade.create",
    ] {
        assert!(
            perimetre(&banc, &remplacant, permission).await.est_vide(),
            "{permission}"
        );
        assert_eq!(
            cours(&ecole.enseignant, permission).await,
            trie(vec![maths, francais]),
            "{permission}"
        );
    }

    // Un seul jour, aujourd'hui.
    banc.remplacer(maths_de_a, ecole.enseignant_id, remplacant_id, (0, 0))
        .await;
    for permission in ["grade.read", "grade.create", "attendance.create"] {
        assert_eq!(
            cours(&remplacant, permission).await,
            [maths],
            "{permission}"
        );
    }
    let eleves = perimetre(&banc, &remplacant, "student.read").await;
    assert_eq!(eleves.classes_visibles(), [ecole.classe_a]);
    assert_eq!(
        cours(&ecole.enseignant, "grade.read").await,
        trie(vec![maths, francais]),
        "la personne remplacée garde la lecture"
    );
    assert_eq!(cours(&ecole.enseignant, "grade.create").await, [francais]);

    // Un profil désactivé ne remplace plus personne.
    sqlx::query("UPDATE teachers SET status = 'inactive' WHERE tenant_id = $1 AND id = $2")
        .bind(banc.tenant)
        .bind(remplacant_id)
        .execute(&banc.admin)
        .await
        .expect("profil désactivé");
    assert!(cours(&remplacant, "grade.read").await.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn remplacer_le_titulaire_ouvre_toute_la_classe_pendant_ces_jours() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let (remplacant, remplacant_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    banc.remplacer(
        (ecole.classe_b, None),
        ecole.enseignant_b_id,
        remplacant_id,
        (-1, 1),
    )
    .await;
    let nouveau = perimetre(&banc, &remplacant, "attendance.create").await;
    assert_eq!(nouveau.classes, [ecole.classe_b]);
    assert_eq!(trie(nouveau.cours), trie(ecole.cours_b.to_vec()));
    let titulaire = perimetre(&banc, &ecole.enseignant_b, "attendance.create").await;
    assert!(titulaire.classes.is_empty(), "{titulaire:?}");
    assert_eq!(
        titulaire.cours,
        [ecole.cours_a[2]],
        "ses autres cours restent"
    );
    assert_eq!(
        perimetre(&banc, &ecole.enseignant_b, "attendance.read")
            .await
            .classes,
        [ecole.classe_b]
    );

    // Écrire sur un jour demande d'avoir tenu la classe ce jour-là aussi.
    let mut tx = banc
        .etat
        .tenant_db
        .begin(kernel::TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    let hier = perimetre_au(&mut tx, &banc, &remplacant, -1).await;
    assert_eq!(hier.classes, [ecole.classe_b]);
    assert!(
        perimetre_au(&mut tx, &banc, &remplacant, -2)
            .await
            .est_vide()
    );
    assert_eq!(
        perimetre_au(&mut tx, &banc, &ecole.enseignant_b, -2)
            .await
            .classes,
        [ecole.classe_b]
    );
    assert!(
        perimetre_au(&mut tx, &banc, &ecole.enseignant_b, -1)
            .await
            .classes
            .is_empty()
    );
}

async fn perimetre_au(
    tx: &mut sqlx::PgConnection,
    banc: &Banc,
    compte: &Compte,
    decalage: i64,
) -> Perimetre {
    let jour = banc.jour(decalage).await;
    charger_au(
        tx,
        banc.tenant,
        compte.user_id,
        "attendance.create",
        Some(jour),
    )
    .await
    .expect("périmètre d'un jour")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_acces_suit_les_dates_de_l_affectation() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let (nouvelle, nouvelle_id) = banc.enseignant("Mwamba", "Joëlle", "ENS-C").await;
    let maths = ecole.cours_a[0];
    let tient = async |compte: &Compte| {
        perimetre(&banc, compte, "grade.create")
            .await
            .couvre_cours(maths)
    };
    let prevoir = async |debut: i64, fin: Option<i64>| {
        sqlx::query("DELETE FROM teaching_assignments WHERE tenant_id = $1 AND teacher_id = $2")
            .bind(banc.tenant)
            .bind(nouvelle_id)
            .execute(&banc.admin)
            .await
            .expect("remise à zéro");
        let fin = match fin {
            Some(fin) => Some(banc.jour(fin).await),
            None => None,
        };
        sqlx::query(
            "INSERT INTO teaching_assignments
                 (id, tenant_id, academic_year_id, class_subject_id, teacher_id, start_date,
                  end_date, status, created_by)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, $6, 'planned', $7)",
        )
        .bind(banc.tenant)
        .bind(ecole.annee)
        .bind(maths)
        .bind(nouvelle_id)
        .bind(banc.jour(debut).await)
        .bind(fin)
        .bind(banc.directeur.user_id)
        .execute(&banc.admin)
        .await
        .expect("affectation prévue");
    };
    // Prévue demain : l'enseignant en place garde son cours.
    prevoir(1, None).await;
    assert!(!tient(&nouvelle).await && tient(&ecole.enseignant).await);
    // Son jour est venu : le relais se fait seul, sans attendre le worker.
    prevoir(0, None).await;
    assert!(tient(&nouvelle).await && !tient(&ecole.enseignant).await);
    // Sa fin est passée : plus rien, et l'ancien ne revient pas.
    prevoir(-5, Some(-1)).await;
    assert!(!tient(&nouvelle).await && !tient(&ecole.enseignant).await);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn me_decrit_l_acteur_sans_exposer_les_autres() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let (statut, moi) = banc
        .appeler("GET", "/api/v1/me", &ecole.enseignant, None)
        .await;
    assert_eq!(statut, 200, "{moi}");
    assert_eq!(
        moi["profiles"]["teacher_id"],
        ecole.enseignant_id.to_string()
    );
    assert_eq!(moi["roles"][0]["code"], "ENSEIGNANT");
    assert_eq!(moi["current_year"]["id"], ecole.annee.to_string());
    assert_eq!(moi["periods"].as_array().map(Vec::len), Some(6));
    assert_eq!(moi["is_owner"], false);
    assert_eq!(moi["platform_permissions"], Value::Array(vec![]));
    let (statut, moi) = banc
        .appeler("GET", "/api/v1/me", &banc.directeur, None)
        .await;
    assert_eq!((statut.as_u16(), &moi["person"]), (200, &Value::Null));
    let (statut, _, _) = banc
        .appeler_brut("GET", "/api/v1/me", None, None, &[])
        .await;
    assert_eq!(statut, 401);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_numerotation_est_continue_meme_sous_concurrence() {
    let banc = Banc::nouveau(Router::new()).await;
    let numero = |valider: bool| {
        let etat = banc.etat.clone();
        let tenant = banc.tenant;
        async move {
            let mut tx = etat
                .tenant_db
                .begin(kernel::TenantId::from_uuid(tenant), None)
                .await
                .expect("transaction");
            let numero: String = sqlx::query_scalar("SELECT prochain_numero($1, 'invoice', 2026)")
                .bind(tenant)
                .fetch_one(&mut *tx)
                .await
                .expect("numéro");
            if valider {
                tx.commit().await.expect("commit");
            }
            numero
        }
    };
    assert_eq!(numero(true).await, "FAC-2026-00001");
    // Une transaction annulée ne consomme pas de numéro.
    assert_eq!(numero(false).await, "FAC-2026-00002");
    let (a, b, c) = tokio::join!(numero(true), numero(true), numero(true));
    let mut obtenus = vec![a, b, c];
    obtenus.sort();
    assert_eq!(
        obtenus,
        ["FAC-2026-00002", "FAC-2026-00003", "FAC-2026-00004"]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_ne_voit_ni_les_comptes_ni_le_journal() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let limite = banc.compte("DIRECTEUR").await;
    let chemins = [
        "/api/v1/users",
        "/api/v1/invitations",
        "/api/v1/audit/events",
    ];
    for chemin in chemins {
        let (statut, corps) = banc.appeler("GET", chemin, &limite, None).await;
        assert_eq!(statut, 200, "avant limitation : {corps}");
    }
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         SELECT gen_random_uuid(), a.tenant_id, a.id, 'class', $3
           FROM membership_role_assignments a WHERE a.tenant_id = $1 AND a.membership_id = $2",
    )
    .bind(banc.tenant)
    .bind(limite.membership_id)
    .bind(ecole.classe_a)
    .execute(&banc.admin)
    .await
    .expect("portée");
    for chemin in chemins {
        let (statut, corps) = banc.appeler("GET", chemin, &limite, None).await;
        assert_eq!(statut, 403, "{chemin} : {corps}");
    }
    // Les clients savent que ces droits ne valent que pour certaines classes.
    let (_, moi) = banc.appeler("GET", "/api/v1/me", &limite, None).await;
    assert_eq!(moi["limited_permissions"], moi["permissions"], "{moi}");
    let (_, moi) = banc
        .appeler("GET", "/api/v1/me", &banc.directeur, None)
        .await;
    assert_eq!(moi["limited_permissions"], Value::Array(vec![]), "{moi}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parametre_illisible_garde_l_enveloppe_d_erreur() {
    async fn lire(
        axum::extract::Query(_): axum::extract::Query<std::collections::HashMap<String, u8>>,
    ) -> &'static str {
        "lu"
    }
    let banc = Banc::nouveau(Router::new().route("/api/v1/essai", axum::routing::get(lire))).await;
    let (statut, corps) = banc
        .appeler("GET", "/api/v1/essai?page=abc", &banc.directeur, None)
        .await;
    assert_eq!(statut, 400);
    assert_eq!(corps["code"], "INVALID_PARAMETERS", "{corps}");
    assert_eq!(
        corps["message"],
        "Un paramètre de la demande est manquant ou invalide."
    );
    assert!(corps["request_id"].is_string(), "{corps}");
    let (statut, _, octets) = banc
        .appeler_brut(
            "GET",
            "/api/v1/essai?page=2",
            Some(&banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(
        (statut.as_u16(), octets.as_slice()),
        (200, b"lu".as_slice())
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_niveaux_de_l_ecole_se_reglent_avec_un_role_d_ecole_entiere() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let chemin = "/api/v1/tenant/education-levels";
    let (_, lus) = banc.appeler("GET", chemin, &banc.directeur, None).await;
    let niveaux = serde_json::json!({
        "levels": ["primaire", "secondaire"], "version": lus["version"],
    });
    let limite = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let (statut, refus) = banc
        .appeler("PUT", chemin, &limite, Some(niveaux.clone()))
        .await;
    assert_eq!(
        (statut.as_u16(), refus["code"].as_str()),
        (403, Some("FORBIDDEN"))
    );
    let directeur = banc.compte("DIRECTEUR").await;
    let (statut, corps) = banc.appeler("PUT", chemin, &directeur, Some(niveaux)).await;
    assert_eq!(statut.as_u16(), 200, "{corps}");
}
