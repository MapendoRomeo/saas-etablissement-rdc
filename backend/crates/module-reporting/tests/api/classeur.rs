//! Export en classeur Excel (FR-RPT-006, FR-PAY-009) et décimales des exports
//! (BR-NOT-10).

use socle::banc::feuilles_du_classeur;

use super::*;

type Feuilles = Vec<(String, Vec<Vec<String>>)>;

/// Fichier exporté. `CLASSEURS=dossier` le garde aussi, pour l'ouvrir dans un vrai
/// tableur ou regarder la mise en page d'un PDF.
pub async fn exporter(banc: &Banc, chemin: &str, compte: &Compte, mime: &str) -> Vec<u8> {
    let (statut, entetes, octets) = banc
        .appeler_brut("GET", &format!("{BASE}/{chemin}"), Some(compte), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK, "{chemin}");
    assert_eq!(entetes["content-type"], mime);
    if let Ok(dossier) = std::env::var("CLASSEURS") {
        let nom = chemin.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let extension = if octets.starts_with(b"PK") {
            "xlsx"
        } else {
            "pdf"
        };
        std::fs::write(format!("{dossier}/{nom}.{extension}"), &octets).expect("fichier gardé");
    }
    octets
}

async fn classeur(banc: &Banc, chemin: &str, compte: &Compte) -> Feuilles {
    let mime = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
    feuilles_du_classeur(&exporter(banc, chemin, compte, mime).await)
}

fn feuille<'a>(feuilles: &'a Feuilles, nom: &str) -> &'a [Vec<String>] {
    let noms: Vec<&str> = feuilles.iter().map(|(nom, _)| nom.as_str()).collect();
    feuilles
        .iter()
        .find(|(trouve, _)| trouve == nom)
        .map(|(_, lignes)| lignes.as_slice())
        .unwrap_or_else(|| panic!("{nom} absente : {noms:?}"))
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_rapport_entier_devient_un_classeur_avec_une_feuille_par_tableau() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    paie(&banc, &ecole).await;
    let jour = NaiveDate::from_ymd_opt(2026, 10, 5).expect("date");
    appels(&banc, &ecole, jour).await;
    let eleve = (ecole.eleves_a[0].inscription, ecole.classe_a);
    bulletin(&banc, &ecole, eleve, "published", "66.6667", 1).await;
    for (rang, rapport) in [
        "enrollments",
        "attendance",
        "results",
        "finance",
        "staff",
        "payroll",
    ]
    .into_iter()
    .enumerate()
    {
        let ecran = lire(&banc, rapport, &banc.directeur).await;
        let chemin = format!("{rapport}/export?format=xlsx");
        let feuilles = classeur(&banc, &chemin, &banc.directeur).await;
        let tableaux = ecran["tables"].as_array().expect("tableaux");
        assert_eq!(feuilles.len(), tableaux.len() + 1, "{rapport}");
        assert_eq!(feuilles.last().expect("feuille").0, "Définitions");
        for (tableau, (_, lignes)) in tableaux.iter().zip(&feuilles) {
            // Titre et filtres rappelés, en-tête, puis chaque ligne et chaque total.
            let titre = tableau["title"].as_str().expect("titre");
            assert!(lignes[0][0].ends_with(titre), "{:?}", lignes[0]);
            assert!(
                lignes[1][0].starts_with("Année 2026-2027"),
                "{:?}",
                lignes[1]
            );
            assert!(lignes[1][0].contains("Édité le "), "{:?}", lignes[1]);
            let attendues = tableau["rows"].as_array().expect("lignes").len()
                + tableau["totals"].as_array().expect("totaux").len();
            assert_eq!(lignes.len(), 3 + attendues, "{rapport}, {titre}");
        }
        assert_eq!(banc.audits("report.exported").await, rang as i64 + 1);
    }
    let format: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT format FROM export_jobs WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_all(&banc.admin)
            .await
            .expect("traces");
    assert_eq!(format, ["xlsx"]);
    // Les tableaux les plus larges tiennent aussi sur une page.
    for chemin in [
        "finance/export?format=pdf",
        "finance/export?format=pdf&table=payments",
        "payroll/export?format=pdf&table=by_employee",
    ] {
        let pdf = exporter(&banc, chemin, &banc.directeur, "application/pdf").await;
        assert!(pdf.starts_with(b"%PDF-"), "{chemin}");
    }
}

