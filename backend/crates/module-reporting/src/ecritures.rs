//! Écritures ligne à ligne, calculées seulement à l'export : encaissements,
//! factures, avoirs, remboursements, dépenses. Mêmes filtres et mêmes droits que
//! la synthèse : la somme d'une liste est le chiffre qu'elle détaille.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use rust_decimal::Decimal;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::change::taux_en_francs;
use crate::finances::{Acces, Cadre};
use crate::rapport::{Cellule, Ligne, Nature, Tableau, colonne};

/// Listes proposées à l'export, `(code, titre)`. Une facture n'a pas de mode de
/// paiement : avec ce filtre, ni factures ni avoirs.
pub fn proposees(acces: &Acces, un_mode: bool) -> Vec<(&'static str, &'static str)> {
    let mut listes = vec![("payments", "Journal des encaissements")];
    if !un_mode {
        listes.extend([("invoices", "Factures"), ("credit_notes", "Avoirs")]);
    }
    listes.push(("refunds", "Remboursements"));
    if acces.depenses {
        listes.push(("expenses", "Dépenses"));
    }
    listes
}

/// Liste de code `code`, au plus `limite` lignes ; `None` si l'acteur n'y a pas
/// droit ou si elle n'existe pas.
pub async fn lister(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
    code: &str,
    limite: i64,
) -> Result<Option<Tableau>, ErreurApi> {
    let proposee = proposees(acces, cadre.mode.is_some())
        .into_iter()
        .find(|(propose, _)| *propose == code);
    let Some((code, titre)) = proposee else {
        return Ok(None);
    };
    let (colonnes, lignes) = match code {
        "payments" => encaissements(op, cadre, acces, limite).await?,
        "invoices" => factures(op, cadre, acces, limite).await?,
        "credit_notes" => avoirs(op, cadre, acces, limite).await?,
        "refunds" => remboursements(op, cadre, acces, limite).await?,
        _ => depenses(op, cadre, limite).await?,
    };
    let tableau = Tableau::nouveau(code, titre, colonnes, lignes);
    let totaux = totaux(&tableau);
    Ok(Some(tableau.avec_totaux(totaux)))
}

type Contenu = (Vec<crate::rapport::Colonne>, Vec<Ligne>);

/// Une ligne par devise. La première colonne de montants dit à quelle devise
/// appartient une écriture ; un équivalent dont la devise de référence a changé
/// en cours de route n'a pas de somme.
fn totaux(tableau: &Tableau) -> Vec<Ligne> {
    let montants: Vec<usize> = (0..tableau.colonnes.len())
        .filter(|rang| tableau.colonnes[*rang].nature == Nature::Montant)
        .collect();
    let mut sommes: BTreeMap<&'static str, Vec<Cellule>> = BTreeMap::new();
    let mut melanges = BTreeSet::new();
    for ligne in &tableau.lignes {
        let Some(Cellule::Montant(_, devise)) =
            montants.first().and_then(|rang| ligne.cellules.get(*rang))
        else {
            continue;
        };
        let somme = sommes.entry(devise.code()).or_insert_with(|| {
            let mut cellules = vec![Cellule::Vide; tableau.colonnes.len()];
            cellules[0] = Cellule::Texte(format!("Total {devise}"));
            cellules
        });
        for rang in &montants {
            match (&mut somme[*rang], &ligne.cellules[*rang]) {
                (Cellule::Montant(cumul, d), Cellule::Montant(montant, e)) if d == e => {
                    *cumul += montant;
                }
                (vide @ Cellule::Vide, montant @ Cellule::Montant(..)) => *vide = montant.clone(),
                (Cellule::Montant(..), Cellule::Montant(..)) => {
                    melanges.insert((devise.code(), *rang));
                }
                _ => {}
            }
        }
    }
    for (devise, rang) in melanges {
        if let Some(somme) = sommes.get_mut(devise) {
            somme[rang] = Cellule::Vide;
        }
    }
    // Le dollar d'abord, comme dans les autres tableaux.
    sommes.into_values().rev().map(Ligne::nouvelle).collect()
}

