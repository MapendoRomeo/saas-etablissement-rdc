//! Versement salarié par salarié (US-14-05) : virement refusé, revenu, refait.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Compte, textes_du_pdf};
use uuid::Uuid;

use crate::outils::{
    AVANCES, CYCLES, MES_FICHES, MOTIF_BANCAIRE, Paie, codes, montants_visibles, uuid,
};

const ECHEC: &str = "payroll.payment_failed";
/// Avis à l'employé : ce que devient sa fiche.
const SUITE: &str = "payroll.payslip_updated";
const DISPONIBLE: &str = "payroll.payslip_available";

/// Empreinte et contenu figés d'une fiche, lus en base.
async fn fige(paie: &Paie, fiche: Uuid) -> (Value, String) {
    sqlx::query_as("SELECT snapshot, checksum FROM payslips WHERE id = $1")
        .bind(fiche)
        .fetch_one(&paie.banc.admin)
        .await
        .expect("fiche")
}

async fn imprimer(paie: &Paie, fiche: Uuid, compte: &Compte) -> String {
    let chemin = format!("/api/v1/payroll/payslips/{fiche}/pdf");
    let (statut, _, octets) = paie
        .banc
        .appeler_brut("GET", &chemin, Some(compte), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK);
    textes_du_pdf(&octets).join(" ")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_virement_refuse_laisse_la_fiche_due_et_signalee_jusqu_a_son_versement() {
    let paie = Paie::nouvelle().await;
    let aline = paie.banc.compte("ENSEIGNANT").await;
    let kabila = paie.employe("Kabila", "Aline", Some(aline.user_id)).await;
    paie.contrat(kabila, 40_000, "USD").await;
    paie.salarie("Mbuyi", 60_000).await;
    let avance = paie.avance(kabila, 5_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let refusee = uuid(&paie.lignes(cycle).await[0]["id"]);

    let corps = paie.verser_sauf(cycle, &[refusee]).await;
    assert_eq!(corps["status"], "partially_paid");
    assert_eq!(
        corps["unpaid"],
        json!([{ "currency": "USD", "employee_count": 1, "net_minor": 35_000 }]),
        "le nombre et le montant dus"
    );
    assert_eq!(
        corps["payment"]["base_amount_minor"], 60_000,
        "ce qui est parti"
    );
    let lignes = paie.lignes(cycle).await;
    let due = &lignes[0]["payslip"];
    assert_eq!(due["payment_status"], "pending");
    assert_eq!(due["payments"][0]["status"], "failed");
    assert_eq!(due["payments"][0]["failure_reason"], MOTIF_BANCAIRE);
    assert_eq!(due["payments"][0]["reference"], "VIR-2026-0042");
    assert_eq!(lignes[1]["payslip"]["payment_status"], "paid");
    assert_eq!(
        paie.reste(avance).await.0,
        5_000,
        "rien n'est retenu sans versement"
    );
    let avances = paie.voir(AVANCES).await;
    assert_eq!(
        avances["items"][0]["reserved_minor"], 5_000,
        "mais c'est promis"
    );
    assert_eq!(avances["items"][0]["can_cancel"], false);

    // L'accueil de la paie et les filtres le montrent tant qu'il en reste.
    let liste = paie.voir(&format!("{CYCLES}?status=paid")).await;
    assert_eq!(liste["total"], 0, "ce cycle n'est pas entièrement versé");
    assert_eq!(
        liste["unpaid_runs"][0]["employee_count"], 1,
        "signalé quel que soit le filtre : {liste}"
    );
    let incomplets = paie.voir(&format!("{CYCLES}?status=partially_paid")).await;
    assert_eq!(incomplets["total"], 1);
    let restent = paie
        .voir(&format!("{CYCLES}/{cycle}/items?payment_status=pending"))
        .await;
    assert_eq!(
        (&restent["total"], &restent["items"][0]["id"]),
        (&json!(1), &json!(refusee))
    );
    for payeur in [&paie.payeuse, &paie.comptable] {
        let avis = paie.banc.notifications(payeur, ECHEC).await;
        assert_eq!(avis.len(), 1);
        assert_eq!(
            avis[0].1.as_deref(),
            Some(&*format!("/personnel/paie/{cycle}"))
        );
        assert!(!avis[0].0.contains("Kabila") && !avis[0].0.contains(MOTIF_BANCAIRE));
    }
    assert!(
        paie.banc
            .notifications(&paie.directeur, ECHEC)
            .await
            .is_empty()
    );
    assert_eq!(paie.banc.audits("payroll.payslip_payment_failed").await, 1);

    // L'intéressée lit l'attente, jamais le motif de la banque.
    let fiche = uuid(&due["id"]);
    let avant = fige(&paie, fiche).await;
    let (_, mienne) = paie.lire(MES_FICHES, &aline).await;
    assert_eq!(mienne["items"][0]["payment_status"], "pending");
    assert_eq!(mienne["items"][0]["payment_date"], Value::Null);
    let chemin = format!("/api/v1/payroll/payslips/{fiche}");
    let (_, detail) = paie.lire(&chemin, &aline).await;
    assert_eq!(
        (&detail["payment_status"], &detail["payment"]),
        (&json!("pending"), &Value::Null)
    );
    let imprime = imprimer(&paie, fiche, &aline).await;
    assert!(imprime.contains("En attente de versement."), "{imprime}");
    for texte in [mienne.to_string(), detail.to_string(), imprime] {
        assert!(
            !texte.contains(MOTIF_BANCAIRE),
            "motif bancaire visible : {texte}"
        );
    }

    let corps = paie.verser_fiche(fiche).await;
    assert_eq!(corps["payment_status"], "paid");
    assert_eq!(
        corps["payments"].as_array().map(Vec::len),
        Some(2),
        "l'échec reste lisible"
    );
    assert_eq!(paie.reste(avance).await, (0, "repaid".into()));
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(
        (&corps["status"], &corps["unpaid"]),
        (&json!("paid"), &json!([]))
    );
    assert_eq!(paie.voir(CYCLES).await["unpaid_runs"], json!([]));
    assert_eq!(paie.banc.audits("payroll.payslip_paid").await, 1);
    let (_, mienne) = paie.lire(MES_FICHES, &aline).await;
    assert_eq!(mienne["items"][0]["payment_status"], "paid");
    assert!(mienne["items"][0]["payment_date"].is_string());
    assert!(
        imprimer(&paie, fiche, &aline)
            .await
            .contains("référence VIR-2026-0043")
    );
    assert_eq!(fige(&paie, fiche).await, avant, "l'empreinte n'a pas bougé");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_versements_simultanes_de_la_meme_fiche_n_en_font_qu_un() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let avance = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let ligne = uuid(&paie.lignes(cycle).await[0]["id"]);
    paie.verser_sauf(cycle, &[ligne]).await;
    let fiche = paie.fiches(cycle).await[0];

    let corps = json!({ "payment_method_id": paie.mode, "reference": "VIR-2026-0050" });
    let (cle, autre) = (Uuid::now_v7().to_string(), Uuid::now_v7().to_string());
    let verser = |cle| paie.sur_la_fiche(fiche, "payment", &paie.payeuse, corps.clone(), cle);
    let ((a, _), (b, _), (c, _)) = tokio::join!(verser(&cle), verser(&cle), verser(&autre));
    let mut statuts = [a, b, c].map(|statut| statut.as_u16());
    statuts.sort_unstable();
    // La clé répétée rejoue la même réponse ; l'autre est refusée, ou gagne seule.
    assert!(
        statuts == [201, 201, 409] || statuts == [201, 409, 409],
        "{statuts:?}"
    );
    let versees: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payslip_payments WHERE payslip_id = $1 AND status = 'paid'",
    )
    .bind(fiche)
    .fetch_one(&paie.banc.admin)
    .await
    .expect("décompte");
    assert_eq!(versees, 1);
    assert_eq!(
        paie.reste(avance).await,
        (0, "repaid".into()),
        "retenue une seule fois"
    );
    assert_eq!(paie.banc.audits("payroll.payslip_paid").await, 1);
    let nouvelle = Uuid::now_v7().to_string();
    let (statut, reponse) = verser(&nouvelle).await;
    assert_eq!(
        (statut, &reponse["code"]),
        (StatusCode::CONFLICT, &json!("PAYSLIP_ALREADY_PAID"))
    );
    // La base refuse aussi un second versement, et la réécriture du premier.
    for sql in [
        "INSERT INTO payslip_payments (id, tenant_id, payslip_id, status, payment_method_id,
             payment_method_name, reference, payment_date, recorded_by)
         SELECT gen_random_uuid(), tenant_id, payslip_id, status, payment_method_id,
                payment_method_name, reference, payment_date, recorded_by
         FROM payslip_payments WHERE payslip_id = $1 AND status = 'paid'",
        "UPDATE payslip_payments SET reference = 'x' WHERE payslip_id = $1",
        "DELETE FROM payslip_payments WHERE payslip_id = $1",
    ] {
        let direct = sqlx::query(sql).bind(fiche).execute(&paie.banc.admin).await;
        assert!(direct.is_err(), "accepté : {sql}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_virement_revenu_retablit_l_avance_et_la_fiche_se_verse_de_nouveau() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let avance = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle_verse().await;
    let fiche = paie.fiches(cycle).await[0];
    assert_eq!(paie.reste(avance).await, (0, "repaid".into()));

    let corps = paie.signaler_retour(fiche).await;
    assert_eq!(corps["payment_status"], "pending");
    assert_eq!(
        paie.reste(avance).await,
        (5_000, "approved".into()),
        "redevenue due"
    );
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(corps["status"], "partially_paid");
    assert_eq!(paie.banc.notifications(&paie.payeuse, ECHEC).await.len(), 1);
    let motif = json!({ "reason": "Compte bloqué" });
    let (statut, corps) = paie
        .sur_la_fiche(
            fiche,
            "payment/fail",
            &paie.payeuse,
            motif,
            &Uuid::now_v7().to_string(),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYSLIP_NOT_PAID"))
    );

    // Le cycle du mois suivant ne retient pas une avance déjà promise à cette fiche.
    let suivant = json!({
        "period_start": paie.fin + chrono::Days::new(1),
        "period_end": paie.debut + chrono::Months::new(2) - chrono::Days::new(1),
    });
    let (statut, corps) = paie.poster(CYCLES, &paie.comptable, suivant).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let suivant = uuid(&corps["id"]);
    paie.calculer(suivant).await;
    assert_eq!(paie.lignes(suivant).await[0]["advances_minor"], 0);

    paie.verser_fiche(fiche).await;
    assert_eq!(paie.reste(avance).await, (0, "repaid".into()));
    let ligne = &paie.lignes(cycle).await[0];
    let tentatives: Vec<&str> = ligne["payslip"]["payments"]
        .as_array()
        .expect("tentatives")
        .iter()
        .filter_map(|tentative| tentative["reference"].as_str())
        .collect();
    assert_eq!(
        tentatives,
        ["VIR-2026-0043", "VIR-2026-0042"],
        "références gardées"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seule_une_troisieme_personne_identifiee_verse_ou_signale_une_fiche() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let proprietaire = &paie.banc.directeur;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    let (statut, corps) = paie.approuver_par(cycle, proprietaire).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let ligne = uuid(&paie.lignes(cycle).await[0]["id"]);
    paie.verser_sauf(cycle, &[ligne]).await;
    let fiche = paie.fiches(cycle).await[0];
    let versement = json!({ "payment_method_id": paie.mode, "reference": "VIR-2026-0051" });
    let motif = json!({ "reason": MOTIF_BANCAIRE });
    for (action, corps) in [("payment", &versement), ("payment/fail", &motif)] {
        // La comptable a créé le cycle, le propriétaire l'a approuvé.
        for compte in [&paie.comptable, proprietaire] {
            let cle = Uuid::now_v7().to_string();
            let (statut, reponse) = paie
                .sur_la_fiche(fiche, action, compte, corps.clone(), &cle)
                .await;
            assert_eq!(
                (statut, &reponse["code"]),
                (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES")),
                "{action}"
            );
        }
        let cle = Uuid::now_v7().to_string();
        let (statut, _) = paie
            .sur_la_fiche(fiche, action, &paie.directeur, corps.clone(), &cle)
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "sans `payroll.pay`");
        let chemin = format!("/api/v1/payroll/payslips/{fiche}/{action}");
        let (statut, reponse) = paie
            .banc
            .appeler_avec(
                "POST",
                &chemin,
                &paie.payeuse,
                Some(corps.clone()),
                &[("Idempotency-Key", &cle)],
            )
            .await;
        assert_eq!(
            (statut, &reponse["code"]),
            (StatusCode::UNAUTHORIZED, &json!("STEP_UP_REQUIRED"))
        );
        let (statut, _) = paie.poster(&chemin, &paie.payeuse, corps.clone()).await;
        assert_eq!(statut, StatusCode::BAD_REQUEST, "sans clé d'idempotence");
    }
    // L'écran le dit avant le bouton.
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(corps["actions"]["pay_payslip"]["allowed"], false);
    assert!(corps["actions"]["pay_payslip"]["reason"].is_string());
    let (_, corps) = paie.lire(&format!("{CYCLES}/{cycle}"), &paie.payeuse).await;
    assert_eq!(corps["actions"]["pay_payslip"]["allowed"], true);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_virement_refuse_designe_une_paie_du_cycle_et_dit_pourquoi() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    paie.salarie("Mbuyi", 60_000).await;
    paie.avance(employe, 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let lignes = paie.lignes(cycle).await;
    let (sans_net, avec_net) = (&lignes[0]["id"], &lignes[1]["id"]);
    assert_eq!(lignes[0]["net_minor"], 0, "l'avance prend tout le salaire");
    let mut corps = paie.versement(cycle).await;
    corps["failures"] = json!([
        { "item_id": Uuid::now_v7(), "reason": MOTIF_BANCAIRE },
        { "item_id": sans_net, "reason": MOTIF_BANCAIRE },
        { "item_id": avec_net, "reason": " " },
        { "item_id": avec_net, "reason": MOTIF_BANCAIRE },
    ]);
    let cle = Uuid::now_v7().to_string();
    let (statut, reponse) = paie.verser_avec(cycle, &paie.payeuse, corps, &cle).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let details = reponse["details"].to_string();
    for champ in [
        "failures.0.item_id",
        "failures.1.item_id",
        "failures.2.reason",
        "failures.3.item_id",
    ] {
        assert!(details.contains(champ), "{champ} absent de {details}");
    }

    // Une fiche sans rien à verser est réglée avec le cycle : rien ne peut revenir.
    paie.verser(cycle).await;
    let fiche = paie.fiches(cycle).await[0];
    let motif = json!({ "reason": MOTIF_BANCAIRE });
    let cle = Uuid::now_v7().to_string();
    let (statut, reponse) = paie
        .sur_la_fiche(fiche, "payment/fail", &paie.payeuse, motif, &cle)
        .await;
    assert_eq!(
        (statut, &reponse["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("PAYSLIP_NOTHING_TO_PAY")
        )
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_sommes_dues_se_comptent_par_devise_et_se_masquent_sans_le_droit_aux_salaires() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let francs = paie.employe("Mbuyi", "Benoît", None).await;
    paie.contrat(francs, 1_000_000, "CDF").await;
    paie.taux("2850").await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let lignes = paie.lignes(cycle).await;
    let toutes: Vec<Uuid> = lignes.iter().map(|ligne| uuid(&ligne["id"])).collect();
    let corps = paie.verser_sauf(cycle, &toutes).await;
    assert_eq!(corps["payment"]["base_amount_minor"], 0, "rien n'est parti");
    assert_eq!(
        corps["unpaid"],
        json!([
            { "currency": "CDF", "employee_count": 1, "net_minor": 1_000_000 },
            { "currency": "USD", "employee_count": 1, "net_minor": 40_000 },
        ]),
        "jamais additionnées"
    );
    // La direction approuve : elle voit les sommes du cycle, pas celle de chacun.
    let chemin = format!("{CYCLES}/{cycle}/items?payment_status=pending");
    let (statut, corps) = paie.lire(&chemin, &paie.directeur).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["total"], 2);
    assert_eq!(montants_visibles(&corps), Vec::<String>::new());
    // Une somme due est souvent celle d'une seule personne, nommée à côté.
    for chemin in [CYCLES.to_string(), format!("{CYCLES}/{cycle}")] {
        let (_, corps) = paie.lire(&chemin, &paie.directeur).await;
        let detail = corps.get("items").map_or(&corps, |cycles| &cycles[0]);
        assert_eq!(detail["unpaid"][0]["employee_count"], 1, "{chemin}");
        for partie in ["unpaid", "payment"] {
            assert_eq!(
                montants_visibles(&detail[partie]),
                Vec::<String>::new(),
                "{partie}, {chemin}"
            );
        }
    }

    let fiche = paie.fiches(cycle).await[1];
    paie.verser_fiche(fiche).await;
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(corps["unpaid"].as_array().map(Vec::len), Some(1));
    assert_eq!(corps["unpaid"][0]["currency"], "USD");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_salaire_encore_du_arrete_son_correctif_sans_bloquer_les_autres() {
    let paie = Paie::nouvelle().await;
    let (du, contrat) = paie.salarie("Kabila", 40_000).await;
    let (_, autre) = paie.salarie("Mbuyi", 60_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let ligne = uuid(&paie.lignes(cycle).await[0]["id"]);
    paie.verser_sauf(cycle, &[ligne]).await;
    // Kabila devrait moins, Mbuyi plus : sans versement, rien n'est trop perçu.
    paie.pourcentage(contrat, "ABS", "deduction", "15").await;
    paie.pourcentage(autre, "PRIME", "earning", "10").await;

    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{cycle}/correct"),
            &paie.comptable,
            json!({ "reason": "Primes et retenues oubliées" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let correctif = uuid(&corps["id"]);
    let corps = paie.calculer(correctif).await;
    assert_eq!(codes(&corps, "blocking"), ["PAYSLIP_UNPAID"]);
    assert!(!codes(&corps, "warning").contains(&"OVERPAID".to_string()));
    assert_eq!(corps["employee_count"], 1);
    // Une fois la fiche versée, l'écart est réel et se constate.
    paie.verser_fiche(paie.fiches(cycle).await[0]).await;
    let corps = paie.calculer(correctif).await;
    assert!(
        codes(&corps, "blocking").is_empty(),
        "{}",
        corps["findings"]
    );
    let lignes = paie.lignes(correctif).await;
    assert_eq!(
        (&lignes[0]["employee"]["id"], &lignes[0]["overpaid_minor"]),
        (&json!(du), &json!(6_000))
    );
    assert_eq!(lignes[1]["net_minor"], 6_000);
    paie.approuver(correctif).await;
    paie.verser(correctif).await;
    let dettes = paie
        .voir(&format!("{AVANCES}?origin_run_id={correctif}"))
        .await;
    assert_eq!(
        (&dettes["total"], &dettes["items"][0]["remaining_minor"]),
        (&json!(1), &json!(6_000))
    );
}

/// Fiche, état, mode, référence, date et auteur de chaque versement d'un cycle.
async fn versements(
    paie: &Paie,
    cycle: Uuid,
) -> Vec<(Uuid, String, String, String, chrono::NaiveDate, Uuid)> {
    sqlx::query_as(
        "SELECT v.payslip_id, v.status, v.payment_method_name, v.reference, v.payment_date,
                v.recorded_by
         FROM payslip_payments v
         JOIN payslips f ON f.id = v.payslip_id
         JOIN payroll_items i ON i.id = f.payroll_item_id
         WHERE i.payroll_run_id = $1 ORDER BY f.number",
    )
    .bind(cycle)
    .fetch_all(&paie.banc.admin)
    .await
    .expect("versements")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_paie_versee_avant_la_migration_garde_son_versement_sur_chaque_fiche() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    paie.salarie("Mbuyi", 60_000).await;
    let avance = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle_verse().await;
    let mut attendus = versements(&paie, cycle).await;
    assert_eq!(attendus.len(), 2);
    // Une fiche d'alors figeait le nom du mode, qui a pu changer depuis.
    attendus[0].2 = "Ancien virement".into();

    let reprise = include_str!("../../../../migrations/0059_paie_versements.sql")
        .split(';')
        .find(|instruction| instruction.contains("INSERT INTO payslip_payments"))
        .expect("reprise des versements");
    let mut tx = paie.banc.admin.begin().await.expect("transaction");
    for sql in [
        "SET LOCAL session_replication_role = replica".to_string(),
        format!(
            "DELETE FROM payslip_payments WHERE tenant_id = '{}'",
            paie.banc.tenant
        ),
        format!(
            "UPDATE payslips SET snapshot = snapshot || '{{\"payment\": {{\"method\": \"Ancien virement\"}}}}'
             WHERE id = '{}'",
            attendus[0].0
        ),
        format!("{reprise} WHERE v.tenant_id = '{}'", paie.banc.tenant),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&mut *tx)
            .await
            .expect("base d'avant la migration, puis sa reprise");
    }
    tx.commit().await.expect("validation");
    assert_eq!(versements(&paie, cycle).await, attendus);

    // Elle vit ensuite comme les autres : son virement peut encore revenir.
    paie.signaler_retour(attendus[0].0).await;
    assert_eq!(paie.reste(avance).await, (5_000, "approved".into()));
    paie.verser_fiche(attendus[0].0).await;
    assert_eq!(paie.reste(avance).await, (0, "repaid".into()));
}

/// Document de l'école, lisible par la comptabilité ou seulement restreint.
async fn piece(paie: &Paie, acces: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO documents
             (id, tenant_id, owner_type, category, title, original_filename, mime_type, size_bytes,
              storage_path, checksum_sha256, access_level, status, scan_result, scanned_at,
              uploaded_by)
         VALUES ($1, $2, 'school', 'other', 'Bordereau', 'bordereau.pdf', 'application/pdf', 10,
                 $3, repeat('0', 64), $4, 'available', 'clean', now(), $5)",
    )
    .bind(id)
    .bind(paie.banc.tenant)
    .bind(id.to_string())
    .bind(acces)
    .bind(paie.banc.directeur.user_id)
    .execute(&paie.banc.admin)
    .await
    .expect("document");
    id
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_preuve_d_un_versement_est_lisible_par_qui_la_cite_et_se_garde() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle_verse().await;
    let fiche = paie.fiches(cycle).await[0];
    paie.signaler_retour(fiche).await;
    let (lisible, restreinte) = (
        piece(&paie, "staff").await,
        piece(&paie, "restricted").await,
    );
    let verser = async |document: Uuid| {
        let corps = json!({
            "payment_method_id": paie.mode, "reference": "VIR-2026-0060", "document_id": document,
        });
        let cle = Uuid::now_v7().to_string();
        paie.sur_la_fiche(fiche, "payment", &paie.payeuse, corps, &cle)
            .await
    };
    for inconnue in [restreinte, Uuid::now_v7()] {
        let (statut, corps) = verser(inconnue).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(
            corps["details"].to_string().contains("document_id"),
            "{corps}"
        );
    }
    let (statut, corps) = verser(lisible).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["payments"][0]["document_id"], json!(lisible));
    let chemin = format!("/api/v1/payroll/payslips/{fiche}");
    assert_eq!(
        paie.voir(&chemin).await["payment"]["document_id"],
        json!(lisible)
    );
    let (statut, corps) = paie
        .banc
        .appeler(
            "DELETE",
            &format!("/api/v1/documents/{lisible}"),
            &paie.banc.directeur,
            None,
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("DOCUMENT_IN_USE"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_employe_est_prevenu_d_un_salaire_reste_du_puis_de_son_versement() {
    let paie = Paie::nouvelle().await;
    let aline = paie.banc.compte("ENSEIGNANT").await;
    let benoit = paie.banc.compte("ENSEIGNANT").await;
    for (nom, compte) in [("Kabila", &aline), ("Mbuyi", &benoit)] {
        let employe = paie.employe(nom, "Essai", Some(compte.user_id)).await;
        paie.contrat(employe, 40_000, "USD").await;
    }
    let cycle = paie.cycle().await;
    let libelle = paie.calculer(cycle).await["period_label"].clone();
    let libelle = libelle.as_str().expect("libellé");
    paie.approuver(cycle).await;
    let refusee = uuid(&paie.lignes(cycle).await[0]["id"]);
    paie.verser_sauf(cycle, &[refusee]).await;

    // « Disponible » ne part qu'à qui est payé ; l'autre apprend que son salaire
    // lui reste dû.
    let avis = async |compte, type_code| paie.banc.notifications(compte, type_code).await;
    assert!(avis(&aline, DISPONIBLE).await.is_empty());
    assert_eq!(avis(&benoit, DISPONIBLE).await.len(), 1);
    assert!(avis(&benoit, SUITE).await.is_empty());
    let recus = avis(&aline, SUITE).await;
    assert_eq!(recus.len(), 1);
    assert!(
        recus[0].0.starts_with("Salaire en attente de versement"),
        "{recus:?}"
    );

    let fiche = paie.fiches(cycle).await[0];
    paie.verser_fiche(fiche).await;
    paie.signaler_retour(fiche).await;
    paie.verser_fiche(fiche).await;
    let recus = avis(&aline, SUITE).await;
    let titres: Vec<bool> = recus
        .iter()
        .map(|(texte, ..)| texte.starts_with("Salaire versé"))
        .collect();
    assert_eq!(titres, [false, true, false, true], "{recus:?}");
    for (texte, lien, donnees) in &recus {
        assert!(texte.contains(libelle), "{texte}");
        assert!(!texte.contains(MOTIF_BANCAIRE), "motif bancaire : {texte}");
        let sans_periode = texte.replace(libelle, "");
        assert!(
            !sans_periode.contains(|c: char| c.is_ascii_digit()),
            "montant : {texte}"
        );
        assert_eq!(lien.as_deref(), Some("/compte/fiches-de-paie"));
        assert_eq!(donnees, &json!({ "run_id": cycle }));
    }
    assert!(
        avis(&benoit, SUITE).await.is_empty(),
        "rien pour un collègue"
    );
}

/// La pièce ne se cite qu'à qui peut l'ouvrir, sur l'écran du cycle comme sur
/// celui de la fiche.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_piece_d_un_versement_se_tait_pour_qui_ne_peut_pas_l_ouvrir() {
    let paie = Paie::nouvelle().await;
    let aline = paie.banc.compte("ENSEIGNANT").await;
    let employe = paie.employe("Kabila", "Aline", Some(aline.user_id)).await;
    paie.contrat(employe, 40_000, "USD").await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let document = piece(&paie, "staff").await;
    let mut corps = paie.versement(cycle).await;
    corps["document_id"] = json!(document);
    let cle = Uuid::now_v7().to_string();
    let (statut, corps) = paie.verser_avec(cycle, &paie.payeuse, corps, &cle).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["payment"]["document_id"], json!(document));

    let fiche = format!("/api/v1/payroll/payslips/{}", paie.fiches(cycle).await[0]);
    let cycle = format!("{CYCLES}/{cycle}");
    let lire = async |compte: &Compte| {
        let (_, detail) = paie.lire(&cycle, compte).await;
        let (_, lignes) = paie.lire(&format!("{cycle}/items"), compte).await;
        let (_, fiche) = paie.lire(&fiche, compte).await;
        [
            detail["payment"]["document_id"].clone(),
            lignes["items"][0]["payslip"]["payments"][0]["document_id"].clone(),
            fiche["payment"]["document_id"].clone(),
        ]
    };
    let citee = json!(document);
    assert_eq!(
        lire(&paie.comptable).await,
        [citee.clone(), citee.clone(), citee.clone()]
    );
    // L'employé lit son versement, sans la pièce qui parle de tous.
    let (statut, mienne) = paie.lire(&fiche, &aline).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(mienne["payment"]["reference"], "VIR-2026-0042");
    assert_eq!(mienne["payment"]["document_id"], Value::Null);

    // Restreinte, puis retirée : elle se tait pour la comptable aussi.
    for (sql, proprietaire) in [
        (
            "UPDATE documents SET category = 'other', access_level = 'restricted' WHERE id = $1",
            citee,
        ),
        (
            "UPDATE documents SET access_level = 'staff', status = 'quarantined' WHERE id = $1",
            Value::Null,
        ),
    ] {
        sqlx::query(sql)
            .bind(document)
            .execute(&paie.banc.admin)
            .await
            .expect("document");
        assert_eq!(
            lire(&paie.comptable).await,
            [Value::Null, Value::Null, Value::Null]
        );
        assert_eq!(
            lire(&paie.banc.directeur).await,
            [proprietaire.clone(), proprietaire.clone(), proprietaire]
        );
    }
}
