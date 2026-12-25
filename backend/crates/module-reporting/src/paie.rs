//! Cycles de paie. Exige `payroll.read` ET `salary.read` (contrôlés avant
//! l'appel) sur tout l'établissement.

use chrono::NaiveDate;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::{Contexte, Filtres, date_fr};
use crate::rapport::{Cellule, Colonne, Ligne, Nature, Rapport, Tableau, colonne};

const MONTANTS: [Colonne; 6] = [
    colonne("gross", "Brut", Nature::Montant),
    colonne("deductions", "Retenues", Nature::Montant),
    colonne("advances", "Avances reprises", Nature::Montant),
    colonne("net", "Net à payer", Nature::Montant),
    colonne("employer", "Charges patronales", Nature::Montant),
    colonne("equivalent", "Équivalent net", Nature::Montant),
];

/// Cycles calculés, plus ceux qu'un cycle inverse a annulés : les deux se lisent
/// l'un sous l'autre.
macro_rules! cycles_lisibles {
    () => {
        "(r.status IN ('calculated', 'approved', 'paid', 'applied')
          OR (r.status = 'cancelled' AND EXISTS (SELECT 1 FROM payroll_runs x
                WHERE x.tenant_id = r.tenant_id AND x.reverses_run_id = r.id
                  AND x.status = 'applied')))"
    };
}

/// Salaires réellement versés, sans les fiches restées dues. Une paie annulée et
/// son cycle inverse comptent tous les deux, donc pour zéro.
macro_rules! salaires_verses {
    () => {
        concat!(
            "(r.status NOT IN ('calculated', 'approved') AND ",
            cycles_lisibles!(),
            " AND NOT EXISTS (SELECT 1 FROM payslips_due p
                WHERE p.tenant_id = i.tenant_id AND p.payroll_item_id = i.id))"
        )
    };
}

#[derive(Debug, Clone, Default)]
struct Sommes {
    employes: i64,
    /// Brut, retenues, avances, net, charges patronales, équivalent du net.
    montants: [i64; 6],
}

fn cellules(sommes: &Sommes, devise: &str, base: &str) -> Vec<Cellule> {
    let mut cellules = vec![Cellule::Entier(sommes.employes)];
    cellules.extend(
        sommes.montants[..5]
            .iter()
            .map(|m| Cellule::montant(*m, devise)),
    );
    cellules.push(Cellule::montant(sommes.montants[5], base));
    cellules
}

type LigneCycle = (
    Uuid,
    String,
    NaiveDate,
    NaiveDate,
    String,
    bool,
    String,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
);
/// Devise, devise de référence, puis les six sommes.
type LigneTotal = (String, String, i64, i64, i64, i64, i64, i64);

