//! Factures et reçus de l'abonnement en PDF (FR-SBS-003, UX-TNT-10), pour l'école et
//! pour la plateforme. Ils reprennent la pièce enregistrée, sans recalcul ; seule
//! l'identité de l'éditeur est celle du jour (`saas_settings`).

use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use edition::{Bloc, Cellule, Colonne, Document, Format, Marges, Style, Tableau};
use kernel::Devise;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Resultat};
use uuid::Uuid;

use crate::acces::{Cible, OperationPlateforme, traduire};
use crate::factures::LECTURE;

/// Pièce demandée, telle que `saas_imprimer` la nomme.
#[derive(Clone, Copy)]
enum Genre {
    Facture,
    Recu,
}

impl Genre {
    const fn code(self) -> &'static str {
        match self {
            Self::Facture => "invoice",
            Self::Recu => "receipt",
        }
    }
}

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

/// Ce que rend `saas_piece_a_imprimer`.
#[derive(Debug, Deserialize)]
struct Piece {
    invoice: Facture,
    created_at: DateTime<Utc>,
    payment: Option<Reglement>,
    publisher: Editeur,
}

/// Qui émet les factures et les reçus.
#[derive(Debug, Deserialize)]
pub struct Editeur {
    publisher_name: String,
    publisher_details: Option<String>,
    support_email: Option<String>,
}

impl Editeur {
    pub fn nom(&self) -> &str {
        &self.publisher_name
    }

    /// Colonne de gauche de l'en-tête.
    pub fn identite(&self) -> Bloc {
        let mut bloc = Bloc::nouveau(3.0).ligne(&self.publisher_name, Style::sous_titre());
        let mentions = self.publisher_details.as_deref().unwrap_or_default();
        for ligne in mentions.lines().filter(|ligne| !ligne.trim().is_empty()) {
            bloc = bloc.ligne(ligne.trim(), Style::corps());
        }
        if let Some(adresse) = &self.support_email {
            bloc = bloc.ligne(adresse, Style::corps());
        }
        bloc
    }
}

#[derive(Debug, Deserialize)]
struct Client {
    name: String,
}

#[derive(Debug, Deserialize)]
struct Facture {
    id: Uuid,
    number: String,
    tenant: Client,
    description: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    issue_date: NaiveDate,
    due_date: NaiveDate,
    currency: Devise,
    amount_minor: i64,
    credited_minor: i64,
    balance_minor: i64,
    status: String,
    payments: Vec<Reglement>,
    credit_notes: Vec<Avoir>,
}

#[derive(Debug, Deserialize)]
struct Reglement {
    receipt_number: String,
    amount_minor: i64,
    currency: Devise,
    /// Part de la facture réglée, dans la devise de celle-ci.
    invoice_amount_minor: i64,
    exchange_rate: Option<Decimal>,
    method: String,
    reference: Option<String>,
    paid_on: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Avoir {
    number: String,
    amount_minor: i64,
    reason: String,
    created_at: DateTime<Utc>,
}

impl Avoir {
    /// Jour à Kinshasa, celui du rapport mensuel (`saas_resultat`).
    fn jour(&self) -> NaiveDate {
        (self.created_at + Duration::hours(1)).date_naive()
    }
}

impl Reglement {
    fn mode(&self) -> String {
        let mode = match self.method.as_str() {
            "transfer" => "Virement",
            "mobile_money" => "Mobile money",
            "card" => "Carte",
            "cash" => "Espèces",
            _ => "Autre",
        };
        match &self.reference {
            Some(reference) => format!("{mode}, {reference}"),
            None => mode.to_string(),
        }
    }
}

/// « 1 USD = 2 850 CDF ».
fn taux(valeur: Decimal) -> String {
    let texte = valeur.normalize().to_string();
    let (entiers, decimales) = texte.split_once('.').unwrap_or((&texte, ""));
    let mut nombre = String::new();
    for (rang, chiffre) in entiers.chars().enumerate() {
        if rang > 0 && (entiers.len() - rang).is_multiple_of(3) {
            nombre.push('\u{202f}');
        }
        nombre.push(chiffre);
    }
    if !decimales.is_empty() {
        nombre.push(',');
        nombre.push_str(decimales);
    }
    format!("1\u{a0}USD = {nombre}\u{a0}CDF")
}

/// En-tête commun : l'éditeur à gauche, la pièce à droite.
fn entete(doc: &mut Document, piece: &Piece, titre: &str, numero: &str, jour: String) {
    let intitule = format!("{titre} {numero}");
    let editeur = &piece.publisher;
    doc.titre(intitule.clone())
        .auteur(editeur.nom().to_string())
        .cree_le(piece.created_at);
    doc.pied(intitule.clone());
    doc.rappel(editeur.nom().to_string(), intitule);
    let droite = Bloc::nouveau(2.0)
        .ligne(titre.to_uppercase(), Style::titre().droite())
        .ligne(numero, Style::sous_titre().droite())
        .ligne(jour, Style::corps().droite());
    doc.colonnes(8.0, &[editeur.identite(), droite]);
    doc.espace(5.0);
    doc.filet(0.6);
    doc.espace(4.0);
}

fn composer_facture(piece: &Piece) -> Vec<u8> {
    let facture = &piece.invoice;
    let devise = facture.currency;
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(16.0));
    let emise = format!("Émise le {}", date(facture.issue_date));
    entete(&mut doc, piece, "Facture", &facture.number, emise);
    if facture.status == "void" {
        doc.filigrane("ANNULÉE");
    }
    let periode = format!(
        "du {} au {}",
        date(facture.period_start),
        date(facture.period_end)
    );
    let echeance = date(facture.due_date);
    let mut champs = vec![
        ("Établissement", facture.tenant.name.as_str()),
        ("Période", periode.as_str()),
    ];
    if facture.status != "void" {
        champs.push(("À régler au plus tard le", echeance.as_str()));
    }
    doc.champs(2, &champs, &Style::corps());
    doc.espace(6.0);

