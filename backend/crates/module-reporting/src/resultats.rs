//! Résultats scolaires (FR-RPT-004), lus dans les bulletins publiés : moyennes,
//! rangs et décisions sont donc exactement ceux que les familles ont reçus.

use rust_decimal::Decimal;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::{ChoixPeriode, Contexte, Filtres, Portee};
use crate::rapport::{Cellule, Ligne, Nature, Rapport, Tableau, colonne, decimal_fr};

/// Période retenue : identifiant (`None` pour l'année entière) et libellé.
type Periode = (Option<Uuid>, String);

/// Période demandée, sinon la plus récente dont des bulletins sont publiés.
async fn choisir_periode(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    filtres: &Filtres,
    portee: &Portee,
) -> Result<Option<Periode>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    match filtres.periode {
        Some(ChoixPeriode::Annuel) => Ok(Some((None, "Année entière".to_string()))),
        Some(ChoixPeriode::Periode(id)) => {
            let nom: Option<String> = sqlx::query_scalar(
                "SELECT name FROM academic_periods
                 WHERE tenant_id = $1 AND id = $2 AND academic_year_id = $3",
            )
            .bind(tenant_id)
            .bind(id)
            .bind(contexte.annee_id)
            .fetch_optional(&mut **op)
            .await?;
            nom.map(|nom| Some((Some(id), nom)))
                .ok_or_else(|| ErreurApi::introuvable("Période introuvable."))
        }
        None => Ok(derniere_periode_publiee(op, contexte, portee).await?),
    }
}

/// Dernière période qui porte des bulletins publiés dans la portée.
pub async fn derniere_periode_publiee(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
) -> Result<Option<Periode>, ErreurApi> {
    let periode: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT p.id, p.name FROM academic_periods p
         WHERE p.tenant_id = $1 AND p.academic_year_id = $2
           AND EXISTS (
               SELECT 1 FROM classes c
               JOIN report_cards b ON b.tenant_id = c.tenant_id AND b.class_id = c.id
                    AND b.period_id = p.id AND b.status = 'published'
               WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND ($3 OR c.id = ANY($4)))
         ORDER BY p.end_date DESC, p.start_date DESC LIMIT 1",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .fetch_optional(&mut **op)
    .await?;
    Ok(periode.map(|(id, nom)| (Some(id), nom)))
}

type LigneClasse = (
    Uuid,
    String,
    i64,
    Option<Decimal>,
    Option<Decimal>,
    Option<Decimal>,
    Option<Decimal>,
    i64,
);

