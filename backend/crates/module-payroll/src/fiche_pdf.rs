//! Mise en page de la fiche de paie, à partir de l'instantané et de l'état de son
//! versement : les deux inchangés redonnent les mêmes octets.
//!
//! La fiche n'affirme aucune conformité légale (Q28) : elle dit d'où viennent
//! les rubriques et si aucune retenue n'a été appliquée.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use edition::{
    Bloc, Cadre, Cellule, Colonne, Document, Format, IdImage, Image, Marges, Style, Tableau,
};
use kernel::Devise;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::fiches::Reglement;
use crate::format::{date_lisible, decimal_lisible, montant_lisible, taux_lisible};

#[derive(Deserialize)]
struct Fiche {
    number: String,
    school: Ecole,
    run: Cycle,
    employee: Employe,
    /// Absent d'un versement exceptionnel.
    contract: Option<Contrat>,
    currency: Devise,
    base_currency: Devise,
    days_covered: Option<i32>,
    days_in_period: Option<i32>,
    lines: Vec<Ligne>,
    totals: Totaux,
    exchange_rate: Option<Taux>,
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
    /// Absente des fiches émises avant la reprise des absences et des heures.
    quantity: Option<Decimal>,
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

impl Ligne {
    /// « Absences non payées, 2 jours », « Heures supplémentaires, 6 × 5,00 USD ».
    fn intitule(&self, devise: Devise) -> String {
        let mut intitule = self.label.clone();
        if let Some(quantite) = self.quantity {
            let nombre = decimal_lisible(quantite);
            intitule += &match self.base_amount_minor {
                Some(prix) if self.kind != "absence" => {
                    format!(", {nombre} × {}", montant_lisible(prix, devise))
                }
                _ if quantite >= Decimal::TWO => format!(", {nombre} jours"),
                _ => format!(", {nombre} jour"),
            };
        }
        if let Some(note) = &self.note {
            intitule += &format!("\n{note}");
        }
        intitule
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
    reglement: &Reglement,
    empreinte: &str,
    emise_le: DateTime<Utc>,
    logo: Option<Image>,
) -> Option<Vec<u8>> {
    let fiche = Fiche::deserialize(instantane).ok()?;
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(16.0));
    doc.titre(format!("Fiche de paie {}", fiche.number))
        .auteur(&fiche.school.name)
        .sujet(format!(
            "{}, {}",
            fiche.employee.display_name, fiche.run.period_label
        ))
        .cree_le(emise_le)
        .propriete("Empreinte", empreinte);
    let logo = logo.map(|logo| doc.ajouter_image(logo));
    ecrire(&mut doc, &fiche, reglement, empreinte, logo)?;
    Some(doc.terminer())
}

/// Une fiche à imprimer avec les autres du même cycle.
pub(crate) struct Imprimee<'a> {
    pub instantane: &'a Value,
    pub reglement: &'a Reglement,
    pub empreinte: &'a str,
    /// Logo cité par la fiche, parmi ceux donnés à [`composer_tout`].
    pub logo: Option<Uuid>,
}

/// Toutes les fiches d'un cycle dans un seul fichier, chacune sur ses pages, avec son
/// numéro et son empreinte. `date` : l'émission, pour redonner les mêmes octets.
pub(crate) fn composer_tout(
    titre: &str,
    date: DateTime<Utc>,
    fiches: &[Imprimee<'_>],
    logos: Vec<(Uuid, Image)>,
) -> Option<Vec<u8>> {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(16.0));
    doc.titre(titre).cree_le(date);
    let logos: HashMap<Uuid, IdImage> = logos
        .into_iter()
        .map(|(id, logo)| (id, doc.ajouter_image(logo)))
        .collect();
    for imprimee in fiches {
        let fiche = Fiche::deserialize(imprimee.instantane).ok()?;
        let logo = imprimee.logo.and_then(|id| logos.get(&id).copied());
        doc.auteur(&fiche.school.name).nouvelle_section();
        ecrire(
            &mut doc,
            &fiche,
            imprimee.reglement,
            imprimee.empreinte,
            logo,
        )?;
    }
    Some(doc.terminer())
}

fn ecrire(
    doc: &mut Document,
    fiche: &Fiche,
    reglement: &Reglement,
    empreinte: &str,
    logo: Option<IdImage>,
) -> Option<()> {
    let montant = |valeur: i64| montant_lisible(valeur, fiche.currency);
    let reference = format!("Fiche de paie {}", fiche.number);
    doc.pied(format!("{reference} · empreinte {}", empreinte.get(..16)?));
    doc.rappel(&fiche.school.name, &reference);

    entete(doc, fiche, logo);
    if let Some(date) = reglement.annulee_le {
        doc.paragraphe(
            &format!(
                "FICHE ANNULÉE le {}. Cette paie ne compte plus.",
                date_lisible(date)
            ),
            &Style::sous_titre(),
        );
        doc.espace(4.0);
    }
    identite(doc, fiche);
    rubriques(doc, fiche, &montant);
    net(doc, fiche, reglement, &montant);
    contributions(doc, fiche, &montant);
    mentions(doc, fiche);
    Some(())
}

