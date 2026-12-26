//! Cycles de paie. Exige `payroll.read` ET `salary.read` (contrôlés avant
//! l'appel) sur tout l'établissement.

use chrono::NaiveDate;
use rust_decimal::Decimal;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::change::{Conversion, taux_en_francs};
use crate::contexte::{Contexte, ETATS_PAIE, Filtres, date_fr};
use crate::rapport::{Cellule, Colonne, Etendue, Ligne, Nature, Rapport, Tableau, colonne};

const MONTANTS: [Colonne; 7] = [
    colonne("gross", "Brut", Nature::Montant),
    colonne("deductions", "Retenues", Nature::Montant),
    colonne("advances", "Avances reprises", Nature::Montant),
    colonne("net", "Net à payer", Nature::Montant),
    colonne("employer", "Charges patronales", Nature::Montant),
    colonne("exchange_rate", "Taux", Nature::Taux),
    colonne("equivalent", "Équivalent net", Nature::Montant),
];

/// Ajoutées au détail par employé dès qu'un salaire a été remis dans une autre devise
/// que celle de son contrat.
const REMISES: [Colonne; 3] = [
    colonne("paid", "Somme remise", Nature::Montant),
    colonne("paid_rate", "Taux du versement", Nature::Taux),
    colonne("rounding", "Arrondi aux billets", Nature::Montant),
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

/// Un cycle versé dont un salaire est revenu n'est pas « versé » ; un cycle clôturé
/// garde `paid` en base.
macro_rules! etat_du_cycle {
    () => {
        "CASE WHEN EXISTS (SELECT 1 FROM payslips_due p WHERE p.tenant_id = r.tenant_id
                              AND p.payroll_run_id = r.id)
              THEN 'partially_paid'
              WHEN r.status = 'paid' AND r.closed_at IS NOT NULL THEN 'closed'
              ELSE r.status END"
    };
}

/// Filtres communs à toutes les lectures : `$2` cycle, `$3` et `$4` dates (sans
/// cycle choisi), `$5` employé, `$6` fonction, `$7` état du cycle.
macro_rules! paies_choisies {
    () => {
        concat!(
            "r.tenant_id = $1
             AND CASE WHEN $2::uuid IS NULL THEN r.period_end >= $3 AND r.period_start <= $4
                      ELSE r.id = $2 END
             AND ($5::uuid IS NULL OR i.employee_id = $5)
             AND ($6::text IS NULL OR e.function_title = $6)
             AND ($7::text IS NULL OR ",
            etat_du_cycle!(),
            " = $7)"
        )
    };
}

/// Paies d'un détail : celles du cycle ou de l'état choisi, sinon seulement les
/// salaires versés.
macro_rules! paies_detaillees {
    () => {
        concat!(
            paies_choisies!(),
            " AND CASE WHEN $2::uuid IS NULL AND $7::text IS NULL THEN ",
            salaires_verses!(),
            " ELSE ",
            cycles_lisibles!(),
            " END"
        )
    };
}

/// Lie `$1` à `$7`, dans l'ordre de [`paies_choisies!`].
macro_rules! lier {
    ($requete:expr, $op:expr, $filtres:expr, $dates:expr) => {
        $requete
            .bind($op.acteur.tenant_id())
            .bind($filtres.cycle_paie)
            .bind($dates.0)
            .bind($dates.1)
            .bind($filtres.employe)
            .bind($filtres.fonction.as_deref())
            .bind($filtres.etat_paie)
    };
}

fn etat_fr(code: &str) -> &str {
    ETATS_PAIE
        .iter()
        .find(|(connu, _)| *connu == code)
        .map_or(code, |(_, nom)| nom)
}

/// Brut, retenues, avances, net, charges patronales, équivalent du net.
type Sommes = [i64; 6];

/// Taux moyen de plusieurs paies ; un cycle, lui, n'en a qu'un, exact.
fn taux_moyen(sommes: &Sommes, devise: &str, base: &str) -> Option<Decimal> {
    Conversion::nouvelle(sommes[3], devise, sommes[5], base).taux_moyen()
}

fn cellules(sommes: &Sommes, devise: &str, base: &str, taux: Option<Decimal>) -> Vec<Cellule> {
    let mut cellules: Vec<Cellule> = sommes[..5]
        .iter()
        .map(|montant| Cellule::montant(*montant, devise))
        .collect();
    cellules.push(taux.into());
    cellules.push(Cellule::montant(sommes[5], base));
    cellules
}

/// Cycle, mois, dates, état, correctif, devises, employés, les six sommes, taux.
#[derive(sqlx::FromRow)]
struct LigneCycle {
    id: Uuid,
    period_label: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    etat: String,
    correctif: bool,
    currency: String,
    base_currency: String,
    employes: i64,
    sommes: Vec<i64>,
    taux: Option<Decimal>,
}

/// Les six sommes d'un groupe de paies, dans l'ordre de [`Sommes`].
macro_rules! sommes {
    () => {
        "ARRAY[sum(i.gross_minor), sum(i.deductions_minor), sum(i.advances_minor),
               sum(i.net_minor), sum(i.employer_minor), sum(i.base_net_minor)]::bigint[]"
    };
}