pub async fn construire(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    filtres: &Filtres,
    listes: bool,
    limite: i64,
) -> Result<Rapport, ErreurApi> {
    for permission in ["payroll.read", "salary.read"] {
        if !op.perimetre(permission).await?.complet {
            return Err(ErreurApi::interdit());
        }
    }
    let tenant_id = op.acteur.tenant_id();
    let du = filtres.du.unwrap_or(contexte.annee_debut);
    let au = filtres.au.unwrap_or(contexte.annee_fin);
    let lignes: Vec<LigneCycle> = sqlx::query_as(concat!(
        "SELECT r.id, r.period_label, r.period_start, r.period_end,
                CASE WHEN EXISTS (SELECT 1 FROM payslips_due p WHERE p.tenant_id = r.tenant_id
                                     AND p.payroll_run_id = r.id)
                     THEN 'partially_paid' ELSE r.status END,
                r.corrects_run_id IS NOT NULL, i.currency, r.base_currency, count(*),
                sum(i.gross_minor)::bigint, sum(i.deductions_minor)::bigint,
                sum(i.advances_minor)::bigint, sum(i.net_minor)::bigint,
                sum(i.employer_minor)::bigint, sum(i.base_net_minor)::bigint
         FROM payroll_runs r
         JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
         WHERE r.tenant_id = $1 AND ",
        cycles_lisibles!(),
        " AND CASE WHEN $2::uuid IS NULL THEN r.period_end >= $3 AND r.period_start <= $4
                    ELSE r.id = $2 END
         GROUP BY r.tenant_id, r.id, r.period_label, r.period_start, r.period_end, r.status,
                  r.corrects_run_id, r.base_currency, r.created_at, i.currency
         ORDER BY r.period_start, r.created_at, i.currency DESC"
    ))
    .bind(tenant_id)
    .bind(filtres.cycle_paie)
    .bind(du)
    .bind(au)
    .fetch_all(&mut **op)
    .await?;
    if filtres.cycle_paie.is_some() && lignes.is_empty() {
        return Err(ErreurApi::introuvable(
            "Cycle de paie introuvable ou non calculé.",
        ));
    }

    // Un cycle annulé vu seul n'a pas son pendant : son total n'aurait pas de sens.
    let verse: Vec<LigneTotal> = sqlx::query_as(concat!(
        "SELECT i.currency, r.base_currency, sum(i.gross_minor)::bigint,
                sum(i.deductions_minor)::bigint, sum(i.advances_minor)::bigint,
                sum(i.net_minor)::bigint, sum(i.employer_minor)::bigint,
                sum(i.base_net_minor)::bigint
         FROM payroll_runs r
         JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
         WHERE r.tenant_id = $1 AND ",
        salaires_verses!(),
        " AND CASE WHEN $2::uuid IS NULL THEN r.period_end >= $3 AND r.period_start <= $4
                    ELSE r.id = $2 AND r.status = 'paid' END
         GROUP BY 1, 2 ORDER BY 1 DESC, 2 DESC"
    ))
    .bind(tenant_id)
    .bind(filtres.cycle_paie)
    .bind(du)
    .bind(au)
    .fetch_all(&mut **op)
    .await?;
    let mut cycles = Vec::with_capacity(lignes.len());
    let (mut en_attente, mut incomplets) = (false, false);
    for (id, libelle, debut, fin, statut, correctif, devise, base, nombre, a, b, c, d, e, f) in
        lignes
    {
        let sommes = Sommes {
            employes: nombre,
            montants: [a, b, c, d, e, f],
        };
        en_attente |= matches!(statut.as_str(), "calculated" | "approved");
        incomplets |= statut == "partially_paid";
        let mut ligne = vec![
            Cellule::Texte(if correctif {
                format!("{libelle} (correctif)")
            } else {
                libelle
            }),
            Cellule::Jour(debut),
            Cellule::Jour(fin),
            Cellule::texte(match statut.as_str() {
                "calculated" => "À approuver",
                "approved" => "À verser",
                "partially_paid" => "Versement incomplet",
                "cancelled" => "Annulé",
                "applied" => "Annulation",
                _ => "Versé",
            }),
        ];
        ligne.extend(cellules(&sommes, &devise, &base));
        cycles.push(
            Ligne::nouvelle(ligne)
                .avec_lien(contexte.lien_web(&format!("/rapports?rapport=payroll&run_id={id}"))),
        );
    }
    let detail_a_part = filtres.cycle_paie.is_none() && !verse.is_empty();
    let totaux = verse
        .into_iter()
        .map(|(devise, base, a, b, c, d, e, f)| {
            let mut ligne = vec![
                Cellule::Texte(format!("Total versé {devise}")),
                Cellule::Vide,
                Cellule::Vide,
                Cellule::Vide,
            ];
            // Un même employé figure dans plusieurs cycles : pas de total.
            let sommes = Sommes {
                employes: 0,
                montants: [a, b, c, d, e, f],
            };
            let mut valeurs = cellules(&sommes, &devise, &base);
            valeurs[0] = Cellule::Vide;
            ligne.extend(valeurs);
            Ligne::nouvelle(ligne)
        })
        .collect();

    let mut colonnes = vec![
        colonne("run", "Cycle", Nature::Texte),
        colonne("start", "Du", Nature::Date),
        colonne("end", "Au", Nature::Date),
        colonne("status", "État", Nature::Texte),
        colonne("employees", "Employés", Nature::Entier),
    ];
    colonnes.extend(MONTANTS);
    let mut tableaux =
        vec![Tableau::nouveau("runs", "Cycles de paie", colonnes, cycles).avec_totaux(totaux)];
    tableaux.push(par_fonction(op, filtres, (du, au)).await?);
    if listes || filtres.cycle_paie.is_some() {
        tableaux.push(par_employe(op, filtres, (du, au), limite).await?);
    }
    tableaux.retain(|tableau| !tableau.lignes.is_empty());

    let mut avis = Vec::new();
    if tableaux.is_empty() {
        avis.push("Aucun cycle de paie calculé dans cet intervalle.".to_string());
    }
    if en_attente {
        avis.push(
            "Des cycles ne sont pas encore versés : ils sont listés, mais exclus des totaux."
                .to_string(),
        );
    }
    if incomplets {
        avis.push(
            "Des salaires restent à verser dans un cycle : ils sont exclus des totaux.".to_string(),
        );
    }
    Ok(Rapport {
        code: "payroll",
        titre: "Paie",
        filtres: if filtres.cycle_paie.is_some() {
            Vec::new()
        } else {
            vec![format!("Du {} au {}", date_fr(du), date_fr(au))]
        },
        tableaux,
        listes: detail_a_part
            .then_some(("by_employee", "Cycles versés, par employé"))
            .into_iter()
            .collect(),
        definitions: vec![
            (
                "Total versé",
                "Salaires réellement versés, par devise de salaire. Une paie annulée et son \
                 cycle inverse se compensent : ils comptent pour zéro."
                    .into(),
            ),
            (
                "Net à payer",
                "Brut − retenues − avances reprises, tel que calculé et figé dans le cycle.".into(),
            ),
            (
                "Équivalent net",
                "Contre-valeur du net au taux figé du cycle de paie.".into(),
            ),
        ],
        avis,
    })
}