fn entete(doc: &mut Document, fiche: &Fiche, logo: Option<IdImage>) {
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
    doc.colonnes_avec_logo(logo, 36.0, 8.0, vec![gauche, droite]);
    doc.espace(5.0);
    doc.filet(0.6);
    doc.espace(5.0);
}

fn identite(doc: &mut Document, fiche: &Fiche) {
    let contrat = match &fiche.contract {
        Some(contrat) => match contrat.end_date {
            Some(fin) => format!(
                "{}, du {} au {}",
                contrat.r#type,
                date_lisible(contrat.start_date),
                date_lisible(fin)
            ),
            None => format!(
                "{}, depuis le {}",
                contrat.r#type,
                date_lisible(contrat.start_date)
            ),
        },
        None => "Aucun ce mois-là".into(),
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
    let mut champs: Vec<(&str, &str)> = vec![
        ("Employé", &fiche.employee.display_name),
        ("Matricule", &fiche.employee.employee_number),
        ("Fonction", &fiche.employee.function_title),
        ("Embauche", &embauche),
        ("Contrat", &contrat),
        ("Période", &periode),
    ];
    // Sans contrat, il n'y a pas de jours à compter.
    if fiche.contract.is_some() {
        champs.push(("Jours sous contrat", &jours));
    }
    champs.push(("Devise", fiche.currency.code()));
    doc.champs(2, &champs, &Style::corps());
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
        let (a_payer, a_deduire) = match ligne.kind.as_str() {
            "base" | "earning" => (montant(ligne.amount_minor), String::new()),
            // En moins dans la colonne dont la somme est le brut.
            "absence" => (montant(-ligne.amount_minor), String::new()),
            "deduction" | "advance" => (String::new(), montant(ligne.amount_minor)),
            _ => continue,
        };
        tableau.ligne([
            ligne.intitule(fiche.currency),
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

fn net(doc: &mut Document, fiche: &Fiche, reglement: &Reglement, montant: &impl Fn(i64) -> String) {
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
                taux_lisible(&taux.rate),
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
    let versement = match (reglement.versee_le, &reglement.mode, &reglement.reference) {
        (Some(date), Some(mode), Some(reference)) => format!(
            "Versé le {} par {}, référence {reference}.",
            date_lisible(date),
            mode.to_lowercase(),
        ),
        _ if reglement.annulee_le.is_some() => "Jamais versé.".into(),
        _ => "En attente de versement.".into(),
    };
    doc.paragraphe(&versement, &Style::corps());
    if let Some(remise) = somme_remise(fiche, reglement) {
        doc.paragraphe(&remise, &Style::corps().gras());
    }
    doc.espace(5.0);
}

/// Les deux montants et le taux, quand la devise remise n'est pas celle du contrat
/// (BR-PAY-08), puis ce que l'arrondi au billet a ajouté.
fn somme_remise(fiche: &Fiche, reglement: &Reglement) -> Option<String> {
    let devise: Devise = reglement.devise_remise.as_deref()?.parse().ok()?;
    let taux = Taux::deserialize(reglement.taux.as_ref()?).ok()?;
    let arrondi = match reglement.arrondi {
        Some(ecart) if ecart > 0 => format!(
            " Arrondi au billet supérieur : {} de plus.",
            montant_lisible(ecart, devise)
        ),
        _ => String::new(),
    };
    Some(format!(
        "Somme remise : {}, soit {} au taux de 1 {} pour {} {}, en vigueur le {}.{arrondi}",
        montant_lisible(reglement.montant_remis?, devise),
        montant_lisible(fiche.totals.net_minor, fiche.currency),
        taux.from_currency,
        taux_lisible(&taux.rate),
        taux.to_currency,
        date_lisible(taux.effective_at.date_naive()),
    ))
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
            ligne.intitule(fiche.currency),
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
        mentions.push(if fiche.lines.iter().any(|ligne| ligne.kind == "absence") {
            "Aucune autre retenue n'est appliquée sur cette fiche.".into()
        } else {
            "Aucune retenue n'est appliquée sur cette fiche.".into()
        });
    }
    if let (Some(nom), Some(date)) = (&fiche.run.approved_by, fiche.run.approved_at) {
        mentions.push(format!(
            "Paie approuvée par {nom} le {}.",
            date_lisible(date.date_naive())
        ));
    }
    mentions.push(
        if fiche.contract.is_some() {
            "Montants établis d'après le contrat et les rubriques saisies par l'établissement."
        } else {
            "Somme convenue hors contrat, saisie par l'établissement."
        }
        .into(),
    );
    doc.reserver(20.0);
    doc.paragraphe(&mentions.join("\n"), &Style::mention());
}