/// Montant à montrer, ou rien quand il est nul : une colonne d'avances se lit
/// d'un coup d'œil si elle n'est pas remplie de zéros.
fn non_nul(mineur: i64, devise: &str) -> Cellule {
    match mineur {
        0 => Cellule::Vide,
        _ => Cellule::montant(mineur, devise),
    }
}

async fn encaissements(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
    limite: i64,
) -> Result<Contenu, ErreurApi> {
    type Encaissement = (
        Uuid,
        NaiveDate,
        String,
        String,
        Option<String>,
        String,
        Option<String>,
        Option<bool>,
        i64,
        i64,
        String,
        Option<Decimal>,
        i64,
        String,
    );
    let paiements: Vec<Encaissement> = sqlx::query_as(concat!(
        "SELECT p.id, (p.paid_at AT TIME ZONE $9)::date, p.number,
                concat_ws(' ', pe.last_name, pe.middle_name, pe.first_name), c.display_name,
                m.name, p.reference, f.reste, coalesce(a.disponible, 0)::bigint, p.amount_minor,
                p.currency, ",
        taux_en_francs!("x"),
        ", p.base_amount_minor, p.base_currency
         FROM payments p
         JOIN payment_methods m ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
         JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
         JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
         LEFT JOIN exchange_rates x ON x.tenant_id = p.tenant_id AND x.id = p.exchange_rate_id
         LEFT JOIN (
             SELECT DISTINCT ON (student_id) student_id, class_id FROM enrollments
             WHERE tenant_id = $1 AND academic_year_id = $2
             ORDER BY student_id, (status = 'active') DESC, enrollment_date DESC
         ) e ON e.student_id = p.student_id
         LEFT JOIN classes c ON c.tenant_id = p.tenant_id AND c.id = e.class_id
         -- Factures que ce paiement règle : l'une garde-t-elle un reste dû ?
         LEFT JOIN LATERAL (
             SELECT bool_or(i.balance_minor > 0) AS reste
             FROM payment_allocations l
             JOIN invoices i ON i.tenant_id = l.tenant_id AND i.id = l.invoice_id
             WHERE l.tenant_id = p.tenant_id AND l.payment_id = p.id AND l.reversed_at IS NULL
         ) f ON true
         LEFT JOIN LATERAL (
             SELECT sum(k.remaining_minor) AS disponible FROM student_credits k
             WHERE k.tenant_id = p.tenant_id AND k.source_payment_id = p.id
               AND k.status = 'available'
         ) a ON true
         WHERE p.tenant_id = $1 AND p.academic_year_id = $2 AND p.status = 'validated'
           AND p.paid_at >= ($3::date::timestamp AT TIME ZONE $9)
           AND p.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $9)
           AND ($5 OR EXISTS (
               SELECT 1 FROM enrollments v WHERE v.tenant_id = p.tenant_id
                 AND v.student_id = p.student_id AND v.academic_year_id = p.academic_year_id
                 AND v.class_id = ANY($6)))
           AND ($7::text IS NULL OR p.currency = $7)
           AND ($8::uuid IS NULL OR p.payment_method_id = $8)
         ORDER BY p.paid_at DESC, p.number LIMIT $10"
    ))
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.paiements.tout)
    .bind(&acces.paiements.classes)
    .bind(cadre.devise)
    .bind(cadre.mode)
    .bind(&cadre.contexte.fuseau)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let lignes = paiements
        .into_iter()
        .map(
            |(
                id,
                jour,
                numero,
                eleve,
                classe,
                mode,
                reference,
                reste,
                avance,
                montant,
                devise,
                taux,
                equivalent,
                base,
            )| {
                Ligne::nouvelle(vec![
                    Cellule::Jour(jour),
                    Cellule::Texte(numero),
                    Cellule::Texte(eleve),
                    classe.into(),
                    Cellule::Texte(mode),
                    reference.into(),
                    Cellule::texte(match (reste, avance) {
                        (Some(true), _) => "Partiel",
                        (Some(false), _) => "Solde",
                        (None, 0) => "Remboursé",
                        (None, _) => "Avance",
                    }),
                    Cellule::montant(montant, &devise),
                    taux.into(),
                    Cellule::montant(equivalent, &base),
                    non_nul(avance, &devise),
                ])
                .avec_lien(format!("/finances/paiements/{id}"))
            },
        )
        .collect();
    Ok((
        vec![
            colonne("date", "Date", Nature::Date),
            colonne("number", "Paiement", Nature::Texte),
            colonne("student", "Élève", Nature::Texte),
            colonne("class", "Classe", Nature::Texte),
            colonne("method", "Mode", Nature::Texte),
            colonne("reference", "Référence", Nature::Texte),
            colonne("settles", "Nature", Nature::Texte),
            colonne("collected", "Encaissé", Nature::Montant),
            colonne("exchange_rate", "Taux", Nature::Taux),
            colonne("equivalent", "Équivalent", Nature::Montant),
            colonne("advance", "Avance disponible", Nature::Montant),
        ],
        lignes,
    ))
}