/// Une colonne par devise : une somme faite dans le tableur reste vraie.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_classeur_separe_les_devises_et_garde_les_textes_saisis() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    sql(
        &banc,
        "UPDATE persons SET last_name = '=1+1' WHERE tenant_id = $1 AND id = $2",
        &[ecole.eleves_a[0].personne],
    )
    .await;
    let chemin = "finance/export?format=xlsx&table=by_class&currency=";
    let feuilles = classeur(&banc, chemin, &banc.directeur).await;
    let classes = feuille(&feuilles, "Recouvrement par classe");
    assert_eq!(
        classes[2][..5],
        [
            "Classe",
            "Factures",
            "Facturé (USD)",
            "Facturé (CDF)",
            "Avoirs (USD)"
        ]
    );
    let ligne = |nom: &str| {
        let trouvee = classes.iter().find(|ligne| ligne[0] == nom);
        trouvee.unwrap_or_else(|| panic!("{nom} absente : {classes:?}"))
    };
    assert_eq!(
        ligne("1re Électronique A")[..4],
        ["1re Électronique A", "1", "100.00", ""]
    );
    assert_eq!(
        ligne("1re Électronique B")[..4],
        ["1re Électronique B", "1", "", "280000"]
    );
    assert_eq!(ligne("Total général CDF")[2..4], ["", "280000"]);

    let chemin = "finance/export?format=xlsx&table=payments&currency=USD";
    let feuilles = classeur(&banc, chemin, &banc.directeur).await;
    let journal = feuille(&feuilles, "Journal des encaissements");
    assert_eq!(journal[3][2], "=1+1 Aline", "un texte, jamais une formule");
    assert!(journal[1][0].contains("Devise : USD"), "{:?}", journal[1]);
}

/// FR-RPT-006 : un classeur ne contient que ce que la personne voit à l'écran.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_classeur_se_limite_aux_droits_et_a_la_classe_de_la_personne() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    let limite = compte_limite(
        &banc,
        ecole.classe_a,
        &[
            "report.read",
            "report.export",
            "invoice.read",
            "payment.read",
        ],
    )
    .await;
    let feuilles = classeur(&banc, "finance/export?format=xlsx", &limite).await;
    let contenu = format!("{feuilles:?}");
    assert!(contenu.contains("1re Électronique A"), "{contenu}");
    // La classe B doit 280 000 CDF et en a versé 56 000 ; les dépenses ont leur droit.
    for absent in ["Électronique B", "280000", "56000", "Dépenses (USD)"] {
        assert!(!contenu.contains(absent), "{absent} : {contenu}");
    }
    let journal = classeur(&banc, "finance/export?format=xlsx&table=payments", &limite).await;
    let journal = feuille(&journal, "Journal des encaissements");
    assert_eq!(
        journal.len(),
        3 + 1 + 1,
        "un paiement et son total : {journal:?}"
    );
    assert_eq!(journal[3][1], "PAI-1");
    let (statut, code) = refus(&banc, "payroll/export?format=xlsx", &limite).await;
    assert_eq!((statut, &*code), (StatusCode::FORBIDDEN, "FORBIDDEN"));
}

/// BR-NOT-10 : le même chiffre à l'écran, dans Excel et dans le CSV.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_moyenne_a_une_seule_decimale_dans_chaque_export() {
    let (banc, ecole) = banc().await;
    let eleve = (ecole.eleves_a[0].inscription, ecole.classe_a);
    // 72,45 arrondi une fois donne 72,5 ; 72,4459 donne 72,4, jamais 72,5.
    bulletin(&banc, &ecole, eleve, "published", "72.4459", 1).await;
    let chemin = "results/export?format=xlsx&table=by_student";
    let feuilles = classeur(&banc, chemin, &banc.directeur).await;
    let eleves = feuille(&feuilles, "Par élève");
    assert_eq!(eleves[2][5], "Pourcentage (%)");
    assert_eq!(eleves[3][5], "72.4");
    let (_, _, octets) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/results/export?format=csv&table=by_student"),
            Some(&banc.directeur),
            None,
            &[],
        )
        .await;
    let csv = String::from_utf8(octets).expect("UTF-8");
    assert!(csv.contains(";72,4;"), "{csv}");
}
