//! Destinataires d'une notification et échéances signalées une seule fois
//! (US-16-02).

use std::collections::BTreeSet;

use axum::Router;
use chrono::NaiveDate;
use kernel::TenantId;
use uuid::Uuid;

use crate::banc::{Banc, Compte};
use crate::echeances;
use crate::notifier::{comptes_des_tuteurs, comptes_habilites};

const PERMISSION: &str = "attendance.justify";

/// Rôle personnalisé portant la permission, attribué au compte.
async fn role_personnalise(banc: &Banc, compte: &Compte, code: &str, actif: bool) {
    let role = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO custom_roles
             (id, tenant_id, code, name, description, active, created_by, updated_by)
         VALUES ($1, $2, $3, $3, 'Rôle de test', $4, $5, $5)",
    )
    .bind(role)
    .bind(banc.tenant)
    .bind(code)
    .bind(actif)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("rôle");
    sqlx::query(
        "INSERT INTO custom_role_permissions (id, tenant_id, role_id, permission_code)
         VALUES (gen_random_uuid(), $1, $2, $3)",
    )
    .bind(banc.tenant)
    .bind(role)
    .bind(PERMISSION)
    .execute(&banc.admin)
    .await
    .expect("permission");
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, custom_role_id, assigned_by)
         VALUES (gen_random_uuid(), $1, $2, 'custom', $3, $4)",
    )
    .bind(banc.tenant)
    .bind(compte.membership_id)
    .bind(role)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("attribution");
}

async fn limiter_a(banc: &Banc, compte: &Compte, classe: Uuid) {
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         SELECT gen_random_uuid(), tenant_id, id, 'class', $2
         FROM membership_role_assignments WHERE membership_id = $1",
    )
    .bind(compte.membership_id)
    .bind(classe)
    .execute(&banc.admin)
    .await
    .expect("portée");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seuls_les_comptes_habilites_pour_la_classe_sont_retenus() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let partout = banc.compte("DIRECTEUR_DISCIPLINES").await;
    let classe_b = banc.compte("DIRECTEUR_DISCIPLINES").await;
    limiter_a(&banc, &classe_b, ecole.classe_b).await;
    let personnalise = banc.compte_sans_role().await;
    role_personnalise(&banc, &personnalise, "CPE", true).await;
    let desactive = banc.compte_sans_role().await;
    role_personnalise(&banc, &desactive, "ANCIEN_CPE", false).await;
    let suspendu = banc.compte("DIRECTEUR_DISCIPLINES").await;
    sqlx::query("UPDATE tenant_memberships SET status = 'suspended' WHERE id = $1")
        .bind(suspendu.membership_id)
        .execute(&banc.admin)
        .await
        .expect("suspension");
    banc.autre_etablissement().await;

    let mut tx = banc
        .etat
        .tenant_db
        .begin(TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    let mut habilites = async |classe: Option<Uuid>| -> BTreeSet<Uuid> {
        comptes_habilites(&mut tx, banc.tenant, PERMISSION, classe)
            .await
            .expect("comptes")
            .into_iter()
            .collect()
    };
    let ids = |comptes: &[&Compte]| -> BTreeSet<Uuid> {
        comptes.iter().map(|compte| compte.user_id).collect()
    };
    let ecole_entiere = ids(&[&banc.directeur, &partout, &personnalise]);
    assert_eq!(habilites(None).await, ecole_entiere);
    assert_eq!(habilites(Some(ecole.classe_a)).await, ecole_entiere);
    assert_eq!(
        habilites(Some(ecole.classe_b)).await,
        ids(&[&banc.directeur, &partout, &personnalise, &classe_b])
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_tuteur_non_verifie_n_est_pas_un_destinataire() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let eleves: Vec<Uuid> = ecole.eleves_a.iter().map(|eleve| eleve.id).collect();
    let mut tx = banc
        .etat
        .tenant_db
        .begin(TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    let tuteurs = comptes_des_tuteurs(&mut tx, banc.tenant, &eleves)
        .await
        .expect("tuteurs");
    assert_eq!(tuteurs, [(ecole.parent.user_id, ecole.eleves_a[0].id)]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_echeance_n_est_retenue_qu_une_fois_meme_a_deux() {
    let banc = Banc::nouveau(Router::new()).await;
    let jour = |texte: &str| texte.parse::<NaiveDate>().expect("date");
    let (facture, autre) = (Uuid::now_v7(), Uuid::now_v7());
    let echeances = [
        (facture, jour("2026-10-15")),
        (autre, jour("2026-10-15")),
        (facture, jour("2026-10-15")),
        (facture, jour("2027-01-15")),
    ];
    let retenir = async |type_code: &str, valider: bool| {
        let mut tx = banc
            .etat
            .tenant_db
            .begin(TenantId::from_uuid(banc.tenant), None)
            .await
            .expect("transaction");
        let retenues = echeances::retenir(&mut tx, banc.tenant, type_code, &echeances)
            .await
            .expect("échéances");
        if valider {
            tx.commit().await.expect("validation");
        }
        retenues.len()
    };
    assert_eq!(retenir("invoice.overdue", false).await, 3, "sans doublon");
    // Une transaction abandonnée ne retient rien ; deux workers simultanés se
    // partagent les échéances sans jamais en retenir une deux fois.
    let (un, deux) = tokio::join!(
        retenir("invoice.overdue", true),
        retenir("invoice.overdue", true)
    );
    assert_eq!(un + deux, 3);
    assert_eq!(retenir("invoice.overdue", true).await, 0);
    assert_eq!(retenir("contract.expiring", true).await, 3, "autre type");
}