async fn factures(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
    limite: i64,
) -> Result<Contenu, ErreurApi> {
    type Facture = (
        Uuid,
        NaiveDate,
        String,
        String,
        String,
        Option<NaiveDate>,
        String,
        String,
        i64,
        i64,
        i64,
        i64,
        i64,
    );
    let factures: Vec<Facture> = sqlx::query_as(
        "SELECT i.id, i.issue_date, i.number,
                concat_ws(' ', pe.last_name, pe.middle_name, pe.first_name), c.display_name,
                i.due_date, i.status, i.currency, i.total_minor, i.credited_minor, i.paid_minor,
                i.balance_minor, coalesce(t.retard, 0)::bigint
         FROM invoices i
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
         JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
         LEFT JOIN (
             SELECT invoice_id, sum(amount_minor - paid_minor) AS retard
             FROM echeances_en_vigueur
             WHERE tenant_id = $1 AND due_date < $8 AND paid_minor < amount_minor
             GROUP BY invoice_id
         ) t ON t.invoice_id = i.id AND i.status IN ('issued', 'partially_paid')
         WHERE i.tenant_id = $1 AND i.academic_year_id = $2
           AND i.status IN ('issued', 'partially_paid', 'paid')
           AND i.issue_date BETWEEN $3 AND $4 AND ($5 OR e.class_id = ANY($6))
           AND ($7::text IS NULL OR i.currency = $7)
         ORDER BY i.issue_date DESC, i.number LIMIT $9",
    )
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.factures.tout)
    .bind(&acces.factures.classes)
    .bind(cadre.devise)
    .bind(cadre.contexte.aujourdhui)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let lignes = factures
        .into_iter()
        .map(
            |(
                id,
                emise,
                numero,
                eleve,
                classe,
                echeance,
                statut,
                devise,
                total,
                avoirs,
                regle,
                reste,
                retard,
            )| {
                Ligne::nouvelle(vec![
                    Cellule::Jour(emise),
                    Cellule::Texte(numero),
                    Cellule::Texte(eleve),
                    Cellule::Texte(classe),
                    echeance.into(),
                    // Mêmes mots que la liste des factures.
                    Cellule::texte(match statut.as_str() {
                        "issued" => "À payer",
                        "partially_paid" => "Payée en partie",
                        _ if regle == 0 && avoirs > 0 => "Soldée par avoir",
                        _ => "Payée",
                    }),
                    Cellule::montant(total, &devise),
                    non_nul(avoirs, &devise),
                    Cellule::montant(regle, &devise),
                    Cellule::montant(reste, &devise),
                    non_nul(retard, &devise),
                ])
                .avec_lien(format!("/finances/factures/{id}"))
            },
        )
        .collect();
    Ok((
        vec![
            colonne("date", "Émise le", Nature::Date),
            colonne("number", "Facture", Nature::Texte),
            colonne("student", "Élève", Nature::Texte),
            colonne("class", "Classe", Nature::Texte),
            colonne("due_date", "Échéance", Nature::Date),
            colonne("status", "État", Nature::Texte),
            colonne("invoiced", "Facturé", Nature::Montant),
            colonne("credited", "Avoirs", Nature::Montant),
            colonne("paid", "Réglé", Nature::Montant),
            colonne("balance", "Reste dû", Nature::Montant),
            colonne("overdue", "En retard", Nature::Montant),
        ],
        lignes,
    ))
}

