//! Avoir imprimable (A4), remis à la famille. Reprend l'avoir enregistré : une
//! réimpression dit la même chose, même si la facture a bougé depuis.

use axum::extract::{Path, State};
use axum::http::header;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use edition::{Bloc, Cellule, Colonne, Document, Format, Marges, Style, Tableau};
use kernel::Devise;
use serde_json::json;
use socle::{Acteur, AppState, ErreurApi, Resultat};
use uuid::Uuid;

use crate::commun::{devise, nom_personne};
use crate::facture_pdf::{Ecole, date, ecole, montant};

#[derive(Debug, sqlx::FromRow)]
struct Piece {
    number: String,
    currency: String,
    amount_minor: i64,
    released_minor: i64,
    reason: String,
    issued_at: DateTime<Utc>,
    emis_le: NaiveDate,
    facture: String,
    facture_emise_le: NaiveDate,
    facture_total: i64,
    matricule: String,
    eleve: String,
    classe: String,
    annee: String,
}

/// Ce que l'avoir change pour la famille. `credits` : crédits laissés à l'élève,
/// dans la devise payée, la seule où ils seront dépensés ou rendus.
fn effets(deduit: i64, rendu: i64, credits: &[String], devise: Devise) -> Vec<String> {
    let mut effets = Vec::new();
    if deduit > 0 {
        effets.push(format!(
            "{} en moins à payer sur cette facture.",
            montant(deduit, devise)
        ));
    }
    if !credits.is_empty() {
        effets.push(format!(
            "{} déjà payés : l'élève garde un crédit de {}. Ce crédit règle d'autres frais ou se \
             rembourse à la caisse.",
            montant(rendu, devise),
            credits.join(" et ")
        ));
    }
    effets
}

fn composer(ecole: &Ecole, avoir: &Piece, credits: &[String], devise: Devise) -> Vec<u8> {
    let intitule = format!("Avoir {}", avoir.number);
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(16.0));
    doc.titre(intitule.clone())
        .auteur(ecole.nom.clone())
        .cree_le(avoir.issued_at);
    doc.pied(intitule.clone());
    doc.rappel(ecole.nom.clone(), intitule);

    let entete = Bloc::nouveau(2.0)
        .ligne("AVOIR", Style::titre().droite())
        .ligne(&avoir.number, Style::sous_titre().droite())
        .ligne(
            format!("Émis le {}", date(avoir.emis_le)),
            Style::corps().droite(),
        );
    ecole.en_tete(&mut doc, entete);
    doc.espace(5.0);
    doc.filet(0.6);
    doc.espace(4.0);

    let facture = format!("{} du {}", avoir.facture, date(avoir.facture_emise_le));
    let total = montant(avoir.facture_total, devise);
    doc.champs(
        2,
        &[
            ("Élève", avoir.eleve.as_str()),
            ("Classe", avoir.classe.as_str()),
            ("Matricule", avoir.matricule.as_str()),
            ("Année scolaire", avoir.annee.as_str()),
            ("Facture corrigée", facture.as_str()),
            ("Total de la facture", total.as_str()),
        ],
        &Style::corps(),
    );
    doc.espace(6.0);

    let mut lignes = Tableau::nouveau(vec![
        Colonne::part("Motif", 1.0),
        Colonne::fixe("Montant", 38.0).a_droite(),
    ]);
    lignes.ligne([
        Cellule::from(avoir.reason.as_str()),
        montant(avoir.amount_minor, devise).into(),
    ]);
    lignes.total([
        Cellule::from("Montant de l'avoir"),
        montant(avoir.amount_minor, devise).into(),
    ]);
    doc.tableau(&lignes);
    doc.espace(6.0);

    let (rendu, deduit) = (
        avoir.released_minor,
        avoir.amount_minor - avoir.released_minor,
    );
    for effet in effets(deduit, rendu, credits, devise) {
        doc.paragraphe(&effet, &Style::corps());
    }
    doc.terminer()
}

/// Même droit et même périmètre que la facture : une famille n'ouvre que les
/// avoirs de ses enfants.
pub async fn telecharger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.read").await?;
    let perimetre = op.perimetre("invoice.read").await?;
    let avoir: Piece = sqlx::query_as(concat!(
        "SELECT n.number, n.currency, n.amount_minor, n.released_minor, n.reason, n.issued_at,
                (n.issued_at AT TIME ZONE t.timezone)::date AS emis_le, i.number AS facture,
                i.issue_date AS facture_emise_le, i.total_minor AS facture_total, s.matricule, ",
        nom_personne!(),
        " AS eleve, c.display_name AS classe, y.name AS annee
         FROM credit_notes n
         CROSS JOIN tenant_courant() t
         JOIN invoices i ON i.tenant_id = n.tenant_id AND i.id = n.invoice_id
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         JOIN academic_years y ON y.tenant_id = i.tenant_id AND y.id = i.academic_year_id
         WHERE n.tenant_id = $1 AND n.id = $2
           AND ($3 OR e.class_id = ANY($4) OR i.student_id = ANY($5))"
    ))
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .bind(&perimetre.eleves)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Avoir introuvable."))?;
    let credits: Vec<(String, i64)> = sqlx::query_as(
        "SELECT currency, sum(amount_minor)::bigint FROM student_credits
         WHERE tenant_id = $1 AND source_credit_note_id = $2
         GROUP BY currency ORDER BY currency DESC",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    let credits = credits
        .iter()
        .map(|(code, mineur)| Ok(montant(*mineur, devise(code)?)))
        .collect::<Result<Vec<_>, ErreurApi>>()?;
    let devise = devise(&avoir.currency)?;
    let ecole = ecole(&mut op).await?;
    op.auditer(
        "credit_note.downloaded",
        "credit_note",
        Some(id),
        None,
        Some(&json!({ "number": avoir.number, "invoice_number": avoir.facture })),
    )
    .await?;
    op.valider().await?;
    let entetes = [
        (header::CONTENT_TYPE, "application/pdf".to_string()),
        (
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"avoir-{}.pdf\"", avoir.number),
        ),
    ];
    Ok((entetes, composer(&ecole, &avoir, &credits, devise)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_credit_s_annonce_dans_la_devise_payee() {
        // Facture en dollars payée en francs : c'est un crédit en francs.
        let francs = [montant(43_052, Devise::Cdf)];
        let textes = effets(0, 1_512, &francs, Devise::Usd);
        assert_eq!(textes.len(), 1);
        assert!(
            textes[0].starts_with("15,12\u{a0}USD déjà payés")
                && textes[0].contains("un crédit de 43\u{202f}052\u{a0}CDF"),
            "{textes:?}"
        );
        // Rien n'était payé : aucun crédit annoncé.
        assert_eq!(
            effets(1_000, 0, &[], Devise::Usd),
            ["10,00\u{a0}USD en moins à payer sur cette facture."]
        );
    }
}