    let mut lignes = Tableau::nouveau(vec![
        Colonne::part("Désignation", 1.0),
        Colonne::fixe("Montant", 40.0).a_droite(),
    ]);
    lignes.ligne([
        facture.description.clone(),
        montant(facture.amount_minor, devise),
    ]);
    for avoir in &facture.credit_notes {
        lignes.ligne([
            format!(
                "Avoir {} du {} : {}",
                avoir.number,
                date(avoir.jour()),
                avoir.reason
            ),
            montant(-avoir.amount_minor, devise),
        ]);
    }
    lignes.total([
        "Total à payer".to_string(),
        montant(facture.amount_minor - facture.credited_minor, devise),
    ]);
    doc.tableau(&lignes);

    if !facture.payments.is_empty() {
        doc.espace(8.0);
        doc.reserver(25.0);
        doc.paragraphe("Règlements reçus", &Style::sous_titre());
        doc.espace(1.5);
        let mut recus = Tableau::nouveau(vec![
            Colonne::fixe("Le", 24.0),
            Colonne::fixe("Reçu", 32.0),
            Colonne::part("Mode", 1.0),
            Colonne::fixe("Montant reçu", 36.0).a_droite(),
            Colonne::fixe("Déduit", 32.0).a_droite(),
        ]);
        for reglement in &facture.payments {
            recus.ligne([
                Cellule::from(date(reglement.paid_on)),
                reglement.receipt_number.clone().into(),
                reglement.mode().into(),
                montant(reglement.amount_minor, reglement.currency).into(),
                montant(reglement.invoice_amount_minor, devise).into(),
            ]);
        }
        doc.tableau(&recus);
    }

    doc.espace(6.0);
    let situation = match (facture.status.as_str(), facture.balance_minor) {
        ("void", _) => "Facture annulée par avoir : aucune somme n'est due.".to_string(),
        (_, 0) => "Facture réglée.".to_string(),
        (_, solde) if solde < 0 => {
            format!("Trop-perçu à restituer : {}.", montant(-solde, devise))
        }
        (_, solde) => format!("Reste à régler : {}.", montant(solde, devise)),
    };
    doc.paragraphe(&situation, &Style::corps().gras());
    if facture.balance_minor > 0 && devise == Devise::Usd {
        doc.espace(1.5);
        doc.paragraphe(
            "Réglable en dollars, ou en francs congolais au taux de la plateforme le jour du \
             règlement.",
            &Style::corps(),
        );
    }
    doc.terminer()
}

fn composer_recu(piece: &Piece, reglement: &Reglement) -> Vec<u8> {
    let facture = &piece.invoice;
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(16.0));
    let recu = format!("Reçu le {}", date(reglement.paid_on));
    entete(&mut doc, piece, "Reçu", &reglement.receipt_number, recu);
    doc.paragraphe(
        &montant(reglement.amount_minor, reglement.currency),
        &Style::titre(),
    );
    doc.espace(4.0);
    let mode = reglement.mode();
    doc.champs(
        2,
        &[
            ("Reçu de", facture.tenant.name.as_str()),
            ("Mode de règlement", mode.as_str()),
            ("Pour la facture", facture.number.as_str()),
            ("Objet", facture.description.as_str()),
        ],
        &Style::corps(),
    );
    if let Some(valeur) = reglement.exchange_rate {
        doc.espace(4.0);
        doc.paragraphe(
            &format!(
                "Soit {} déduits de la facture, au taux de {}.",
                montant(reglement.invoice_amount_minor, facture.currency),
                taux(valeur)
            ),
            &Style::corps(),
        );
    }
    doc.terminer()
}

