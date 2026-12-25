//! Pièces d'un paiement et d'une remise (US-15-01, US-13-06) : internes à
//! l'école, jointes par qui encaisse ou gère les remises.

use axum::http::StatusCode;
use serde_json::json;
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

use crate::acces::visibles;
use crate::faux_services::Clamd;
use crate::{Atelier, CHEMIN, avec, identifiant, saisie};

/// Paiement et demande de remise d'un élève, écrits comme par leurs modules.
async fn finances(banc: &Banc, ecole: &Ecole, eleve: Uuid, numero: &str) -> (Uuid, Uuid) {
    let (mode, paiement, remise) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let requetes = [
        sqlx::query(
            "INSERT INTO payment_methods (id, tenant_id, code, name, kind)
             VALUES ($1, $2, $3, 'Virement', 'transfer')",
        )
        .bind(mode)
        .bind(banc.tenant)
        .bind(numero),
        sqlx::query(
            "INSERT INTO payments
                 (id, tenant_id, academic_year_id, number, student_id, payer_name, amount_minor,
                  currency, payment_method_id, base_currency, base_amount_minor, cashier_user_id)
             VALUES ($1, $2, $3, $4, $5, 'Irène Kabila', 5000, 'USD', $6, 'USD', 5000, $7)",
        )
        .bind(paiement)
        .bind(banc.tenant)
        .bind(ecole.annee)
        .bind(numero)
        .bind(eleve)
        .bind(mode)
        .bind(banc.directeur.user_id),
        sqlx::query(
            "INSERT INTO discounts (id, tenant_id, student_id, academic_year_id, discount_type,
                                    percentage, reason, requested_by)
             VALUES ($1, $2, $3, $4, 'percentage', 50, 'Enfant du personnel', $5)",
        )
        .bind(remise)
        .bind(banc.tenant)
        .bind(eleve)
        .bind(ecole.annee)
        .bind(banc.directeur.user_id),
    ];
    for requete in requetes {
        requete
            .execute(&banc.admin)
            .await
            .expect("paiement, remise");
    }
    (paiement, remise)
}

/// Attribue un rôle système, limité à une classe si elle est donnée.
async fn attribuer(banc: &Banc, compte: &Compte, role: &str, classe: Option<Uuid>) {
    let attribution = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         VALUES ($1, $2, $3, 'system', $4, $5)",
    )
    .bind(attribution)
    .bind(banc.tenant)
    .bind(compte.membership_id)
    .bind(role)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("rôle");
    if let Some(classe) = classe {
        sqlx::query(
            "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             VALUES (gen_random_uuid(), $1, $2, 'class', $3)",
        )
        .bind(banc.tenant)
        .bind(attribution)
        .bind(classe)
        .execute(&banc.admin)
        .await
        .expect("portée");
    }
}

