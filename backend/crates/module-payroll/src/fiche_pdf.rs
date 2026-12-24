//! Mise en page de la fiche de paie, à partir du seul instantané : le même
//! instantané redonne les mêmes octets.
//!
//! La fiche n'affirme aucune conformité légale (Q28) : elle dit d'où viennent
//! les rubriques et si aucune retenue n'a été appliquée.

use chrono::{DateTime, NaiveDate, Utc};
use edition::{Bloc, Cadre, Cellule, Colonne, Document, Format, Marges, Style, Tableau};
use kernel::Devise;
use serde::Deserialize;
use serde_json::Value;

use crate::format::{date_lisible, montant_lisible};

#[derive(Deserialize)]
struct Fiche {
    number: String,
    school: Ecole,
    run: Cycle,
    employee: Employe,
    contract: Contrat,
    currency: Devise,
    base_currency: Devise,
    days_covered: Option<i32>,
    days_in_period: Option<i32>,
    lines: Vec<Ligne>,
    totals: Totaux,
    exchange_rate: Option<Taux>,
    payment: Versement,
}

#[derive(Deserialize)]
struct Ecole {
    name: String,
    legal_name: Option<String>,
    approval_number: Option<String>,
    address: Option<String>,
    commune: Option<String>,
    phone: Option<String>,
    email: Option<String>,
}

#[derive(Deserialize)]
struct Cycle {
    period_label: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    corrects_period_label: Option<String>,
    correction_reason: Option<String>,
    approved_by: Option<String>,
    approved_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct Employe {
    display_name: String,
    employee_number: String,
    function_title: String,
    hire_date: NaiveDate,
}

#[derive(Deserialize)]
struct Contrat {
    r#type: String,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct Ligne {
    kind: String,
    label: String,
    percentage: Option<String>,
    base_amount_minor: Option<i64>,
    amount_minor: i64,
    note: Option<String>,
}

#[derive(Deserialize)]
struct Totaux {
    gross_minor: i64,
    deductions_minor: i64,
    advances_minor: i64,
    already_settled_minor: i64,
    overpaid_minor: i64,
    net_minor: i64,
    base_net_minor: i64,
}

#[derive(Deserialize)]
struct Taux {
    from_currency: String,
    to_currency: String,
    rate: String,
    effective_at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct Versement {
    date: NaiveDate,
    method: String,
    reference: String,
}

impl Ligne {
    fn intitule(&self) -> String {
        match &self.note {
            Some(note) => format!("{}\n{note}", self.label),
            None => self.label.clone(),
        }
    }

    fn taux(&self) -> String {
        self.percentage
            .as_deref()
            .map_or_else(String::new, |taux| format!("{} %", taux.replace('.', ",")))
    }
}

/// `None` si l'instantané n'a pas la forme attendue.
pub(crate) fn composer(
    instantane: &Value,
    empreinte: &str,
    emise_le: DateTime<Utc>,
) -> Option<Vec<u8>> {
    let fiche = Fiche::deserialize(instantane).ok()?;
    let montant = |valeur: i64| montant_lisible(valeur, fiche.currency);
    let reference = format!("Fiche de paie {}", fiche.number);
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(16.0));
    doc.titre(&reference)
        .auteur(&fiche.school.name)
        .sujet(format!(
            "{}, {}",
            fiche.employee.display_name, fiche.run.period_label
        ))
        .cree_le(emise_le)
        .propriete("Empreinte", empreinte);
    doc.pied(format!("{reference} · empreinte {}", empreinte.get(..16)?));
    doc.rappel(&fiche.school.name, &reference);

