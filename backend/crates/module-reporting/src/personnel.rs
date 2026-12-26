//! États du personnel : effectifs, contrats, affectations. Aucun montant ici :
//! les salaires ont leur propre rapport et leurs propres permissions.

use chrono::{Days, NaiveDate};
use rust_decimal::Decimal;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::{Contexte, Portee, date_fr};
use crate::rapport::{Cellule, Etendue, Ligne, Nature, Rapport, Tableau, colonne};

/// Un contrat qui se termine dans ce délai demande une décision.
const JOURS_ECHEANCE: u64 = 60;

type LigneEmploye = (
    Uuid,
    String,
    String,
    Option<String>,
    String,
    NaiveDate,
    String,
    Option<String>,
    Option<NaiveDate>,
);

/// Ce qu'on lit des deux listes qui ont une ligne par personne.
pub struct Etendues {
    pub charge: Etendue,
    pub echeances: Etendue,
}

pub async fn construire(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    listes: bool,
    etendues: Etendues,
) -> Result<Rapport, ErreurApi> {
    let perimetre = op.perimetre("employee.read").await?;
    let contrats = op.peut("contract.read") && op.perimetre("contract.read").await?.complet;
    let mut tableaux = Vec::new();
    let mut avis = Vec::new();

    // Un employé ne se rattache pas à une classe : un accès limité à certaines
    // classes n'ouvre que la charge de cours de ces classes.
    if perimetre.complet {
        let employes = employes(op, contexte).await?;
        tableaux.push(par_fonction(&employes));
        if contrats {
            tableaux.push(par_contrat(&employes));
            tableaux.push(echeances(
                &employes,
                contexte.aujourdhui,
                etendues.echeances,
            ));
        }
        if listes {
            tableaux.push(liste(&employes, contrats));
        }
    } else {
        avis.push(
            "Votre accès est limité à certaines classes : seule leur charge de cours est \
             présentée."
                .to_string(),
        );
    }
    if op.peut("teacher.read") || op.peut("assignment.manage") {
        let permission = if op.peut("teacher.read") {
            "teacher.read"
        } else {
            "assignment.manage"
        };
        let portee = Portee::classes_entieres(&op.perimetre(permission).await?);
        tableaux.push(charge(op, contexte, &portee, etendues.charge).await?);
    }
    tableaux.retain(Tableau::a_montrer);
    Ok(Rapport {
        code: "staff",
        titre: "Personnel",
        filtres: vec![format!("Au {}", date_fr(contexte.aujourdhui))],
        tableaux,
        listes: perimetre
            .complet
            .then_some(("employees", "Liste du personnel"))
            .into_iter()
            .collect(),
        definitions: vec![
            (
                "Personnel",
                "Employés en activité, en congé ou suspendus ; les collaborations terminées et \
                 les fiches archivées n'y sont pas."
                    .into(),
            ),
            (
                "Contrat en vigueur",
                "Contrat actif dont les dates couvrent aujourd'hui.".into(),
            ),
            (
                "Heures par semaine",
                "Heures de l'affectation, à défaut celles du cours dans la classe, à défaut \
                 celles de l'offre de matière."
                    .into(),
            ),
        ],
        avis,
    })
}

async fn employes(
    op: &mut Operation<'_>,
    contexte: &Contexte,
) -> Result<Vec<LigneEmploye>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT e.id, e.employee_number, concat_ws(' ', p.last_name, p.middle_name, p.first_name),
                p.gender, e.function_title, e.hire_date, e.status, t.name, k.end_date
         FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         LEFT JOIN contracts k ON k.tenant_id = e.tenant_id AND k.employee_id = e.id
              AND k.status = 'active' AND daterange(k.start_date, k.end_date, '[]') @> $2::date
         LEFT JOIN contract_types t ON t.tenant_id = k.tenant_id AND t.id = k.contract_type_id
         WHERE e.tenant_id = $1 AND e.status IN ('active', 'on_leave', 'suspended')
         ORDER BY p.search_name, e.id",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.aujourdhui)
    .fetch_all(&mut **op)
    .await?)
}

fn statut_fr(statut: &str) -> &str {
    match statut {
        "active" => "En activité",
        "on_leave" => "En congé",
        "suspended" => "Suspendu",
        autre => autre,
    }
}