async fn avoirs(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
    limite: i64,
) -> Result<Contenu, ErreurApi> {
    type Avoir = (
        Uuid,
        NaiveDate,
        String,
        String,
        String,
        String,
        String,
        String,
        i64,
        i64,
    );
    // Avoirs des factures de l'intervalle, comme la colonne « Avoirs » de la synthèse.
    let avoirs: Vec<Avoir> = sqlx::query_as(
        "SELECT i.id, (a.issued_at AT TIME ZONE $8)::date, a.number, i.number,
                concat_ws(' ', pe.last_name, pe.middle_name, pe.first_name), c.display_name,
                a.reason, a.currency, a.amount_minor, a.released_minor
         FROM credit_notes a
         JOIN invoices i ON i.tenant_id = a.tenant_id AND i.id = a.invoice_id
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
         JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
         WHERE a.tenant_id = $1 AND i.academic_year_id = $2
           AND i.status IN ('issued', 'partially_paid', 'paid')
           AND i.issue_date BETWEEN $3 AND $4 AND ($5 OR e.class_id = ANY($6))
           AND ($7::text IS NULL OR a.currency = $7)
         ORDER BY a.issued_at DESC, a.number LIMIT $9",
    )
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.factures.tout)
    .bind(&acces.factures.classes)
    .bind(cadre.devise)
    .bind(&cadre.contexte.fuseau)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let lignes = avoirs
        .into_iter()
        .map(
            |(facture, jour, numero, sur, eleve, classe, motif, devise, montant, rendu)| {
                Ligne::nouvelle(vec![
                    Cellule::Jour(jour),
                    Cellule::Texte(numero),
                    Cellule::Texte(sur),
                    Cellule::Texte(eleve),
                    Cellule::Texte(classe),
                    Cellule::Texte(motif),
                    Cellule::montant(montant, &devise),
                    non_nul(rendu, &devise),
                ])
                .avec_lien(format!("/finances/factures/{facture}"))
            },
        )
        .collect();
    Ok((
        vec![
            colonne("date", "Date", Nature::Date),
            colonne("number", "Avoir", Nature::Texte),
            colonne("invoice", "Facture", Nature::Texte),
            colonne("student", "Élève", Nature::Texte),
            colonne("class", "Classe", Nature::Texte),
            colonne("reason", "Motif", Nature::Texte),
            colonne("credited", "Montant", Nature::Montant),
            colonne("released", "Dont rendu en avance", Nature::Montant),
        ],
        lignes,
    ))
}