async fn par_fonction(
    op: &mut Operation<'_>,
    filtres: &Filtres,
    (du, au): (NaiveDate, NaiveDate),
) -> Result<Tableau, ErreurApi> {
    /// Fonction, devise, devise de référence, employés, puis les six sommes.
    type Fonction = (String, String, String, i64, i64, i64, i64, i64, i64, i64);
    let fonctions: Vec<Fonction> = sqlx::query_as(concat!(
        "SELECT e.function_title, i.currency, r.base_currency, count(DISTINCT i.employee_id),
                    sum(i.gross_minor)::bigint, sum(i.deductions_minor)::bigint,
                    sum(i.advances_minor)::bigint, sum(i.net_minor)::bigint,
                    sum(i.employer_minor)::bigint, sum(i.base_net_minor)::bigint
             FROM payroll_runs r
             JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
             JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
             WHERE r.tenant_id = $1
               AND CASE WHEN $2::uuid IS NULL
                        THEN r.period_end >= $3 AND r.period_start <= $4 AND ",
        salaires_verses!(),
        " ELSE r.id = $2 AND ",
        cycles_lisibles!(),
        " END
             GROUP BY 1, 2, 3 ORDER BY 1, 2 DESC, 3"
    ))
    .bind(op.acteur.tenant_id())
    .bind(filtres.cycle_paie)
    .bind(du)
    .bind(au)
    .fetch_all(&mut **op)
    .await?;
    let lignes = fonctions
        .into_iter()
        .map(|(fonction, devise, base, employes, a, b, c, d, e, f)| {
            let sommes = Sommes {
                employes,
                montants: [a, b, c, d, e, f],
            };
            let mut ligne = vec![Cellule::Texte(fonction)];
            ligne.extend(cellules(&sommes, &devise, &base));
            Ligne::nouvelle(ligne)
        })
        .collect();
    let mut colonnes = vec![
        colonne("function", "Fonction", Nature::Texte),
        colonne("employees", "Employés", Nature::Entier),
    ];
    colonnes.extend(MONTANTS);
    Ok(Tableau::nouveau(
        "by_function",
        if filtres.cycle_paie.is_some() {
            "Par fonction"
        } else {
            "Par fonction, cycles versés"
        },
        colonnes,
        lignes,
    ))
}

type LigneEmploye = (
    Uuid,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
);

async fn par_employe(
    op: &mut Operation<'_>,
    filtres: &Filtres,
    (du, au): (NaiveDate, NaiveDate),
    limite: i64,
) -> Result<Tableau, ErreurApi> {
    let employes: Vec<LigneEmploye> = sqlx::query_as(concat!(
        "SELECT e.id, r.period_label, e.employee_number,
                concat_ws(' ', p.last_name, p.middle_name, p.first_name), e.function_title,
                i.currency, r.base_currency, i.gross_minor, i.deductions_minor, i.advances_minor,
                i.net_minor, i.employer_minor, i.base_net_minor
         FROM payroll_runs r
         JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE r.tenant_id = $1
           AND CASE WHEN $2::uuid IS NULL
                    THEN r.period_end >= $3 AND r.period_start <= $4 AND ",
        salaires_verses!(),
        " ELSE r.id = $2 AND ",
        cycles_lisibles!(),
        " END
         ORDER BY r.period_start, r.created_at, p.search_name, e.id LIMIT $5"
    ))
    .bind(op.acteur.tenant_id())
    .bind(filtres.cycle_paie)
    .bind(du)
    .bind(au)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let lignes = employes
        .into_iter()
        .map(
            |(id, cycle, numero, nom, fonction, devise, base, a, b, c, d, e, f)| {
                let mut ligne = vec![
                    Cellule::Texte(cycle),
                    Cellule::Texte(numero),
                    Cellule::Texte(nom),
                    Cellule::Texte(fonction),
                ];
                ligne.extend([a, b, c, d, e].map(|montant| Cellule::montant(montant, &devise)));
                ligne.push(Cellule::montant(f, &base));
                Ligne::nouvelle(ligne).avec_lien(format!("/personnel/{id}"))
            },
        )
        .collect();
    let mut colonnes = vec![
        colonne("run", "Cycle", Nature::Texte),
        colonne("number", "Matricule", Nature::Texte),
        colonne("name", "Employé", Nature::Texte),
        colonne("function", "Fonction", Nature::Texte),
    ];
    colonnes.extend(MONTANTS);
    Ok(Tableau::nouveau(
        "by_employee",
        "Par employé",
        colonnes,
        lignes,
    ))
}