fn par_fonction(employes: &[LigneEmploye]) -> Tableau {
    // Femmes, hommes, non renseigné, en activité, en congé, suspendus, total.
    let mut fonctions: Vec<(String, [i64; 7])> = Vec::new();
    let mut general = [0_i64; 7];
    for (_, _, _, sexe, fonction, _, statut, _, _) in employes {
        let mut ajout = [0_i64; 7];
        ajout[match sexe.as_deref() {
            Some("F") => 0,
            Some("M") => 1,
            _ => 2,
        }] = 1;
        ajout[match statut.as_str() {
            "active" => 3,
            "on_leave" => 4,
            _ => 5,
        }] = 1;
        ajout[6] = 1;
        let rang = fonctions
            .iter()
            .position(|(nom, _)| nom.eq_ignore_ascii_case(fonction))
            .unwrap_or_else(|| {
                fonctions.push((fonction.clone(), [0; 7]));
                fonctions.len() - 1
            });
        for (rang_valeur, valeur) in ajout.into_iter().enumerate() {
            fonctions[rang].1[rang_valeur] += valeur;
            general[rang_valeur] += valeur;
        }
    }
    fonctions.sort_by(|a, b| b.1[6].cmp(&a.1[6]).then_with(|| a.0.cmp(&b.0)));
    let ligne = |nom: String, valeurs: [i64; 7]| {
        let mut cellules = vec![Cellule::Texte(nom)];
        cellules.extend(valeurs.map(Cellule::Entier));
        Ligne::nouvelle(cellules)
    };
    Tableau::nouveau(
        "by_function",
        "Par fonction",
        vec![
            colonne("function", "Fonction", Nature::Texte),
            colonne("women", "Femmes", Nature::Entier),
            colonne("men", "Hommes", Nature::Entier),
            colonne("unspecified", "Non renseigné", Nature::Entier),
            colonne("active", "En activité", Nature::Entier),
            colonne("on_leave", "En congé", Nature::Entier),
            colonne("suspended", "Suspendus", Nature::Entier),
            colonne("total", "Total", Nature::Entier),
        ],
        fonctions
            .into_iter()
            .map(|(nom, valeurs)| ligne(nom, valeurs))
            .collect(),
    )
    .avec_totaux(vec![ligne("Total général".to_string(), general)])
}

fn par_contrat(employes: &[LigneEmploye]) -> Tableau {
    let mut types: Vec<(Option<String>, i64)> = Vec::new();
    for employe in employes {
        match types.iter_mut().find(|(nom, _)| *nom == employe.7) {
            Some((_, nombre)) => *nombre += 1,
            None => types.push((employe.7.clone(), 1)),
        }
    }
    // « Sans contrat » en dernier : c'est l'anomalie à lire.
    types.sort_by(|a, b| {
        a.0.is_none()
            .cmp(&b.0.is_none())
            .then_with(|| a.0.cmp(&b.0))
    });
    Tableau::nouveau(
        "contracts",
        "Contrats en vigueur",
        vec![
            colonne("type", "Type de contrat", Nature::Texte),
            colonne("count", "Employés", Nature::Entier),
        ],
        types
            .into_iter()
            .map(|(nom, nombre)| {
                Ligne::nouvelle(vec![
                    Cellule::Texte(nom.unwrap_or_else(|| "Sans contrat en vigueur".into())),
                    Cellule::Entier(nombre),
                ])
            })
            .collect(),
    )
}

fn echeances(employes: &[LigneEmploye], aujourdhui: NaiveDate, etendue: Etendue) -> Tableau {
    let limite = aujourdhui + Days::new(JOURS_ECHEANCE);
    let mut proches: Vec<&LigneEmploye> = employes
        .iter()
        .filter(|employe| employe.8.is_some_and(|fin| fin <= limite))
        .collect();
    proches.sort_by_key(|employe| employe.8);
    let total = proches.len();
    let (limite, decalage) = etendue.bornes();
    let borne = |nombre: i64| usize::try_from(nombre).unwrap_or(usize::MAX);
    Tableau::nouveau(
        "expiring",
        format!("Contrats se terminant dans les {JOURS_ECHEANCE} jours"),
        vec![
            colonne("name", "Employé", Nature::Texte),
            colonne("function", "Fonction", Nature::Texte),
            colonne("type", "Contrat", Nature::Texte),
            colonne("end_date", "Fin", Nature::Date),
        ],
        proches
            .into_iter()
            .skip(borne(decalage))
            .take(borne(limite))
            .map(|(id, _, nom, _, fonction, _, _, contrat, fin)| {
                Ligne::nouvelle(vec![
                    Cellule::texte(nom),
                    Cellule::texte(fonction),
                    contrat.clone().into(),
                    (*fin).into(),
                ])
                .avec_lien(format!("/personnel/{id}"))
            })
            .collect(),
    )
    .avec_page(
        "expiring_page",
        etendue,
        i64::try_from(total).unwrap_or(i64::MAX),
    )
}

fn liste(employes: &[LigneEmploye], contrats: bool) -> Tableau {
    let mut colonnes = vec![
        colonne("number", "Matricule", Nature::Texte),
        colonne("name", "Employé", Nature::Texte),
        colonne("gender", "Sexe", Nature::Texte),
        colonne("function", "Fonction", Nature::Texte),
        colonne("hire_date", "Embauche", Nature::Date),
        colonne("status", "Statut", Nature::Texte),
    ];
    if contrats {
        colonnes.push(colonne("contract", "Contrat", Nature::Texte));
        colonnes.push(colonne("contract_end", "Fin du contrat", Nature::Date));
    }
    let lignes = employes
        .iter()
        .map(
            |(id, numero, nom, sexe, fonction, embauche, statut, contrat, fin)| {
                let mut cellules = vec![
                    Cellule::texte(numero),
                    Cellule::texte(nom),
                    sexe.clone().into(),
                    Cellule::texte(fonction),
                    Cellule::Jour(*embauche),
                    Cellule::texte(statut_fr(statut)),
                ];
                if contrats {
                    cellules.push(contrat.clone().into());
                    cellules.push((*fin).into());
                }
                Ligne::nouvelle(cellules).avec_lien(format!("/personnel/{id}"))
            },
        )
        .collect();
    Tableau::nouveau("employees", "Liste du personnel", colonnes, lignes)
}

