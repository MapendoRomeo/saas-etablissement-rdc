//! Facture imprimable (A4). Reprend la facture enregistrée, sans recalcul.

use axum::extract::{Path, State};
use axum::http::header;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use edition::{Bloc, Cellule, Colonne, Document, Format, Image, Marges, Style, Tableau};
use kernel::Devise;
use serde::Deserialize;
use serde_json::json;
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::avoirs::{self, Avoir};
use crate::commun::aujourdhui;
use crate::{factures, reglages};

/// « 1 234,50 USD », « 125 000 CDF », espaces insécables.
pub fn montant(mineur: i64, devise: Devise) -> String {
    let unite = 10_u64.pow(devise.exposant());
    let absolu = mineur.unsigned_abs();
    let chiffres = (absolu / unite).to_string();
    let mut texte = String::from(if mineur < 0 { "−" } else { "" });
    for (rang, chiffre) in chiffres.chars().enumerate() {
        if rang > 0 && (chiffres.len() - rang).is_multiple_of(3) {
            texte.push('\u{202f}');
        }
        texte.push(chiffre);
    }
    if devise == Devise::Usd {
        texte.push_str(&format!(",{:02}", absolu % unite));
    }
    format!("{texte}\u{a0}{devise}")
}

pub fn date(jour: NaiveDate) -> String {
    jour.format("%d/%m/%Y").to_string()
}

#[derive(Debug, Default, sqlx::FromRow)]
pub struct Ecole {
    pub nom: String,
    agrement: Option<String>,
    adresse: Option<String>,
    contact: Option<String>,
    /// Fichier du logo actuel : une facture suit l'identité du jour.
    logo: Option<Vec<u8>>,
}

impl Ecole {
    /// Logo s'il existe, école à gauche, `droite` à droite.
    pub fn en_tete(&self, doc: &mut Document, droite: Bloc) {
        let logo = self.logo.as_deref().and_then(|logo| Image::lire(logo).ok());
        let logo = logo.map(|logo| doc.ajouter_image(logo));
        doc.colonnes_avec_logo(logo, 36.0, 8.0, vec![self.identite(), droite]);
    }

    /// Colonne de gauche de l'en-tête.
    fn identite(&self) -> Bloc {
        let mut identite = Bloc::nouveau(3.0).ligne(&self.nom, Style::sous_titre());
        if let Some(adresse) = &self.adresse {
            identite = identite.ligne(adresse, Style::corps());
        }
        if let Some(contact) = &self.contact {
            identite = identite.ligne(contact, Style::corps());
        }
        if let Some(agrement) = &self.agrement {
            identite = identite.ligne(format!("Agrément {agrement}"), Style::mention());
        }
        identite
    }
}

pub async fn ecole(op: &mut Operation<'_>) -> Result<Ecole, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    // Avant la saisie de l'identité de l'école, le nom de l'établissement suffit.
    Ok(sqlx::query_as(
        "SELECT coalesce(s.legal_name, s.name, t.name) AS nom,
                nullif(btrim(s.approval_number), '') AS agrement,
                nullif(concat_ws(' · ', nullif(btrim(s.address), ''), nullif(btrim(s.commune), ''),
                                 nullif(btrim(s.education_province), '')), '') AS adresse,
                nullif(concat_ws(' · ', nullif(btrim(s.phone), ''), nullif(btrim(s.email), '')), '')
                    AS contact,
                l.content AS logo
         FROM tenant_courant() t LEFT JOIN schools s ON s.tenant_id = t.id AND t.id = $1
         LEFT JOIN school_images l ON l.tenant_id = s.tenant_id AND l.id = s.logo_image_id",
    )
    .bind(tenant_id)
    .fetch_one(&mut **op)
    .await?)
}

/// Forme publique de la facture (voir `factures::detail`), relue telle quelle.
#[derive(Debug, Deserialize)]
struct Vue {
    number: Option<String>,
    student: Personne,
    class: Classe,
    year: Annee,
    issue_date: Option<NaiveDate>,
    due_date: Option<NaiveDate>,
    created_at: DateTime<Utc>,
    currency: Devise,
    subtotal_minor: i64,
    discount_minor: i64,
    total_minor: i64,
    paid_minor: i64,
    credited_minor: i64,
    balance_minor: i64,
    status: String,
    void_reason: Option<String>,
    lines: Vec<Ligne>,
    installments: Vec<Echeance>,
    payment_plan: Option<Accord>,
}

/// Textes de l'école, figés à l'émission. Une facture d'avant cette règle n'en a
/// pas : elle reste telle qu'elle a été remise.
#[derive(Debug, Default, Deserialize)]
struct Mentions {
    motto: Option<String>,
    payment_terms: Option<String>,
    bank_details: Option<String>,
    footer: Option<String>,
}

/// Dates accordées à la famille, à la place de celles des frais.
#[derive(Debug, Deserialize)]
struct Accord {
    amount_minor: i64,
}