    entete(&mut doc, &fiche);
    identite(&mut doc, &fiche);
    rubriques(&mut doc, &fiche, &montant);
    net(&mut doc, &fiche, &montant);
    contributions(&mut doc, &fiche, &montant);
    mentions(&mut doc, &fiche);
    Some(doc.terminer())
}

fn entete(doc: &mut Document, fiche: &Fiche) {
    let ecole = &fiche.school;
    let mut gauche = Bloc::nouveau(3.0).ligne(&ecole.name, Style::sous_titre());
    let adresse = [ecole.address.as_deref(), ecole.commune.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
    let contact = [ecole.phone.as_deref(), ecole.email.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let agrement = ecole
        .approval_number
        .as_ref()
        .map(|numero| format!("Agrément {numero}"));
    for ligne in [
        ecole.legal_name.clone(),
        Some(adresse),
        Some(contact),
        agrement,
    ]
    .into_iter()
    .flatten()
    .filter(|ligne| !ligne.is_empty() && *ligne != ecole.name)
    {
        gauche = gauche.ligne(ligne, Style::corps().taille(8.5));
    }
    let droite = Bloc::nouveau(2.0)
        .ligne("FICHE DE PAIE", Style::titre().droite())
        .ligne(&fiche.number, Style::corps().droite())
        .ligne(&fiche.run.period_label, Style::corps().gras().droite());
    doc.colonnes(8.0, &[gauche, droite]);
    doc.espace(5.0);
    doc.filet(0.6);
    doc.espace(5.0);
}

fn identite(doc: &mut Document, fiche: &Fiche) {
    let contrat = match fiche.contract.end_date {
        Some(fin) => format!(
            "{}, du {} au {}",
            fiche.contract.r#type,
            date_lisible(fiche.contract.start_date),
            date_lisible(fin)
        ),
        None => format!(
            "{}, depuis le {}",
            fiche.contract.r#type,
            date_lisible(fiche.contract.start_date)
        ),
    };
    let periode = format!(
        "du {} au {}",
        date_lisible(fiche.run.period_start),
        date_lisible(fiche.run.period_end)
    );
    let jours = match (fiche.days_covered, fiche.days_in_period) {
        (Some(couverts), Some(total)) => format!("{couverts} sur {total}"),
        _ => "Non renseigné".into(),
    };
    let embauche = date_lisible(fiche.employee.hire_date);
    doc.champs(
        2,
        &[
            ("Employé", &fiche.employee.display_name),
            ("Matricule", &fiche.employee.employee_number),
            ("Fonction", &fiche.employee.function_title),
            ("Embauche", &embauche),
            ("Contrat", &contrat),
            ("Période", &periode),
            ("Jours sous contrat", &jours),
            ("Devise", fiche.currency.code()),
        ],
        &Style::corps(),
    );
    doc.espace(5.0);
}

fn rubriques(doc: &mut Document, fiche: &Fiche, montant: &impl Fn(i64) -> String) {
    let mut tableau = Tableau::nouveau(vec![
        Colonne::part("Rubrique", 1.0),
        Colonne::fixe("Base", 32.0).a_droite(),
        Colonne::fixe("Taux", 18.0).a_droite(),
        Colonne::fixe("À payer", 32.0).a_droite(),
        Colonne::fixe("À déduire", 32.0).a_droite(),
    ])
    .taille(9.0)
    .air(1.4, 1.3);
    for ligne in &fiche.lines {
        let gain = matches!(ligne.kind.as_str(), "base" | "earning");
        if !gain && !matches!(ligne.kind.as_str(), "deduction" | "advance") {
            continue;
        }
        let valeur = montant(ligne.amount_minor);
        let (a_payer, a_deduire) = if gain {
            (valeur, String::new())
        } else {
            (String::new(), valeur)
        };
        tableau.ligne([
            ligne.intitule(),
            ligne.base_amount_minor.map_or_else(String::new, montant),
            ligne.taux(),
            a_payer,
            a_deduire,
        ]);
    }
    let totaux = &fiche.totals;
    if totaux.already_settled_minor > 0 {
        let origine = fiche
            .run
            .corrects_period_label
            .as_deref()
            .unwrap_or("l'origine");
        tableau.ligne([
            format!(
                "Déjà réglé pour la même période\nCycle de {}",
                origine.to_lowercase()
            ),
            String::new(),
            String::new(),
            String::new(),
            montant(totaux.already_settled_minor),
        ]);
    }
    tableau.total([
        Cellule::from("Brut et total des déductions").sur(3),
        Cellule::from(montant(totaux.gross_minor)),
        Cellule::from(montant(
            totaux.deductions_minor + totaux.advances_minor + totaux.already_settled_minor,
        )),
    ]);
    doc.tableau(&tableau);
    doc.espace(5.0);
}

fn net(doc: &mut Document, fiche: &Fiche, montant: &impl Fn(i64) -> String) {
    doc.reserver(24.0);
    let (x, y, largeur) = (doc.gauche(), doc.position(), doc.largeur());
    let hauteur = 13.0;
    doc.rectangle(
        x,
        y,
        largeur,
        hauteur,
        Cadre {
            trait_pt: Some(0.8),
            fond: Some(0.94),
        },
    );
    doc.texte_dans(
        x + 4.0,
        y + 4.0,
        largeur / 2.0,
        "Net à payer",
        &Style::sous_titre(),
    );
    doc.texte_dans(
        x + largeur / 2.0,
        y + 3.2,
        largeur / 2.0 - 4.0,
        &montant(fiche.totals.net_minor),
        &Style::titre().droite(),
    );
    doc.espace(hauteur + 2.0);
    if let Some(taux) = fiche
        .exchange_rate
        .as_ref()
        .filter(|_| fiche.currency != fiche.base_currency)
    {
        doc.paragraphe(
            &format!(
                "Équivalent : {} au taux de 1 {} pour {} {}, validé avec effet au {}.",
                montant_lisible(fiche.totals.base_net_minor, fiche.base_currency),
                taux.from_currency,
                taux.rate.replace('.', ","),
                taux.to_currency,
                date_lisible(taux.effective_at.date_naive()),
            ),
            &Style::corps().droite().taille(8.5),
        );
    }
    if fiche.totals.overpaid_minor > 0 {
        doc.paragraphe(
            &format!(
                "Trop-perçu constaté : {}, à retenir sur les prochaines paies.",
                montant(fiche.totals.overpaid_minor)
            ),
            &Style::corps().gras(),
        );
    }
    doc.paragraphe(
        &format!(
            "Versé le {} par {}, référence {}.",
            date_lisible(fiche.payment.date),
            fiche.payment.method.to_lowercase(),
            fiche.payment.reference
        ),
        &Style::corps(),
    );
    doc.espace(5.0);
}

fn contributions(doc: &mut Document, fiche: &Fiche, montant: &impl Fn(i64) -> String) {
    let patronales: Vec<&Ligne> = fiche
        .lines
        .iter()
        .filter(|ligne| ligne.kind == "employer_contribution")
        .collect();
    if patronales.is_empty() {
        return;
    }
    let mut tableau = Tableau::nouveau(vec![
        Colonne::part("Contributions de l'employeur, pour information", 1.0),
        Colonne::fixe("Base", 32.0).a_droite(),
        Colonne::fixe("Taux", 18.0).a_droite(),
        Colonne::fixe("Montant", 32.0).a_droite(),
    ])
    .taille(8.5);
    for ligne in patronales {
        tableau.ligne([
            ligne.intitule(),
            ligne.base_amount_minor.map_or_else(String::new, montant),
            ligne.taux(),
            montant(ligne.amount_minor),
        ]);
    }
    doc.tableau(&tableau);
    doc.espace(5.0);
}

fn mentions(doc: &mut Document, fiche: &Fiche) {
    let mut mentions = Vec::new();
    if let Some(motif) = &fiche.run.correction_reason {
        mentions.push(format!("Fiche corrective. Motif : {motif}"));
    }
    if !fiche.lines.iter().any(|ligne| ligne.kind == "deduction") {
        mentions.push("Aucune retenue n'est appliquée sur cette fiche.".into());
    }
    if let (Some(nom), Some(date)) = (&fiche.run.approved_by, fiche.run.approved_at) {
        mentions.push(format!(
            "Paie approuvée par {nom} le {}.",
            date_lisible(date.date_naive())
        ));
    }
    mentions.push(
        "Montants établis d'après le contrat et les rubriques saisies par l'établissement.".into(),
    );
    doc.reserver(20.0);
    doc.paragraphe(&mentions.join("\n"), &Style::mention());
}
