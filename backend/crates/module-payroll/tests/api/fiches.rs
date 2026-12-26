//! Fiches de paie : figées, numérotées, réservées à l'intéressé et aux rôles
//! de paie (US-14-06, BR-PAY-07).

use axum::http::{StatusCode, header};
use chrono::Months;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::outils::{CYCLES, MES_FICHES, Paie, garder_apercu, uuid};

const LOGO: &str = "iVBORw0KGgoAAAANSUhEUgAAACgAAAAoCAIAAAADnC86AAAAMUlEQVR42u3NMQ0AAAgDsDnAIBrwf2KChKdJ/6Z6XkQsFovFYrFYLBaLxWKxWCy+ixd9Y0yM4+5LRQAAAABJRU5ErkJggg==";

/// Images contenues dans un fichier PDF.
fn images(pdf: &[u8]) -> usize {
    let motif = b"/Subtype /Image";
    pdf.windows(motif.len())
        .filter(|fenetre| fenetre == motif)
        .count()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_employe_ne_consulte_que_ses_propres_fiches() {
    let paie = Paie::nouvelle().await;
    let (aline, benoit) = (
        paie.banc.compte("ENSEIGNANT").await,
        paie.banc.compte("ENSEIGNANT").await,
    );
    for (nom, compte) in [("Kabila", &aline), ("Mbuyi", &benoit)] {
        let employe = paie.employe(nom, "Essai", Some(compte.user_id)).await;
        paie.contrat(employe, 40_000, "USD").await;
    }
    let (statut, corps) = paie.lire(MES_FICHES, &aline).await;
    assert_eq!((statut, &corps["items"]), (StatusCode::OK, &json!([])));
    let cycle = paie.cycle_verse().await;

    let (_, corps) = paie.lire(MES_FICHES, &aline).await;
    let fiches = corps["items"].as_array().expect("fiches");
    assert_eq!(fiches.len(), 1);
    assert_eq!(
        fiches[0]["net_minor"], 40_000,
        "son salaire, sans permission"
    );
    let mienne = format!("/api/v1/payroll/payslips/{}", uuid(&fiches[0]["id"]));
    let (statut, fiche) = paie.lire(&mienne, &aline).await;
    assert_eq!(statut, StatusCode::OK, "{fiche}");
    assert_eq!(fiche["employee"]["display_name"], "Kabila Essai");
    assert_eq!(
        (&fiche["own"], &fiche["totals"]["net_minor"]),
        (&json!(true), &json!(40_000))
    );

    // Ni un collègue, ni la direction sans `salary.read` : `404`.
    for compte in [&benoit, &paie.directeur] {
        for chemin in [mienne.clone(), format!("{mienne}/pdf")] {
            let (statut, _, _) = paie
                .banc
                .appeler_brut("GET", &chemin, Some(compte), None, &[])
                .await;
            assert_eq!(statut, StatusCode::NOT_FOUND, "{chemin}");
        }
    }
    let (statut, _) = paie.lire(&mienne, &paie.comptable).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(paie.banc.audits("payslip.downloaded").await, 2);

    let prevenus: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications
         WHERE tenant_id = $1 AND notification_type = 'payroll.payslip_available'
           AND body !~ '[0-9]{3,}[,.]' AND recipient_user_id = ANY($2)",
    )
    .bind(paie.banc.tenant)
    .bind([aline.user_id, benoit.user_id])
    .fetch_one(&paie.banc.admin)
    .await
    .expect("notifications");
    assert_eq!(prevenus, 2);
    assert_eq!(paie.lignes(cycle).await.len(), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_fiches_d_un_employe_se_retrouvent_depuis_son_dossier() {
    let paie = Paie::nouvelle().await;
    let aline = paie.banc.compte("ENSEIGNANT").await;
    let employe = paie.employe("Kabila", "Aline", Some(aline.user_id)).await;
    paie.contrat(employe, 40_000, "USD").await;
    paie.salarie("Mbuyi", 60_000).await;
    let chemin = format!("/api/v1/payroll/employees/{employe}/payslips");
    let vide = paie.voir(&chemin).await;
    assert_eq!((&vide["items"], &vide["total"]), (&json!([]), &json!(0)));

    // Deux mois versés, le plus ancien d'abord.
    let avant = paie.debut - Months::new(1);
    let mois = json!({ "period_start": avant, "period_end": paie.debut.pred_opt() });
    let (statut, corps) = paie.poster(CYCLES, &paie.comptable, mois).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let ancien = uuid(&corps["id"]);
    paie.calculer(ancien).await;
    paie.approuver(ancien).await;
    paie.verser(ancien).await;
    paie.cycle_verse().await;

    // Les siennes seulement, de la plus récente à la plus ancienne, page par page.
    let liste = paie.voir(&chemin).await;
    assert_eq!(liste["total"], 2);
    let debuts: Vec<&Value> = liste["items"]
        .as_array()
        .expect("fiches")
        .iter()
        .map(|fiche| &fiche["period_start"])
        .collect();
    assert_eq!(debuts, [&json!(paie.debut), &json!(avant)]);
    assert_eq!(liste["items"][0]["net_minor"], 40_000);
    let seconde = paie.voir(&format!("{chemin}?page=2&page_size=1")).await;
    assert_eq!(seconde["total"], 2);
    assert_eq!(seconde["items"], json!([liste["items"][1]]));
    let pdf = format!(
        "/api/v1/payroll/payslips/{}/pdf",
        uuid(&liste["items"][0]["id"])
    );
    let (statut, _, octets) = paie
        .banc
        .appeler_brut("GET", &pdf, Some(&paie.comptable), None, &[])
        .await;
    assert!(statut == StatusCode::OK && octets.starts_with(b"%PDF-"));

    // Ni la direction sans `salary.read`, ni une comptable limitée à une classe, ni
    // l'employée, qui a sa propre liste ; une autre école ne connaît pas l'employé.
    let limitee = paie.comptable_limitee().await;
    let (_, etranger) = paie.banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&paie.directeur, StatusCode::FORBIDDEN),
        (&limitee, StatusCode::FORBIDDEN),
        (&aline, StatusCode::FORBIDDEN),
        (&etranger, StatusCode::NOT_FOUND),
    ] {
        let (statut, corps) = paie.lire(&chemin, compte).await;
        assert_eq!(statut, attendu, "{corps}");
    }
    let inconnu = format!("/api/v1/payroll/employees/{}/payslips", Uuid::now_v7());
    let (statut, _) = paie.lire(&inconnu, &paie.comptable).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (_, siennes) = paie.lire(MES_FICHES, &aline).await;
    assert_eq!(siennes["items"], liste["items"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_fiche_est_numerotee_figee_et_imprimable() {
    let paie = Paie::nouvelle().await;
    sqlx::query(
        "INSERT INTO schools (id, tenant_id, name, address, commune, phone)
         VALUES (gen_random_uuid(), $1, 'Complexe scolaire Lumière', 'Avenue de l''École 12',
                 'Gombe', '+243 810 000 000')",
    )
    .bind(paie.banc.tenant)
    .execute(&paie.banc.admin)
    .await
    .expect("école");
    sqlx::query(
        "WITH logo AS (
             INSERT INTO school_images (id, tenant_id, kind, mime_type, content, sha256, width,
                                        height, uploaded_by)
             VALUES (gen_random_uuid(), $1, 'logo', 'image/png', decode($2, 'base64'), '-', 40,
                     40, $3)
             RETURNING id)
         UPDATE schools SET logo_image_id = logo.id FROM logo WHERE tenant_id = $1",
    )
    .bind(paie.banc.tenant)
    .bind(LOGO)
    .bind(paie.banc.directeur.user_id)
    .execute(&paie.banc.admin)
    .await
    .expect("logo");
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    paie.salarie("Mbuyi", 60_000).await;
    paie.pourcentage(contrat, "PRIME", "earning", "10").await;
    paie.pourcentage(contrat, "RET", "deduction", "4").await;
    paie.pourcentage(contrat, "PAT", "employer_contribution", "3")
        .await;
    paie.avance(employe, 5_000).await;
    let cycle = paie.cycle_verse().await;
    let lignes = paie.lignes(cycle).await;
    let annee = paie.debut.format("%Y");
    assert_eq!(lignes[0]["payslip"]["number"], format!("FDP-{annee}-00001"));
    assert_eq!(lignes[1]["payslip"]["number"], format!("FDP-{annee}-00002"));

    let chemin = format!(
        "/api/v1/payroll/payslips/{}",
        uuid(&lignes[0]["payslip"]["id"])
    );
    let avant = paie.voir(&chemin).await;
    assert_eq!(avant["school"]["name"], "Complexe scolaire Lumière");
    assert_eq!(avant["lines"].as_array().map(Vec::len), Some(5));
    let telechargement = format!("{chemin}/pdf");
    let (statut, entetes, octets) = paie
        .banc
        .appeler_brut("GET", &telechargement, Some(&paie.comptable), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(entetes[header::CONTENT_TYPE], "application/pdf");
    assert!(octets.starts_with(b"%PDF-"));
    assert_eq!(images(&octets), 1, "le logo du jour de l'émission");
    garder_apercu("fiche-de-paie.pdf", &octets);

    // Un nom, un salaire ou un logo qui change ensuite ne réécrit pas la fiche
    // émise.
    sqlx::query("UPDATE schools SET logo_image_id = NULL WHERE tenant_id = $1")
        .bind(paie.banc.tenant)
        .execute(&paie.banc.admin)
        .await
        .expect("logo retiré");
    sqlx::query(
        "UPDATE persons SET last_name = 'Autre' FROM employees e
         WHERE e.person_id = persons.id AND e.id = $1",
    )
    .bind(employe)
    .execute(&paie.banc.admin)
    .await
    .expect("nom modifié");
    assert_eq!(paie.voir(&chemin).await, avant);
    let (_, _, encore) = paie
        .banc
        .appeler_brut("GET", &telechargement, Some(&paie.comptable), None, &[])
        .await;
    assert_eq!(encore, octets, "mêmes octets à chaque impression");

    // Altérée en base, elle n'est plus délivrée.
    sqlx::query(
        "UPDATE payslips SET snapshot = jsonb_set(snapshot, '{totals,net_minor}', '99999')
         WHERE id = $1",
    )
    .bind(uuid(&avant["id"]))
    .execute(&paie.banc.admin)
    .await
    .expect("altération");
    let (statut, corps) = paie.lire(&chemin, &paie.comptable).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYSLIP_INTEGRITY"))
    );
    let (statut, _, _) = paie
        .banc
        .appeler_brut("GET", &telechargement, Some(&paie.comptable), None, &[])
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_fiche_en_francs_montre_l_equivalent_et_le_taux() {
    let paie = Paie::nouvelle().await;
    let employe = paie.employe("Mbuyi", "Benoît", None).await;
    paie.contrat(employe, 1_000_000, "CDF").await;
    paie.taux("2850").await;
    let cycle = paie.cycle_verse().await;
    let ligne = &paie.lignes(cycle).await[0];
    let chemin = format!("/api/v1/payroll/payslips/{}", uuid(&ligne["payslip"]["id"]));
    let fiche: Value = paie.voir(&chemin).await;
    assert_eq!(fiche["exchange_rate"]["rate"], "2850");
    assert_eq!(fiche["totals"]["base_net_minor"], 35_088);
    assert_eq!(
        (&fiche["currency"], &fiche["base_currency"]),
        (&json!("CDF"), &json!("USD"))
    );
    let (statut, _, octets) = paie
        .banc
        .appeler_brut(
            "GET",
            &format!("{chemin}/pdf"),
            Some(&paie.comptable),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert!(octets.starts_with(b"%PDF-"));
    assert_eq!(images(&octets), 0, "école sans logo");
}