async fn charge(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    portee: &Portee,
    etendue: Etendue,
) -> Result<Tableau, ErreurApi> {
    /// Nom, classes, cours, heures par semaine, classes en titulariat.
    type Charge = (String, i64, i64, Option<Decimal>, Option<String>);
    let (limite, decalage) = etendue.bornes();
    let enseignants: Vec<Charge> = sqlx::query_as(
        "SELECT concat_ws(' ', p.last_name, p.middle_name, p.first_name),
                coalesce(a.classes, 0), coalesce(a.cours, 0), a.heures, h.titulariats
         FROM teachers t
         JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         LEFT JOIN (
             SELECT ta.teacher_id, count(DISTINCT cs.class_id) AS classes, count(*) AS cours,
                    sum(coalesce(ta.weekly_hours, cs.weekly_hours_override, o.weekly_hours))
                        AS heures
             FROM teaching_assignments ta
             JOIN class_subjects cs ON cs.tenant_id = ta.tenant_id AND cs.id = ta.class_subject_id
                  AND cs.active
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             WHERE ta.tenant_id = $1 AND ta.academic_year_id = $2 AND ta.status = 'active'
               AND ($3 OR cs.class_id = ANY($4))
             GROUP BY ta.teacher_id
         ) a ON a.teacher_id = t.id
         LEFT JOIN (
             SELECT ha.teacher_id, string_agg(c.display_name, ', ' ORDER BY c.display_name)
                        AS titulariats
             FROM homeroom_assignments ha
             JOIN classes c ON c.tenant_id = ha.tenant_id AND c.id = ha.class_id
             WHERE ha.tenant_id = $1 AND ha.academic_year_id = $2 AND ha.status = 'active'
               AND ($3 OR ha.class_id = ANY($4))
             GROUP BY ha.teacher_id
         ) h ON h.teacher_id = t.id
         WHERE t.tenant_id = $1 AND t.status = 'active'
           AND ($3 OR a.teacher_id IS NOT NULL OR h.teacher_id IS NOT NULL)
         ORDER BY p.search_name, t.id LIMIT $5 OFFSET $6",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(portee.tout)
    .bind(&portee.classes)
    .bind(limite)
    .bind(decalage)
    .fetch_all(&mut **op)
    .await?;
    let total: i64 = match etendue {
        Etendue::Jusqua(_) => 0,
        Etendue::Page(_) => {
            sqlx::query_scalar(
                "SELECT count(*) FROM teachers t
                 WHERE t.tenant_id = $1 AND t.status = 'active' AND ($3
                    OR EXISTS (SELECT 1 FROM teaching_assignments ta
                         JOIN class_subjects cs ON cs.tenant_id = ta.tenant_id
                              AND cs.id = ta.class_subject_id AND cs.active
                         WHERE ta.tenant_id = $1 AND ta.academic_year_id = $2
                           AND ta.status = 'active' AND ta.teacher_id = t.id
                           AND cs.class_id = ANY($4))
                    OR EXISTS (SELECT 1 FROM homeroom_assignments ha
                         WHERE ha.tenant_id = $1 AND ha.academic_year_id = $2
                           AND ha.status = 'active' AND ha.teacher_id = t.id
                           AND ha.class_id = ANY($4)))",
            )
            .bind(op.acteur.tenant_id())
            .bind(contexte.annee_id)
            .bind(portee.tout)
            .bind(&portee.classes)
            .fetch_one(&mut **op)
            .await?
        }
    };
    let lignes = enseignants
        .into_iter()
        .map(|(nom, classes, cours, heures, titulariats)| {
            Ligne::nouvelle(vec![
                Cellule::Texte(nom),
                Cellule::Entier(classes),
                Cellule::Entier(cours),
                heures.into(),
                titulariats.into(),
            ])
        })
        .collect();
    Ok(Tableau::nouveau(
        "teaching_load",
        "Charge des enseignants",
        vec![
            colonne("teacher", "Enseignant", Nature::Texte),
            colonne("classes", "Classes", Nature::Entier),
            colonne("courses", "Cours", Nature::Entier),
            colonne("weekly_hours", "Heures par semaine", Nature::Decimal),
            colonne("homerooms", "Titulaire de", Nature::Texte),
        ],
        lignes,
    )
    .avec_page("page", etendue, total))
}