fn tries(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_comptable_joint_une_piece_a_un_paiement_et_a_une_remise() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let comptable = banc.compte("COMPTABLE").await;
    let (paiement, remise) = finances(banc, &ecole, ecole.eleves_a[0].id, "PAI-1").await;
    let bordereau = atelier
        .deposer_et_analyser(&comptable, saisie("payment", Some(paiement), "receipt"))
        .await;
    let justificatif = atelier
        .deposer_et_analyser(
            &comptable,
            saisie("discount", Some(remise), "discount_proof"),
        )
        .await;

    let (_, document) = atelier.lire(&comptable, bordereau).await;
    assert_eq!(document["category_label"], "Pièce comptable");
    assert_eq!(
        document["owner"],
        json!({ "type": "payment", "id": paiement, "label": "PAI-1", "year_id": null })
    );
    let (_, document) = atelier.lire(&comptable, justificatif).await;
    assert_eq!(document["category_label"], "Justificatif de remise");
    assert_eq!(
        document["owner"],
        json!({ "type": "discount", "id": remise, "label": "Kabila Aline", "year_id": ecole.annee })
    );
    for (entite, id, piece) in [
        ("payment", paiement, bordereau),
        ("discount", remise, justificatif),
    ] {
        let de_l_entite = format!("&owner_type={entite}&owner_id={id}");
        assert_eq!(visibles(&atelier, &comptable, &de_l_entite).await, [piece]);
        let (statut, corps) = atelier.telecharger(&comptable, piece).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
    }
    // Le nom de l'élève retrouve ses paiements et ses remises.
    assert_eq!(
        visibles(&atelier, &comptable, "&q=aline%20kabila").await,
        tries(vec![bordereau, justificatif])
    );
    assert_eq!(banc.audits("document.uploaded").await, 2);

    for (refusee, champ) in [
        (
            saisie("payment", Some(paiement), "discount_proof"),
            "category",
        ),
        (saisie("payment", None, "receipt"), "owner_id"),
        (
            avec(
                saisie("discount", Some(remise), "discount_proof"),
                json!({ "access_level": "family" }),
            ),
            "access_level",
        ),
    ] {
        let (statut, corps) = atelier.demander(&comptable, refusee).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
        let detail = corps["details"][0].as_str().expect("détail");
        assert!(detail.starts_with(champ), "{detail}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_direction_lit_ces_pieces_sans_pouvoir_en_joindre() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let comptable = banc.compte("COMPTABLE").await;
    // Lit les paiements et les remises, sans encaisser ni gérer les frais.
    let direction = banc.compte("DIRECTEUR").await;
    let (paiement, remise) = finances(banc, &ecole, ecole.eleves_a[0].id, "PAI-1").await;
    let mut lisibles = Vec::new();
    for (entite, id, categorie) in [
        ("payment", paiement, "receipt"),
        ("discount", remise, "discount_proof"),
    ] {
        let piece = saisie(entite, Some(id), categorie);
        lisibles.push(atelier.deposer_et_analyser(&comptable, piece.clone()).await);
        let restreinte = avec(piece.clone(), json!({ "access_level": "restricted" }));
        let restreinte = atelier.deposer_et_analyser(&comptable, restreinte).await;
        assert_eq!(atelier.lire(&comptable, restreinte).await.0, StatusCode::OK);
        assert_eq!(
            atelier.lire(&direction, restreinte).await.0,
            StatusCode::NOT_FOUND
        );

        let (statut, corps) = atelier.demander(&direction, piece).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");
        assert_eq!(
            corps["message"],
            "Votre rôle permet de consulter cet élément, pas d'y joindre une pièce."
        );
    }
    let lisibles = tries(lisibles);
    assert_eq!(visibles(&atelier, &direction, "").await, lisibles);
    for piece in lisibles {
        let (statut, corps) = atelier.telecharger(&direction, piece).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
    }
    assert_eq!(banc.audits("document.upload_requested").await, 4);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn ni_un_enseignant_ni_une_famille_ne_voient_ces_pieces() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let enfant = ecole.eleves_a[0].id;
    let (paiement, remise) = finances(banc, &ecole, enfant, "PAI-1").await;
    let depots = [
        saisie("payment", Some(paiement), "receipt"),
        saisie("discount", Some(remise), "discount_proof"),
    ];
    let mut pieces = Vec::new();
    for depot in &depots {
        pieces.push(
            atelier
                .deposer_et_analyser(&banc.directeur, depot.clone())
                .await,
        );
    }
    let fermees = async |lecteur: &Compte, refus: StatusCode| {
        assert!(visibles(&atelier, lecteur, "").await.is_empty());
        for piece in &pieces {
            assert_eq!(atelier.lire(lecteur, *piece).await.0, StatusCode::NOT_FOUND);
            assert_eq!(
                atelier.telecharger(lecteur, *piece).await.0,
                StatusCode::NOT_FOUND
            );
        }
        for depot in &depots {
            let (statut, corps) = atelier.demander(lecteur, depot.clone()).await;
            assert_eq!(statut, refus, "{corps}");
        }
    };
    fermees(&ecole.enseignant, StatusCode::NOT_FOUND).await;
    fermees(&ecole.eleve, StatusCode::FORBIDDEN).await;
    fermees(&ecole.parent, StatusCode::FORBIDDEN).await;
    // Un parent qui enseigne aussi : ses droits d'équipe sur les documents et
    // ses droits de parent sur le paiement ne se combinent pas.
    attribuer(banc, &ecole.parent, "ENSEIGNANT", None).await;
    fermees(&ecole.parent, StatusCode::NOT_FOUND).await;

    let mut connexion = banc.admin.acquire().await.expect("connexion");
    let perimetre = socle::perimetre::charger(
        &mut connexion,
        banc.tenant,
        ecole.parent.user_id,
        "payment.read",
    )
    .await
    .expect("périmètre");
    assert!(
        perimetre.eleves.contains(&enfant),
        "il voit pourtant le paiement de son enfant"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_comptable_limite_a_une_classe_ne_touche_que_les_pieces_de_ses_eleves() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let comptable = banc.compte_sans_role().await;
    attribuer(banc, &comptable, "COMPTABLE", Some(ecole.classe_a)).await;
    let mut attendues = Vec::new();
    for (eleve, numero, attendu) in [
        (ecole.eleves_a[0].id, "PAI-A", StatusCode::CREATED),
        (ecole.eleves_b[0].id, "PAI-B", StatusCode::NOT_FOUND),
    ] {
        let (paiement, remise) = finances(banc, &ecole, eleve, numero).await;
        for depot in [
            saisie("payment", Some(paiement), "receipt"),
            saisie("discount", Some(remise), "discount_proof"),
        ] {
            let (statut, corps) = atelier.demander(&comptable, depot.clone()).await;
            assert_eq!(statut, attendu, "{corps}");
            if statut == StatusCode::CREATED {
                attendues.push(identifiant(&corps["document"]));
            }
            let publiee = atelier.deposer_et_analyser(&banc.directeur, depot).await;
            let (lecture, _) = atelier.telecharger(&comptable, publiee).await;
            if statut == StatusCode::CREATED {
                attendues.push(publiee);
                assert_eq!(lecture, StatusCode::OK);
            } else {
                assert_eq!(lecture, StatusCode::NOT_FOUND);
            }
        }
    }
    assert_eq!(visibles(&atelier, &comptable, "").await, tries(attendues));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_autre_ecole_ne_lit_ni_ne_joint_ces_pieces() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let (paiement, remise) = finances(banc, &ecole, ecole.eleves_a[0].id, "PAI-1").await;
    let (_, etranger) = banc.autre_etablissement().await;
    for (entite, id, categorie) in [
        ("payment", paiement, "receipt"),
        ("discount", remise, "discount_proof"),
    ] {
        let depot = saisie(entite, Some(id), categorie);
        let piece = atelier
            .deposer_et_analyser(&banc.directeur, depot.clone())
            .await;
        let (statut, corps) = atelier.demander(&etranger, depot).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{corps}");
        for (methode, suffixe) in [("GET", ""), ("GET", "/download"), ("DELETE", "")] {
            let chemin = format!("{CHEMIN}/{piece}{suffixe}");
            let (statut, _) = banc.appeler(methode, &chemin, &etranger, None).await;
            assert_eq!(statut, StatusCode::NOT_FOUND, "{methode} {suffixe}");
        }
        let de_l_entite = format!("&owner_type={entite}&owner_id={id}");
        assert!(visibles(&atelier, &etranger, &de_l_entite).await.is_empty());
        // Un identifiant inconnu répond comme celui d'une autre école.
        let inconnu = saisie(entite, Some(Uuid::now_v7()), categorie);
        let (statut, _) = atelier.demander(&banc.directeur, inconnu).await;
        assert_eq!(statut, StatusCode::NOT_FOUND);
    }
}