async fn remboursements(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    acces: &Acces,
    limite: i64,
) -> Result<Contenu, ErreurApi> {
    type Remboursement = (
        Uuid,
        NaiveDate,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        i64,
        String,
        Option<Decimal>,
        i64,
        String,
    );
    let remboursements: Vec<Remboursement> = sqlx::query_as(concat!(
        "SELECT p.id, (r.paid_at AT TIME ZONE $9)::date, r.number, p.number,
                concat_ws(' ', pe.last_name, pe.middle_name, pe.first_name), c.display_name,
                m.name, r.reason, r.amount_minor, r.currency, ",
        taux_en_francs!("x"),
        ", r.base_amount_minor, p.base_currency
         FROM refunds r
         JOIN payments p ON p.tenant_id = r.tenant_id AND p.id = r.payment_id
         JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
         JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
         LEFT JOIN payment_methods m ON m.tenant_id = r.tenant_id AND m.id = r.payment_method_id
         LEFT JOIN exchange_rates x ON x.tenant_id = r.tenant_id AND x.id = r.exchange_rate_id
         LEFT JOIN (
             SELECT DISTINCT ON (student_id) student_id, class_id FROM enrollments
             WHERE tenant_id = $1 AND academic_year_id = $2
             ORDER BY student_id, (status = 'active') DESC, enrollment_date DESC
         ) e ON e.student_id = p.student_id
         LEFT JOIN classes c ON c.tenant_id = p.tenant_id AND c.id = e.class_id
         WHERE r.tenant_id = $1 AND p.academic_year_id = $2 AND r.status = 'paid'
           AND r.paid_at >= ($3::date::timestamp AT TIME ZONE $9)
           AND r.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $9)
           AND ($5 OR EXISTS (
               SELECT 1 FROM enrollments v WHERE v.tenant_id = p.tenant_id
                 AND v.student_id = p.student_id AND v.academic_year_id = p.academic_year_id
                 AND v.class_id = ANY($6)))
           AND ($7::text IS NULL OR r.currency = $7)
           AND ($8::uuid IS NULL OR p.payment_method_id = $8)
         ORDER BY r.paid_at DESC, r.number LIMIT $10"
    ))
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(acces.paiements.tout)
    .bind(&acces.paiements.classes)
    .bind(cadre.devise)
    .bind(cadre.mode)
    .bind(&cadre.contexte.fuseau)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let lignes = remboursements
        .into_iter()
        .map(
            |(
                paiement,
                jour,
                numero,
                origine,
                eleve,
                classe,
                mode,
                motif,
                montant,
                devise,
                taux,
                equivalent,
                base,
            )| {
                Ligne::nouvelle(vec![
                    Cellule::Jour(jour),
                    Cellule::Texte(numero),
                    Cellule::Texte(origine),
                    Cellule::Texte(eleve),
                    classe.into(),
                    mode.into(),
                    Cellule::Texte(motif),
                    Cellule::montant(montant, &devise),
                    taux.into(),
                    Cellule::montant(equivalent, &base),
                ])
                .avec_lien(format!("/finances/paiements/{paiement}"))
            },
        )
        .collect();
    Ok((
        vec![
            colonne("date", "Date", Nature::Date),
            colonne("number", "Remboursement", Nature::Texte),
            colonne("payment", "Paiement", Nature::Texte),
            colonne("student", "Élève", Nature::Texte),
            colonne("class", "Classe", Nature::Texte),
            colonne("method", "Mode", Nature::Texte),
            colonne("reason", "Motif", Nature::Texte),
            colonne("refunded", "Remboursé", Nature::Montant),
            colonne("exchange_rate", "Taux", Nature::Taux),
            colonne("equivalent", "Équivalent", Nature::Montant),
        ],
        lignes,
    ))
}