pub async fn construire(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    filtres: &Filtres,
    listes: bool,
    limite: i64,
) -> Result<Rapport, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let perimetre = op.perimetre("grade.read").await?;
    let (visible, nom_classe) = Portee::eleves(&perimetre)
        .restreindre(op, contexte, filtres.classe)
        .await?;
    let periode = choisir_periode(op, contexte, filtres, &visible).await?;
    let portee = visible
        .clone()
        .croiser(&Portee::classes_entieres(&perimetre));

    let definitions = vec![
        (
            "Source",
            "Bulletins publiés uniquement. Un bulletin corrigé remplace le précédent.".to_string(),
        ),
        (
            "Moyenne",
            "Moyenne des pourcentages généraux pondérés figurant sur les bulletins.".to_string(),
        ),
        (
            "Réussite",
            "Part des bulletins dont le pourcentage général atteint le seuil configuré pour \
             l'année d'études. Vide si aucun seuil n'est configuré."
                .to_string(),
        ),
        (
            "Rang",
            "Rang du bulletin ; les ex æquo y sont départagés par ordre alphabétique.".to_string(),
        ),
    ];
    let mut lisibles: Vec<String> = nom_classe
        .map(|nom| format!("Classe : {nom}"))
        .into_iter()
        .collect();
    let Some((periode_id, nom_periode)) = periode else {
        return Ok(Rapport {
            code: "results",
            titre: "Résultats",
            filtres: lisibles,
            tableaux: Vec::new(),
            listes: Vec::new(),
            definitions,
            avis: vec!["Aucun bulletin n'est encore publié pour cette année.".into()],
        });
    };
    lisibles.insert(0, nom_periode);

    let classes: Vec<LigneClasse> = sqlx::query_as(
        "SELECT c.id, c.display_name, count(b.id), avg(b.general_percentage),
                min(b.general_percentage), max(b.general_percentage), d.seuil,
                count(b.id) FILTER (WHERE b.general_percentage >= d.seuil)
         FROM classes c
         JOIN report_cards b ON b.tenant_id = c.tenant_id AND b.class_id = c.id
              AND b.period_id IS NOT DISTINCT FROM $5 AND b.status = 'published'
         LEFT JOIN LATERAL (
             SELECT r.pass_percentage AS seuil FROM decision_rules r
             WHERE r.tenant_id = c.tenant_id AND r.academic_year_id = c.academic_year_id
               AND r.active AND (r.grade_id IS NULL OR r.grade_id = c.grade_id)
               AND (r.section_id IS NULL OR r.section_id = c.section_id)
             ORDER BY (r.grade_id IS NOT NULL) DESC, (r.section_id IS NOT NULL) DESC LIMIT 1
         ) d ON true
         WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND ($3 OR c.id = ANY($4))
         GROUP BY c.id, c.display_name, d.seuil
         ORDER BY c.display_name",
    )
    .bind(tenant_id)
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(periode_id)
    .fetch_all(&mut **op)
    .await?;

    let bulletins: i64 = classes.iter().map(|classe| classe.2).sum();
    let mut tableaux = Vec::new();
    if bulletins > 0 {
        tableaux.push(par_classe(contexte, &classes, periode_id, bulletins));
        tableaux.push(repartition(op, contexte, &portee, periode_id).await?);
    }
    // Un enseignant voit les résultats de ses cours, pas les moyennes générales.
    let cours = (&visible.classes[..], &perimetre.cours[..]);
    if let Some(periode_id) = periode_id {
        let matieres = par_matiere(op, contexte, &portee, cours, periode_id).await?;
        if !matieres.lignes.is_empty() {
            tableaux.push(matieres);
        }
    }
    if bulletins > 0 && (listes || filtres.classe.is_some()) {
        tableaux.push(par_eleve(op, contexte, &portee, periode_id, limite).await?);
    }
    let avis = if tableaux.is_empty() {
        vec!["Aucun bulletin publié pour cette période.".to_string()]
    } else {
        Vec::new()
    };
    Ok(Rapport {
        code: "results",
        titre: "Résultats",
        filtres: lisibles,
        tableaux,
        listes: (bulletins > 0 && filtres.classe.is_none())
            .then_some(("by_student", "Résultats par élève"))
            .into_iter()
            .collect(),
        definitions,
        avis,
    })
}

fn par_classe(
    contexte: &Contexte,
    classes: &[LigneClasse],
    periode: Option<Uuid>,
    bulletins: i64,
) -> Tableau {
    let periode = periode.map_or("annual".to_string(), |id| id.to_string());
    // Moyenne de l'école : pondérée par le nombre de bulletins, pas la moyenne
    // des moyennes de classes.
    let somme: Decimal = classes
        .iter()
        .filter_map(|classe| Some(classe.3? * Decimal::from(classe.2)))
        .sum();
    let evalues: i64 = classes.iter().filter(|c| c.6.is_some()).map(|c| c.2).sum();
    let reussites: i64 = classes.iter().filter(|c| c.6.is_some()).map(|c| c.7).sum();
    let total = Ligne::nouvelle(vec![
        Cellule::texte("Ensemble"),
        Cellule::Entier(bulletins),
        Cellule::Decimal(somme / Decimal::from(bulletins)),
        classes.iter().filter_map(|classe| classe.4).min().into(),
        classes.iter().filter_map(|classe| classe.5).max().into(),
        Cellule::Vide,
        if evalues > 0 {
            Cellule::Entier(reussites)
        } else {
            Cellule::Vide
        },
        Cellule::part(reussites, evalues),
    ]);
    let lignes = classes
        .iter()
        .map(|(id, nom, nombre, moyenne, mini, maxi, seuil, reussites)| {
            Ligne::nouvelle(vec![
                Cellule::texte(nom),
                Cellule::Entier(*nombre),
                (*moyenne).into(),
                (*mini).into(),
                (*maxi).into(),
                (*seuil).into(),
                seuil.map_or(Cellule::Vide, |_| Cellule::Entier(*reussites)),
                seuil.map_or(Cellule::Vide, |_| Cellule::part(*reussites, *nombre)),
            ])
            .avec_lien(contexte.lien_web(&format!(
                "/rapports?rapport=results&class_id={id}&period_id={periode}"
            )))
        })
        .collect();
    Tableau::nouveau(
        "by_class",
        "Par classe",
        vec![
            colonne("class", "Classe", Nature::Texte),
            colonne("published", "Bulletins", Nature::Entier),
            colonne("average", "Moyenne", Nature::Pourcentage),
            colonne("lowest", "Plus bas", Nature::Pourcentage),
            colonne("highest", "Plus haut", Nature::Pourcentage),
            colonne("threshold", "Seuil", Nature::Pourcentage),
            colonne("passed", "Réussites", Nature::Entier),
            colonne("pass_rate", "Réussite", Nature::Pourcentage),
        ],
        lignes,
    )
    .avec_totaux(vec![total])
}