fn sommes(lues: Vec<i64>) -> Sommes {
    lues.try_into().unwrap_or_default()
}

pub async fn construire(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    filtres: &Filtres,
    listes: bool,
    etendue: Etendue,
) -> Result<Rapport, ErreurApi> {
    for permission in ["payroll.read", "salary.read"] {
        if !op.perimetre(permission).await?.complet {
            return Err(ErreurApi::interdit());
        }
    }
    let dates = (
        filtres.du.unwrap_or(contexte.annee_debut),
        filtres.au.unwrap_or(contexte.annee_fin),
    );
    let requete = sqlx::query_as(concat!(
        "SELECT r.id, r.period_label, r.period_start, r.period_end, ",
        etat_du_cycle!(),
        " AS etat, r.corrects_run_id IS NOT NULL AS correctif, i.currency, r.base_currency,
                count(*) AS employes, ",
        sommes!(),
        " AS sommes, max(CASE WHEN i.currency <> r.base_currency THEN ",
        taux_en_francs!("x"),
        " END) AS taux
         FROM payroll_runs r
         JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         LEFT JOIN exchange_rates x ON x.tenant_id = r.tenant_id AND x.id = r.exchange_rate_id
         WHERE ",
        paies_choisies!(),
        " AND ",
        cycles_lisibles!(),
        " GROUP BY r.tenant_id, r.id, r.period_label, r.period_start, r.period_end, r.status,
                  r.corrects_run_id, r.base_currency, r.created_at, i.currency
         ORDER BY r.period_start, r.created_at, i.currency DESC"
    ));
    let lignes: Vec<LigneCycle> = lier!(requete, op, filtres, dates)
        .fetch_all(&mut **op)
        .await?;
    let reduit =
        filtres.employe.is_some() || filtres.fonction.is_some() || filtres.etat_paie.is_some();
    if filtres.cycle_paie.is_some() && !reduit && lignes.is_empty() {
        return Err(ErreurApi::introuvable(
            "Cycle de paie introuvable ou non calculé.",
        ));
    }

    // Un cycle annulé vu seul n'a pas son pendant : son total n'aurait pas de sens.
    let requete = sqlx::query_as(concat!(
        "SELECT i.currency, r.base_currency, ",
        sommes!(),
        " FROM payroll_runs r
         JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         WHERE ",
        paies_choisies!(),
        " AND ",
        salaires_verses!(),
        " AND (($2::uuid IS NULL AND $7::text IS NULL) OR r.status = 'paid')
         GROUP BY 1, 2 ORDER BY 1 DESC, 2 DESC"
    ));
    let verse: Vec<(String, String, Vec<i64>)> = lier!(requete, op, filtres, dates)
        .fetch_all(&mut **op)
        .await?;
    let mut cycles = Vec::with_capacity(lignes.len());
    let (mut en_attente, mut incomplets) = (false, false);
    for cycle in lignes {
        en_attente |= matches!(cycle.etat.as_str(), "calculated" | "approved");
        incomplets |= cycle.etat == "partially_paid";
        let mut ligne = vec![
            Cellule::Texte(if cycle.correctif {
                format!("{} (correctif)", cycle.period_label)
            } else {
                cycle.period_label
            }),
            Cellule::Jour(cycle.period_start),
            Cellule::Jour(cycle.period_end),
            Cellule::texte(etat_fr(&cycle.etat)),
            Cellule::Entier(cycle.employes),
        ];
        ligne.extend(cellules(
            &sommes(cycle.sommes),
            &cycle.currency,
            &cycle.base_currency,
            cycle.taux,
        ));
        cycles.push(Ligne::nouvelle(ligne).avec_lien(
            contexte.lien_web(&format!("/rapports?rapport=payroll&run_id={}", cycle.id)),
        ));
    }
    let detail = filtres.cycle_paie.is_some() || reduit;
    let detail_a_part = !detail && !verse.is_empty();
    let totaux = verse
        .into_iter()
        .map(|(devise, base, lues)| {
            // Un même employé figure dans plusieurs cycles : pas de total.
            let mut ligne = vec![Cellule::Vide; 5];
            ligne[0] = Cellule::Texte(format!("Total versé {devise}"));
            let sommes = sommes(lues);
            let taux = taux_moyen(&sommes, &devise, &base);
            ligne.extend(cellules(&sommes, &devise, &base, taux));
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
    let remises = sommes_remises(op, filtres, dates).await?;
    let change = !remises.lignes.is_empty();
    tableaux.push(remises);
    tableaux.push(par_fonction(op, filtres, dates).await?);
    if listes || detail {
        tableaux.push(par_employe(op, filtres, dates, etendue, change).await?);
    }
    tableaux.retain(Tableau::a_montrer);

    let mut avis = Vec::new();
    if tableaux.is_empty() {
        avis.push(if reduit {
            "Aucune paie ne correspond à ces filtres.".to_string()
        } else {
            "Aucun cycle de paie calculé dans cet intervalle.".to_string()
        });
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
    let mut lisibles = Vec::new();
    if filtres.cycle_paie.is_none() {
        lisibles.push(format!("Du {} au {}", date_fr(dates.0), date_fr(dates.1)));
    }
    lisibles.extend(
        filtres
            .etat_paie
            .map(|code| format!("État : {}", etat_fr(code))),
    );
    lisibles.extend(
        filtres
            .fonction
            .as_ref()
            .map(|nom| format!("Fonction : {nom}")),
    );
    lisibles.extend(
        nom_de_l_employe(op, filtres)
            .await?
            .map(|nom| format!("Employé : {nom}")),
    );
    let mut definitions = vec![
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
            "Taux",
            "Francs congolais pour un dollar : le taux figé du cycle de paie. Sur plusieurs \
             cycles, leur moyenne pondérée par les montants."
                .into(),
        ),
        (
            "Équivalent net",
            "Contre-valeur du net au taux figé du cycle de paie.".into(),
        ),
    ];
    if change {
        definitions.push((
            "Somme remise",
            "Ce qui a quitté la caisse ou la banque, dans la devise remise, au taux validé en \
             vigueur le jour du versement. Un salaire converti en francs monte au billet de \
             50 CDF suivant : l'écart se lit dans « Arrondi aux billets ». Un virement revenu \
             n'y figure pas."
                .into(),
        ));
    }
    Ok(Rapport {
        code: "payroll",
        titre: "Paie",
        filtres: lisibles,
        tableaux,
        listes: detail_a_part
            .then_some(("by_employee", "Cycles versés, par employé"))
            .into_iter()
            .collect(),
        definitions,
        avis,
    })
}

async fn nom_de_l_employe(
    op: &mut Operation<'_>,
    filtres: &Filtres,
) -> Result<Option<String>, ErreurApi> {
    let Some(employe) = filtres.employe else {
        return Ok(None);
    };
    sqlx::query_scalar(
        "SELECT concat_ws(' ', p.last_name, p.middle_name, p.first_name)
         FROM employees e JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE e.tenant_id = $1 AND e.id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(employe)
    .fetch_optional(&mut **op)
    .await?
    .map(Some)
    .ok_or_else(|| ErreurApi::introuvable("Employé introuvable."))
}

/// Versement effectif d'une fiche, d'alias `v`, et son taux, d'alias `y`. Nul tant que
/// rien n'est versé ; sa devise reste vide quand c'est celle du contrat.
macro_rules! versement {
    () => {
        " LEFT JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
          LEFT JOIN payslip_payments v ON v.tenant_id = f.tenant_id AND v.payslip_id = f.id
               AND v.status = 'paid'
          LEFT JOIN exchange_rates y ON y.tenant_id = v.tenant_id AND y.id = v.exchange_rate_id "
    };
}

/// Salaires remis dans une autre devise que celle du contrat, par cycle et par taux
/// (FR-PAY-008).
async fn sommes_remises(
    op: &mut Operation<'_>,
    filtres: &Filtres,
    dates: (NaiveDate, NaiveDate),
) -> Result<Tableau, ErreurApi> {
    /// Cycle, état, effectif, devises du contrat et remise, net, remis, arrondi, taux.
    type Remise = (String, String, i64, String, String, i64, i64, i64, Decimal);
    let requete = sqlx::query_as(concat!(
        "SELECT r.period_label, ",
        etat_du_cycle!(),
        " AS etat, count(*), i.currency, v.currency, sum(i.net_minor)::bigint,
                sum(v.amount_minor)::bigint, sum(v.rounding_minor)::bigint, ",
        taux_en_francs!("y"),
        " FROM payroll_runs r
         JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id",
        versement!(),
        "WHERE v.currency IS NOT NULL AND ",
        paies_detaillees!(),
        " GROUP BY r.tenant_id, r.id, r.period_label, r.period_start, r.status, r.closed_at,
                  r.created_at, i.currency, v.currency, y.id, y.from_currency, y.rate,
                  y.effective_at
         ORDER BY r.period_start, r.created_at, i.currency DESC, y.effective_at, y.id"
    ));
    let remises: Vec<Remise> = lier!(requete, op, filtres, dates)
        .fetch_all(&mut **op)
        .await?;
    let lignes = remises
        .into_iter()
        .map(
            |(cycle, etat, employes, contrat, remise, net, somme, arrondi, taux)| {
                Ligne::nouvelle(vec![
                    Cellule::Texte(cycle),
                    Cellule::texte(etat_fr(&etat)),
                    Cellule::Entier(employes),
                    Cellule::montant(net, &contrat),
                    Cellule::montant(somme, &remise),
                    Some(taux).into(),
                    Cellule::montant(arrondi, &remise),
                ])
            },
        )
        .collect();
    let mut colonnes = vec![
        colonne("run", "Cycle", Nature::Texte),
        colonne("status", "État", Nature::Texte),
        colonne("employees", "Employés", Nature::Entier),
        colonne("net", "Net des fiches", Nature::Montant),
    ];
    colonnes.extend(REMISES);
    Ok(Tableau::nouveau(
        "payouts",
        "Salaires remis dans une autre devise",
        colonnes,
        lignes,
    ))
}

async fn par_fonction(
    op: &mut Operation<'_>,
    filtres: &Filtres,
    dates: (NaiveDate, NaiveDate),
) -> Result<Tableau, ErreurApi> {
    /// Fonction, devise, devise de référence, employés, puis les six sommes.
    type Fonction = (String, String, String, i64, Vec<i64>);
    let requete = sqlx::query_as(concat!(
        "SELECT e.function_title, i.currency, r.base_currency, count(DISTINCT i.employee_id), ",
        sommes!(),
        " FROM payroll_runs r
         JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         WHERE ",
        paies_detaillees!(),
        " GROUP BY 1, 2, 3 ORDER BY 1, 2 DESC, 3"
    ));
    let fonctions: Vec<Fonction> = lier!(requete, op, filtres, dates)
        .fetch_all(&mut **op)
        .await?;
    let lignes = fonctions
        .into_iter()
        .map(|(fonction, devise, base, employes, lues)| {
            let sommes = sommes(lues);
            let mut ligne = vec![Cellule::Texte(fonction), Cellule::Entier(employes)];
            let taux = taux_moyen(&sommes, &devise, &base);
            ligne.extend(cellules(&sommes, &devise, &base, taux));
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
        titre("Par fonction", filtres),
        colonnes,
        lignes,
    ))
}

/// Sans cycle ni état choisi, un détail ne porte que sur les salaires versés.
fn titre(sujet: &str, filtres: &Filtres) -> String {
    if filtres.cycle_paie.is_some() || filtres.etat_paie.is_some() {
        sujet.to_string()
    } else {
        format!("{sujet}, cycles versés")
    }
}

#[derive(sqlx::FromRow)]
struct LigneEmploye {
    id: Uuid,
    period_label: String,
    etat: String,
    employee_number: String,
    nom: String,
    function_title: String,
    contrat: Option<String>,
    salaire: i64,
    currency: String,
    base_currency: String,
    sommes: Vec<i64>,
    taux: Option<Decimal>,
    devise_remise: Option<String>,
    remis: Option<i64>,
    arrondi: Option<i64>,
    taux_remis: Option<Decimal>,
}

/// `change` : un salaire au moins a été remis dans une autre devise que son contrat.
async fn par_employe(
    op: &mut Operation<'_>,
    filtres: &Filtres,
    dates: (NaiveDate, NaiveDate),
    etendue: Etendue,
    change: bool,
) -> Result<Tableau, ErreurApi> {
    let (limite, decalage) = etendue.bornes();
    let requete = sqlx::query_as(concat!(
        "SELECT e.id, r.period_label,
                CASE WHEN EXISTS (SELECT 1 FROM payslips_due p WHERE p.tenant_id = i.tenant_id
                                     AND p.payroll_item_id = i.id)
                     THEN 'due' ELSE r.status END AS etat,
                e.employee_number, concat_ws(' ', p.last_name, p.middle_name, p.first_name) AS nom,
                e.function_title, t.name AS contrat, i.base_salary_minor AS salaire, i.currency,
                r.base_currency,
                ARRAY[i.gross_minor, i.deductions_minor, i.advances_minor, i.net_minor,
                      i.employer_minor, i.base_net_minor] AS sommes,
                CASE WHEN i.currency <> r.base_currency THEN ",
        taux_en_francs!("x"),
        " END AS taux,
                coalesce(v.currency, CASE WHEN v.id IS NOT NULL THEN i.currency END)
                    AS devise_remise,
                coalesce(v.amount_minor, CASE WHEN v.id IS NOT NULL THEN i.net_minor END) AS remis,
                v.rounding_minor AS arrondi, ",
        taux_en_francs!("y"),
        " AS taux_remis
         FROM payroll_runs r
         JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id",
        versement!(),
        "JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         LEFT JOIN contracts k ON k.tenant_id = i.tenant_id AND k.id = i.contract_id
         LEFT JOIN contract_types t ON t.tenant_id = k.tenant_id AND t.id = k.contract_type_id
         LEFT JOIN exchange_rates x ON x.tenant_id = r.tenant_id AND x.id = r.exchange_rate_id
         WHERE ",
        paies_detaillees!(),
        " ORDER BY r.period_start, r.created_at, p.search_name, e.id, i.id LIMIT $8 OFFSET $9"
    ));
    let employes: Vec<LigneEmploye> = lier!(requete, op, filtres, dates)
        .bind(limite)
        .bind(decalage)
        .fetch_all(&mut **op)
        .await?;
    let total: i64 = match etendue {
        Etendue::Jusqua(_) => 0,
        Etendue::Page(_) => {
            let requete = sqlx::query_scalar(concat!(
                "SELECT count(*) FROM payroll_runs r
                 JOIN payroll_items i ON i.tenant_id = r.tenant_id AND i.payroll_run_id = r.id
                 JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
                 WHERE ",
                paies_detaillees!()
            ));
            lier!(requete, op, filtres, dates)
                .fetch_one(&mut **op)
                .await?
        }
    };
    let lignes = employes
        .into_iter()
        .map(|employe| {
            let mut ligne = vec![
                Cellule::Texte(employe.period_label),
                Cellule::texte(match employe.etat.as_str() {
                    "due" => "Resté dû",
                    etat => etat_fr(etat),
                }),
                Cellule::Texte(employe.employee_number),
                Cellule::Texte(employe.nom),
                Cellule::Texte(employe.function_title),
                employe.contrat.into(),
                Cellule::montant(employe.salaire, &employe.currency),
            ];
            ligne.extend(cellules(
                &sommes(employe.sommes),
                &employe.currency,
                &employe.base_currency,
                employe.taux,
            ));
            if change {
                let somme = |montant: Option<i64>| match (montant, &employe.devise_remise) {
                    (Some(montant), Some(devise)) => Cellule::montant(montant, devise),
                    _ => Cellule::Vide,
                };
                ligne.push(somme(employe.remis));
                ligne.push(employe.taux_remis.into());
                ligne.push(somme(employe.arrondi));
            }
            Ligne::nouvelle(ligne).avec_lien(format!("/personnel/{}", employe.id))
        })
        .collect();
    let mut colonnes = vec![
        colonne("run", "Cycle", Nature::Texte),
        colonne("status", "État", Nature::Texte),
        colonne("number", "Matricule", Nature::Texte),
        colonne("name", "Employé", Nature::Texte),
        colonne("function", "Fonction", Nature::Texte),
        colonne("contract", "Contrat", Nature::Texte),
        colonne("base_salary", "Salaire de base", Nature::Montant),
    ];
    colonnes.extend(MONTANTS);
    if change {
        colonnes.extend(REMISES);
    }
    Ok(Tableau::nouveau(
        "by_employee",
        titre("Par employé", filtres),
        colonnes,
        lignes,
    )
    .avec_page("page", etendue, total))
}