#[derive(Debug, Deserialize)]
struct Personne {
    matricule: String,
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct Classe {
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct Annee {
    name: String,
}

#[derive(Debug, Deserialize)]
struct Ligne {
    description: String,
    unit_amount_minor: i64,
    quantity: i64,
    discount_minor: i64,
    total_minor: i64,
}

#[derive(Debug, Deserialize)]
struct Echeance {
    label: String,
    due_date: NaiveDate,
    amount_minor: i64,
}

fn composer(
    ecole: &Ecole,
    facture: &Vue,
    mentions: &Mentions,
    avoirs: &[Avoir],
    jour: NaiveDate,
) -> Vec<u8> {
    let numero = facture.number.as_deref().unwrap_or("brouillon");
    let intitule = format!("Facture {numero}");
    let devise = facture.currency;
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(16.0));
    doc.titre(intitule.clone())
        .auteur(ecole.nom.clone())
        .cree_le(facture.created_at);
    doc.pied(intitule.clone());
    doc.rappel(ecole.nom.clone(), intitule);
    match facture.status.as_str() {
        "void" => {
            doc.filigrane("ANNULÉE");
        }
        "draft" => {
            doc.filigrane("BROUILLON");
        }
        _ => {}
    }

    let mut entete = Bloc::nouveau(2.0)
        .ligne("FACTURE", Style::titre().droite())
        .ligne(numero, Style::sous_titre().droite());
    if let Some(emission) = facture.issue_date {
        entete = entete.ligne(
            format!("Émise le {}", date(emission)),
            Style::corps().droite(),
        );
    }
    ecole.en_tete(&mut doc, entete);
    if let Some(devise) = &mentions.motto {
        doc.espace(1.5);
        doc.paragraphe(devise, &Style::mention().italique());
    }
    doc.espace(5.0);
    doc.filet(0.6);
    doc.espace(4.0);

    // L'accord remplace la date des frais, même une fois soldé ou effacé par un avoir.
    let echeance = match facture.payment_plan {
        Some(_) => facture
            .installments
            .last()
            .map(|derniere| derniere.due_date),
        None => facture.due_date,
    };
    let echeance = echeance.map(date).unwrap_or_default();
    let mut champs = vec![
        ("Élève", facture.student.display_name.as_str()),
        ("Classe", facture.class.display_name.as_str()),
        ("Matricule", facture.student.matricule.as_str()),
        ("Année scolaire", facture.year.name.as_str()),
    ];
    if facture.total_minor > 0 && !echeance.is_empty() {
        champs.push(("À régler au plus tard le", echeance.as_str()));
    }
    doc.champs(2, &champs, &Style::corps());
    doc.espace(6.0);

    let remise = facture.discount_minor > 0;
    let mut colonnes = vec![Colonne::part("Désignation", 1.0)];
    if remise {
        colonnes.push(Colonne::fixe("Montant", 34.0).a_droite());
        colonnes.push(Colonne::fixe("Remise", 34.0).a_droite());
    }
    colonnes.push(Colonne::fixe(if remise { "Net" } else { "Montant" }, 38.0).a_droite());
    let mut lignes = Tableau::nouveau(colonnes);
    for ligne in &facture.lines {
        let mut cellules = vec![Cellule::from(ligne.description.as_str())];
        if remise {
            let brut = ligne.unit_amount_minor * ligne.quantity;
            cellules.push(montant(brut, devise).into());
            cellules.push(if ligne.discount_minor > 0 {
                montant(-ligne.discount_minor, devise).into()
            } else {
                "".into()
            });
        }
        cellules.push(montant(ligne.total_minor, devise).into());
        lignes.ligne(cellules);
    }
    let mut total = vec![Cellule::from("Total à payer")];
    if remise {
        total.push(montant(facture.subtotal_minor, devise).into());
        total.push(montant(-facture.discount_minor, devise).into());
    }
    total.push(montant(facture.total_minor, devise).into());
    lignes.total(total);
    doc.tableau(&lignes);

    if !facture.installments.is_empty() {
        doc.espace(8.0);
        doc.reserver(25.0);
        let intitule = match &facture.payment_plan {
            // Ce qui était réglé avant l'accord n'est pas dans la liste.
            Some(accord) => format!(
                "Échéancier accordé pour {}",
                montant(accord.amount_minor, devise)
            ),
            None => "Échéancier".to_string(),
        };
        doc.paragraphe(&intitule, &Style::sous_titre());
        doc.espace(1.5);
        let mut echeances = Tableau::nouveau(vec![
            Colonne::fixe("Au plus tard le", 32.0),
            Colonne::part("Échéance", 1.0),
            Colonne::fixe("Montant", 38.0).a_droite(),
        ]);
        for echeance in &facture.installments {
            echeances.ligne([
                date(echeance.due_date),
                echeance.label.clone(),
                montant(echeance.amount_minor, devise),
            ]);
        }
        doc.tableau(&echeances);
    }

    if !avoirs.is_empty() {
        doc.espace(8.0);
        doc.reserver(25.0);
        doc.paragraphe("Avoirs", &Style::sous_titre());
        doc.espace(1.5);
        let mut liste = Tableau::nouveau(vec![
            Colonne::fixe("Émis le", 32.0),
            Colonne::fixe("Numéro", 36.0),
            Colonne::part("Motif", 1.0),
            Colonne::fixe("Montant", 38.0).a_droite(),
        ]);
        for avoir in avoirs {
            liste.ligne([
                date(avoir.emis_le),
                avoir.number.clone(),
                avoir.reason.clone(),
                montant(-avoir.amount_minor, devise),
            ]);
        }
        doc.tableau(&liste);
    }

    doc.espace(6.0);
    if facture.status == "void" {
        let motif = facture.void_reason.as_deref().unwrap_or_default();
        doc.paragraphe(
            &format!("Facture annulée. Motif : {motif}"),
            &Style::corps().gras(),
        );
    } else if facture.paid_minor > 0 || facture.credited_minor > 0 {
        let mut situation = Vec::new();
        if facture.credited_minor > 0 {
            situation.push(format!(
                "{} déduits par avoir",
                montant(facture.credited_minor, devise)
            ));
        }
        if facture.paid_minor > 0 {
            situation.push(format!(
                "{} déjà réglés",
                montant(facture.paid_minor, devise)
            ));
        }
        situation.push(format!(
            "{} restant à payer",
            montant(facture.balance_minor, devise)
        ));
        doc.paragraphe(
            &format!("Situation au {} : {}.", date(jour), situation.join(", ")),
            &Style::corps(),
        );
    } else if facture.total_minor == 0 && facture.status == "paid" {
        doc.paragraphe(
            "Exonération totale : aucune somme n'est due.",
            &Style::corps(),
        );
    }
    for (titre, texte) in [
        ("Conditions de paiement", &mentions.payment_terms),
        ("Coordonnées bancaires", &mentions.bank_details),
    ] {
        if let Some(texte) = texte {
            doc.espace(6.0);
            doc.reserver(18.0);
            doc.paragraphe(titre, &Style::corps().gras());
            doc.espace(1.0);
            doc.paragraphe(texte, &Style::corps());
        }
    }
    if let Some(bas) = &mentions.footer {
        doc.espace(8.0);
        doc.paragraphe(bas, &Style::mention().centre());
    }
    doc.terminer()
}

/// Mentions figées à l'émission ; un brouillon montre celles du jour, qu'il
/// recevra.
async fn mentions(
    op: &mut Operation<'_>,
    id: Uuid,
    brouillon: bool,
) -> Result<Mentions, ErreurApi> {
    let valeur = if brouillon {
        Some(reglages::mentions(op).await?)
    } else {
        let tenant_id = op.acteur.tenant_id();
        sqlx::query_scalar("SELECT mentions FROM invoices WHERE tenant_id = $1 AND id = $2")
            .bind(tenant_id)
            .bind(id)
            .fetch_one(&mut **op)
            .await?
    };
    valeur
        .map(|valeur| serde_json::from_value(valeur).map_err(|err| ErreurApi::interne(&err)))
        .transpose()
        .map(Option::unwrap_or_default)
}

pub async fn telecharger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let perimetre = op.perimetre("invoice.read").await?;
    let jour = aujourdhui(&mut op).await?;
    let corps = factures::detail(&mut op, id, &perimetre, jour).await?;
    let avoirs = avoirs::de_la_facture(&mut op, id).await?;
    let ecole = ecole(&mut op).await?;
    let mentions = mentions(&mut op, id, corps["status"] == "draft").await?;
    op.auditer(
        "invoice.downloaded",
        "invoice",
        Some(id),
        None,
        Some(&json!({ "number": corps["number"] })),
    )
    .await?;
    op.valider().await?;
    let facture: Vue = serde_json::from_value(corps).map_err(|err| ErreurApi::interne(&err))?;
    let nom = facture.number.as_deref().unwrap_or("brouillon");
    let entetes = [
        (header::CONTENT_TYPE, "application/pdf".to_string()),
        (
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"facture-{nom}.pdf\""),
        ),
    ];
    let octets = composer(&ecole, &facture, &mentions, &avoirs, jour);
    Ok((entetes, octets).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_montants_suivent_l_usage_francais() {
        assert_eq!(montant(123_450, Devise::Usd), "1\u{202f}234,50\u{a0}USD");
        assert_eq!(montant(5, Devise::Usd), "0,05\u{a0}USD");
        assert_eq!(
            montant(1_250_000, Devise::Cdf),
            "1\u{202f}250\u{202f}000\u{a0}CDF"
        );
        assert_eq!(montant(-4_100, Devise::Usd), "−41,00\u{a0}USD");
    }
}