/// Bulletins par tranche de dix points : la moyenne seule cache les écarts.
async fn repartition(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    periode: Option<Uuid>,
) -> Result<Tableau, ErreurApi> {
    let tranches: Vec<(i32, i64)> = sqlx::query_as(
        "SELECT t.tranche, count(b.id)
         FROM generate_series(0, 9) AS t(tranche)
         LEFT JOIN (
             SELECT b.id, least(9, floor(b.general_percentage / 10))::int AS tranche
             FROM classes c
             JOIN report_cards b ON b.tenant_id = c.tenant_id AND b.class_id = c.id
                  AND b.period_id IS NOT DISTINCT FROM $5 AND b.status = 'published'
             WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND ($3 OR c.id = ANY($4))
         ) b ON b.tranche = t.tranche
         GROUP BY t.tranche ORDER BY t.tranche",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(periode)
    .fetch_all(&mut **op)
    .await?;
    let total: i64 = tranches.iter().map(|(_, nombre)| nombre).sum();
    let lignes = tranches
        .into_iter()
        .map(|(tranche, nombre)| {
            let (bas, haut) = (tranche * 10, tranche * 10 + 10);
            let libelle = if tranche == 9 {
                "90 à 100 %".to_string()
            } else {
                format!("{bas} à moins de {haut} %")
            };
            Ligne::nouvelle(vec![
                Cellule::Texte(libelle),
                Cellule::Entier(nombre),
                Cellule::part(nombre, total),
            ])
        })
        .collect();
    Ok(Tableau::nouveau(
        "distribution",
        "Répartition des pourcentages",
        vec![
            colonne("range", "Pourcentage général", Nature::Texte),
            colonne("count", "Bulletins", Nature::Entier),
            colonne("share", "Part", Nature::Pourcentage),
        ],
        lignes,
    )
    .avec_graphique("range", "count"))
}

type LigneMatiere = (
    String,
    i64,
    i64,
    Option<Decimal>,
    Option<Decimal>,
    Option<Decimal>,
);

async fn par_matiere(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    (classes, cours): (&[Uuid], &[Uuid]),
    periode: Uuid,
) -> Result<Tableau, ErreurApi> {
    let matieres: Vec<LigneMatiere> = sqlx::query_as(
        "SELECT m.name, count(DISTINCT cs.class_id), count(*), avg(r.percentage),
                min(r.percentage), max(r.percentage)
         FROM report_cards b
         JOIN classes c ON c.tenant_id = b.tenant_id AND c.id = b.class_id
         JOIN subject_results r ON r.tenant_id = b.tenant_id AND r.enrollment_id = b.enrollment_id
              AND r.period_id = b.period_id
         JOIN class_subjects cs ON cs.tenant_id = r.tenant_id AND cs.id = r.class_subject_id
         JOIN subject_offerings o ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
         WHERE b.tenant_id = $1 AND c.academic_year_id = $2 AND b.period_id = $3
           AND b.status = 'published'
           AND ($4 OR c.id = ANY($5) OR (c.id = ANY($6) AND cs.id = ANY($7)))
         GROUP BY m.id, m.name ORDER BY m.name",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(periode)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(classes)
    .bind(cours)
    .fetch_all(&mut **op)
    .await?;
    let lignes = matieres
        .into_iter()
        .map(|(nom, classes, resultats, moyenne, mini, maxi)| {
            Ligne::nouvelle(vec![
                Cellule::Texte(nom),
                Cellule::Entier(classes),
                Cellule::Entier(resultats),
                moyenne.into(),
                mini.into(),
                maxi.into(),
            ])
        })
        .collect();
    Ok(Tableau::nouveau(
        "by_subject",
        "Par matière",
        vec![
            colonne("subject", "Matière", Nature::Texte),
            colonne("classes", "Classes", Nature::Entier),
            colonne("results", "Résultats", Nature::Entier),
            colonne("average", "Moyenne", Nature::Pourcentage),
            colonne("lowest", "Plus bas", Nature::Pourcentage),
            colonne("highest", "Plus haut", Nature::Pourcentage),
        ],
        lignes,
    ))
}

type LigneEleve = (
    Uuid,
    String,
    String,
    String,
    Option<i32>,
    i32,
    Decimal,
    Option<String>,
);

async fn par_eleve(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    periode: Option<Uuid>,
    limite: i64,
) -> Result<Tableau, ErreurApi> {
    let eleves: Vec<LigneEleve> = sqlx::query_as(
        "SELECT s.id, c.display_name, s.matricule,
                concat_ws(' ', p.last_name, p.middle_name, p.first_name),
                b.rank, b.class_size, b.general_percentage, b.decision
         FROM report_cards b
         JOIN classes c ON c.tenant_id = b.tenant_id AND c.id = b.class_id
         JOIN enrollments e ON e.tenant_id = b.tenant_id AND e.id = b.enrollment_id
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE b.tenant_id = $1 AND c.academic_year_id = $2
           AND b.period_id IS NOT DISTINCT FROM $5 AND b.status = 'published'
           AND ($3 OR c.id = ANY($4))
         ORDER BY c.display_name, b.rank NULLS LAST, p.search_name, s.id LIMIT $6",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(periode)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let lignes = eleves
        .into_iter()
        .map(
            |(id, classe, matricule, nom, rang, effectif, pourcentage, decision)| {
                Ligne::nouvelle(vec![
                    Cellule::Texte(classe),
                    rang.map_or(Cellule::Vide, |rang| Cellule::Entier(i64::from(rang))),
                    Cellule::Entier(i64::from(effectif)),
                    Cellule::Texte(nom),
                    Cellule::Texte(matricule),
                    Cellule::Decimal(pourcentage),
                    decision.into(),
                ])
                .avec_lien(format!("/eleves/{id}"))
            },
        )
        .collect();
    Ok(Tableau::nouveau(
        "by_student",
        "Par élève",
        vec![
            colonne("class", "Classe", Nature::Texte),
            colonne("rank", "Rang", Nature::Entier),
            colonne("class_size", "Sur", Nature::Entier),
            colonne("name", "Élève", Nature::Texte),
            colonne("matricule", "Matricule", Nature::Texte),
            colonne("percentage", "Pourcentage", Nature::Pourcentage),
            colonne("decision", "Décision", Nature::Texte),
        ],
        lignes,
    ))
}

/// Moyenne et réussite d'une période, pour le tableau de bord : mêmes calculs
/// que le total du rapport.
pub async fn synthese(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    periode: Uuid,
) -> Result<Option<(i64, Decimal, Option<String>)>, ErreurApi> {
    let (bulletins, moyenne, evalues, reussites): (i64, Option<Decimal>, i64, i64) =
        sqlx::query_as(
            "SELECT count(*), avg(b.general_percentage), count(d.seuil),
                    count(*) FILTER (WHERE b.general_percentage >= d.seuil)
             FROM classes c
             JOIN report_cards b ON b.tenant_id = c.tenant_id AND b.class_id = c.id
                  AND b.period_id = $5 AND b.status = 'published'
             LEFT JOIN LATERAL (
                 SELECT r.pass_percentage AS seuil FROM decision_rules r
                 WHERE r.tenant_id = c.tenant_id AND r.academic_year_id = c.academic_year_id
                   AND r.active AND (r.grade_id IS NULL OR r.grade_id = c.grade_id)
                   AND (r.section_id IS NULL OR r.section_id = c.section_id)
                 ORDER BY (r.grade_id IS NOT NULL) DESC, (r.section_id IS NOT NULL) DESC LIMIT 1
             ) d ON true
             WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND ($3 OR c.id = ANY($4))",
        )
        .bind(op.acteur.tenant_id())
        .bind(contexte.annee_id)
        .bind(portee.tout)
        .bind(&portee.classes)
        .bind(periode)
        .fetch_one(&mut **op)
        .await?;
    Ok(moyenne.map(|moyenne| {
        let reussite = crate::rapport::pourcentage(reussites, evalues)
            .map(|part| format!("{} % de réussite", decimal_fr(part)));
        (bulletins, moyenne, reussite)
    }))
}
