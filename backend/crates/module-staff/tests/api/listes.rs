//! US-25-01 : les affectations et les comptes proposés se lisent page par page.

use serde_json::json;
use socle::banc::Banc;
use uuid::Uuid;

use crate::outils::banc;

const TITULAIRES: &str = "/api/v1/staff/assignments/homeroom";
const COURS: &str = "/api/v1/staff/assignments/courses";
const COMPTES: &str = "/api/v1/staff/accounts";

async fn executer(banc: &Banc, requete: &'static str, liens: &[Uuid]) {
    let mut requete = sqlx::query(requete).bind(banc.tenant);
    for lien in liens {
        requete = requete.bind(lien);
    }
    requete.execute(&banc.admin).await.expect("préparation");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_affectations_se_lisent_page_par_page_dans_le_perimetre() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    // Cent classes du même nom, chacune avec un cours, un enseignant et un
    // titulaire du même jour : seul l'identifiant les départage.
    executer(
        &banc,
        "INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, parallel_code, display_name)
         SELECT gen_random_uuid(), $1, academic_year_id, grade_id, 'P' || n, 'Classe jumelle'
           FROM classes, generate_series(1, 100) n WHERE tenant_id = $1 AND id = $2",
        &[ecole.classe_a],
    )
    .await;
    executer(
        &banc,
        "WITH titulaires AS (
             INSERT INTO homeroom_assignments (id, tenant_id, academic_year_id, class_id, teacher_id,
                                               start_date, created_by)
             SELECT gen_random_uuid(), c.tenant_id, c.academic_year_id, c.id, $2, y.start_date, $4
               FROM classes c JOIN academic_years y
                 ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
              WHERE c.tenant_id = $1 AND c.display_name = 'Classe jumelle'),
         cours AS (
             INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id)
             SELECT gen_random_uuid(), tenant_id, id, $3 FROM classes
              WHERE tenant_id = $1 AND display_name = 'Classe jumelle'
             RETURNING id, tenant_id, class_id)
         INSERT INTO teaching_assignments (id, tenant_id, academic_year_id, class_subject_id,
                                           teacher_id, start_date, created_by)
         SELECT gen_random_uuid(), k.tenant_id, c.academic_year_id, k.id, $2, y.start_date, $4
           FROM cours k
           JOIN classes c ON c.tenant_id = k.tenant_id AND c.id = k.class_id
           JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id",
        &[ecole.enseignant_id, ecole.offres[0], banc.directeur.user_id],
    )
    .await;
    // Une classe remaniée cent fois garde tout son historique.
    executer(
        &banc,
        "INSERT INTO homeroom_assignments (id, tenant_id, academic_year_id, class_id, teacher_id,
                                           start_date, end_date, status, created_by)
         SELECT gen_random_uuid(), $1, id, $2, $3, start_date, start_date, 'replaced', $4
           FROM academic_years, generate_series(1, 101) WHERE tenant_id = $1 AND status = 'active'",
        &[ecole.classe_b, ecole.enseignant_id, banc.directeur.user_id],
    )
    .await;

    let titulaires = banc.parcourir(TITULAIRES, &banc.directeur, 101).await;
    assert_eq!(titulaires[0]["status"], "active");
    banc.parcourir(COURS, &banc.directeur, 103).await;
    let historique = format!("{TITULAIRES}?status=all&class_id={}", ecole.classe_b);
    let classe_b = banc.parcourir(&historique, &banc.directeur, 102).await;
    assert!(
        classe_b
            .iter()
            .all(|ligne| ligne["class"]["id"] == json!(ecole.classe_b))
    );

    // Le total suit le périmètre : il ne trahit pas les classes des autres.
    let limite = banc.compte_limite("DIRECTEUR_ETUDES", ecole.classe_b).await;
    let siens = banc.parcourir(TITULAIRES, &limite, 1).await;
    assert_eq!(siens[0]["class"]["id"], json!(ecole.classe_b));
    banc.parcourir(COURS, &limite, 0).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_comptes_a_rattacher_se_lisent_page_par_page_et_se_cherchent() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let existants: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tenant_memberships WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("comptes de l'école");
    executer(
        &banc,
        "WITH comptes AS (
             INSERT INTO users (id, email, password_hash, status)
             SELECT gen_random_uuid(), 'no' || n || 'z.' || $1::text || '@example.rdc', '!', 'active'
               FROM generate_series(1, 101) n RETURNING id)
         INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner)
         SELECT gen_random_uuid(), $1, id, 'active', false FROM comptes",
        &[],
    )
    .await;
    let total = 101 + usize::try_from(existants).expect("nombre");
    let comptes = banc.parcourir(COMPTES, &banc.directeur, total).await;
    assert_eq!(comptes[0]["linkable"], true, "les libres d'abord");
    assert_eq!(comptes[total - 1]["linkable"], false);

    let trouve = banc
        .parcourir(&format!("{COMPTES}?q=NO77Z"), &banc.directeur, 1)
        .await;
    assert!(trouve[0]["email"].as_str().unwrap().starts_with("no77z."));
    // Le nom de la personne rattachée, sans accents et dans n'importe quel ordre.
    let trouve = banc
        .parcourir(&format!("{COMPTES}?q=GRACE%20kalala"), &banc.directeur, 1)
        .await;
    assert_eq!(trouve[0]["user_id"], json!(ecole.enseignant.user_id));
    assert_eq!(trouve[0]["linked_person"]["display_name"], "Kalala Grâce");
}