/// La facture concernée, le numéro de la pièce remise et son PDF.
fn composer(genre: Genre, corps: Value) -> Result<(Uuid, String, Vec<u8>), ErreurApi> {
    let piece: Piece =
        serde_json::from_value(corps).map_err(|erreur| ErreurApi::interne(&erreur))?;
    let (numero, pdf) = match (genre, &piece.payment) {
        (Genre::Facture, _) => (piece.invoice.number.clone(), composer_facture(&piece)),
        (Genre::Recu, Some(reglement)) => (
            reglement.receipt_number.clone(),
            composer_recu(&piece, reglement),
        ),
        (Genre::Recu, None) => return Err(ErreurApi::introuvable("Ce reçu est introuvable.")),
    };
    Ok((piece.invoice.id, numero, pdf))
}

fn remettre(genre: Genre, numero: &str, pdf: Vec<u8>) -> Response {
    let nom = match genre {
        Genre::Facture => "facture",
        Genre::Recu => "recu",
    };
    let entetes = [
        (header::CONTENT_TYPE, "application/pdf".to_string()),
        (
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"{nom}-{numero}.pdf\""),
        ),
    ];
    (entetes, pdf).into_response()
}

async fn pour_la_plateforme(acteur: Acteur, etat: &AppState, genre: Genre, id: Uuid) -> Resultat {
    let cible = match genre {
        Genre::Facture => Cible::Facture(id),
        Genre::Recu => Cible::Reglement(id),
    };
    let mut op = OperationPlateforme::ouvrir_pour(etat, &acteur, LECTURE, cible).await?;
    let corps = op
        .appeler(
            sqlx::query_scalar("SELECT saas_imprimer($1, $2, $3)")
                .bind(acteur.user_id())
                .bind(genre.code())
                .bind(id),
        )
        .await?;
    let (facture, numero, pdf) = composer(genre, corps)?;
    op.auditer(
        "saas_invoice.downloaded",
        "saas_invoice",
        Some(facture),
        None,
        Some(&json!({ "number": numero })),
    )
    .await?;
    op.valider().await?;
    Ok(remettre(genre, &numero, pdf))
}

async fn pour_l_ecole(acteur: Acteur, etat: &AppState, genre: Genre, id: Uuid) -> Resultat {
    let mut op = acteur.ouvrir(etat, crate::etablissement::LECTURE).await?;
    let corps: Value = sqlx::query_scalar("SELECT saas_imprimer_etablissement($1, $2)")
        .bind(genre.code())
        .bind(id)
        .fetch_one(&mut *op)
        .await
        .map_err(traduire)?;
    let (facture, numero, pdf) = composer(genre, corps)?;
    // Sous son propre nom : le journal de la plateforme lit les actions `saas_invoice.*`, et
    // ce qu'une école fait chez elle n'y entre pas.
    op.auditer(
        "subscription_invoice.downloaded",
        "saas_invoice",
        Some(facture),
        None,
        Some(&json!({ "number": numero })),
    )
    .await?;
    op.valider().await?;
    Ok(remettre(genre, &numero, pdf))
}

/// Facture d'une école, pour la plateforme.
pub async fn facture(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    pour_la_plateforme(acteur, &etat, Genre::Facture, id).await
}

/// Reçu d'un règlement, pour la plateforme.
pub async fn recu(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    pour_la_plateforme(acteur, &etat, Genre::Recu, id).await
}

/// Sa propre facture d'abonnement, pour l'école.
pub async fn facture_ecole(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    pour_l_ecole(acteur, &etat, Genre::Facture, id).await
}

/// Le reçu d'un de ses règlements, pour l'école.
pub async fn recu_ecole(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    pour_l_ecole(acteur, &etat, Genre::Recu, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_avoir_porte_la_date_de_kinshasa() {
        let avoir: Avoir = serde_json::from_value(json!({
            "number": "AS-2027-00001", "amount_minor": 100, "reason": "Geste commercial",
            "created_at": "2026-12-31T23:30:00Z",
        }))
        .expect("avoir");
        assert_eq!(date(avoir.jour()), "01/01/2027");
    }

    #[test]
    fn les_montants_et_le_taux_suivent_l_usage_francais() {
        assert_eq!(montant(123_450, Devise::Usd), "1\u{202f}234,50\u{a0}USD");
        assert_eq!(montant(5, Devise::Usd), "0,05\u{a0}USD");
        assert_eq!(montant(285_000, Devise::Cdf), "285\u{202f}000\u{a0}CDF");
        assert_eq!(montant(-4_100, Devise::Usd), "−41,00\u{a0}USD");
        let lire = |texte: &str| taux(texte.parse().expect("taux"));
        assert_eq!(lire("2850.00000000"), "1\u{a0}USD = 2\u{202f}850\u{a0}CDF");
        assert_eq!(
            lire("2850.50000000"),
            "1\u{a0}USD = 2\u{202f}850,5\u{a0}CDF"
        );
    }
}