async fn depenses(
    op: &mut Operation<'_>,
    cadre: &Cadre<'_>,
    limite: i64,
) -> Result<Contenu, ErreurApi> {
    type Depense = (
        NaiveDate,
        String,
        String,
        Option<String>,
        String,
        Option<String>,
        i64,
        String,
        Option<Decimal>,
        i64,
    );
    let depenses: Vec<Depense> = sqlx::query_as(concat!(
        "SELECT (d.paid_at AT TIME ZONE $6)::date, d.number, c.name, d.vendor, d.description,
                m.name, d.amount_minor, d.currency, ",
        taux_en_francs!("x"),
        ", d.base_amount_minor
         FROM expenses d
         JOIN expense_categories c ON c.tenant_id = d.tenant_id AND c.id = d.category_id
         LEFT JOIN payment_methods m ON m.tenant_id = d.tenant_id AND m.id = d.payment_method_id
         LEFT JOIN exchange_rates x ON x.tenant_id = d.tenant_id AND x.id = d.exchange_rate_id
         WHERE d.tenant_id = $1 AND d.academic_year_id = $2 AND d.status = 'paid'
           AND d.paid_at >= ($3::date::timestamp AT TIME ZONE $6)
           AND d.paid_at < (($4::date + 1)::timestamp AT TIME ZONE $6)
           AND ($5::text IS NULL OR d.currency = $5)
         ORDER BY d.paid_at DESC, d.number LIMIT $7"
    ))
    .bind(cadre.tenant_id)
    .bind(cadre.contexte.annee_id)
    .bind(cadre.du)
    .bind(cadre.au)
    .bind(cadre.devise)
    .bind(&cadre.contexte.fuseau)
    .bind(limite)
    .fetch_all(&mut **op)
    .await?;
    let base = &cadre.contexte.devise_base;
    let lignes = depenses
        .into_iter()
        .map(
            |(
                jour,
                numero,
                categorie,
                beneficiaire,
                motif,
                mode,
                montant,
                devise,
                taux,
                equivalent,
            )| {
                Ligne::nouvelle(vec![
                    Cellule::Jour(jour),
                    Cellule::Texte(numero),
                    Cellule::Texte(categorie),
                    beneficiaire.into(),
                    Cellule::Texte(motif),
                    mode.into(),
                    Cellule::montant(montant, &devise),
                    taux.into(),
                    Cellule::montant(equivalent, base),
                ])
            },
        )
        .collect();
    Ok((
        vec![
            colonne("date", "Payée le", Nature::Date),
            colonne("number", "Dépense", Nature::Texte),
            colonne("category", "Catégorie", Nature::Texte),
            colonne("vendor", "Bénéficiaire", Nature::Texte),
            colonne("reason", "Objet", Nature::Texte),
            colonne("method", "Mode", Nature::Texte),
            colonne("spent", "Dépensé", Nature::Montant),
            colonne("exchange_rate", "Taux", Nature::Taux),
            colonne("equivalent", "Équivalent", Nature::Montant),
        ],
        lignes,
    ))
}

#[cfg(test)]
mod tests {
    use kernel::Devise;

    use super::*;

    #[test]
    fn une_liste_se_totalise_par_devise_sans_melanger_deux_references() {
        let ligne = |montant, devise, equivalent, base| {
            Ligne::nouvelle(vec![
                Cellule::texte("PAI"),
                Cellule::Montant(montant, devise),
                Cellule::Montant(equivalent, base),
                Cellule::Vide,
            ])
        };
        let (usd, cdf) = (Devise::Usd, Devise::Cdf);
        let mut tableau = Tableau::nouveau(
            "essai",
            "Essai",
            vec![
                colonne("number", "Paiement", Nature::Texte),
                colonne("collected", "Encaissé", Nature::Montant),
                colonne("equivalent", "Équivalent", Nature::Montant),
                colonne("advance", "Avance", Nature::Montant),
            ],
            vec![
                ligne(2_000, usd, 2_000, usd),
                ligne(56_000, cdf, 2_000, usd),
                ligne(28_000, cdf, 1_000, usd),
            ],
        );
        let sommes = |tableau: &Tableau| -> Vec<Vec<Cellule>> {
            totaux(tableau).into_iter().map(|l| l.cellules).collect()
        };
        assert_eq!(
            sommes(&tableau),
            [
                vec![
                    Cellule::texte("Total USD"),
                    Cellule::Montant(2_000, usd),
                    Cellule::Montant(2_000, usd),
                    Cellule::Vide,
                ],
                vec![
                    Cellule::texte("Total CDF"),
                    Cellule::Montant(84_000, cdf),
                    Cellule::Montant(3_000, usd),
                    Cellule::Vide,
                ],
            ]
        );
        // L'école a changé de devise de référence : ces équivalents ne s'ajoutent pas.
        tableau.lignes.push(ligne(10_000, cdf, 10_000, cdf));
        tableau.lignes.push(ligne(10_000, cdf, 400, usd));
        assert_eq!(
            sommes(&tableau)[1][1..3],
            [Cellule::Montant(104_000, cdf), Cellule::Vide]
        );
    }
}
