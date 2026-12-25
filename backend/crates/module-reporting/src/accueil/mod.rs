//! `GET /reports/dashboard` : l'accueil adapté à ce que l'acteur peut voir et
//! doit faire.
//!
//! Chaque bloc suit une permission et son périmètre ; un bloc absent n'est pas
//! calculé. Le nombre de requêtes ne dépend pas du nombre de classes.

mod actions;
mod chiffres;
mod journee;

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::contexte::{Contexte, Filtres, Portee};

/// À qui l'accueil s'adresse d'abord ; l'écran en déduit l'ordre des blocs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Vue {
    Direction,
    Finances,
    Enseignant,
    Surveillance,
    Famille,
    Simple,
}

impl Vue {
    const fn code(self) -> &'static str {
        match self {
            Self::Direction => "management",
            Self::Finances => "finance",
            Self::Enseignant => "teacher",
            Self::Surveillance => "attendance",
            Self::Famille => "family",
            Self::Simple => "basic",
        }
    }

    fn choisir(op: &Operation<'_>, enseignant: bool, famille: bool) -> Self {
        let un = |permissions: &[&str]| permissions.iter().any(|permission| op.peut(permission));
        if un(&[
            "assignment.manage",
            "payroll.approve",
            "academic.class.manage",
        ]) {
            Self::Direction
        } else if un(&["payment.create", "invoice.create", "expense.manage"]) {
            Self::Finances
        } else if enseignant || un(&["grade.create"]) {
            Self::Enseignant
        } else if un(&["attendance.create", "attendance.justify"]) {
            Self::Surveillance
        } else if famille {
            Self::Famille
        } else {
            Self::Simple
        }
    }
}

/// Portées de l'acteur pour chaque domaine affiché, lues une seule fois.
struct Portees {
    affectations: Portee,
    inscriptions: Portee,
    presences: Portee,
    /// Résultats généraux.
    notes: Portee,
    /// Cours dont les notes sont accessibles, si la portée n'est pas complète.
    cours: Vec<Uuid>,
    publication: Portee,
    generation: Portee,
    justificatifs: Portee,
    remises: Portee,
    remboursements: Portee,
    factures: Portee,
    paiements: bool,
    depenses: bool,
}

impl Portees {
    async fn charger(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let notes = op.perimetre("grade.read").await?;
        Ok(Self {
            affectations: Portee::classes_entieres(&op.perimetre("assignment.manage").await?),
            inscriptions: Portee::eleves(&op.perimetre("enrollment.read").await?),
            presences: Portee::eleves(&op.perimetre("attendance.read").await?),
            notes: Portee::classes_entieres(&notes),
            cours: notes.cours,
            publication: Portee::classes_entieres(&op.perimetre("reportcard.publish").await?),
            generation: Portee::classes_entieres(&op.perimetre("reportcard.generate").await?),
            justificatifs: Portee::eleves(&op.perimetre("attendance.justify").await?),
            remises: Portee::classes_entieres(&op.perimetre("fee.manage").await?),
            remboursements: Portee::classes_entieres(&op.perimetre("payment.refund").await?),
            factures: Portee::classes_entieres(&op.perimetre("invoice.read").await?),
            paiements: op.perimetre("payment.read").await?.complet,
            depenses: op.perimetre("expense.read").await?.complet,
        })
    }
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(parametres): Query<HashMap<String, String>>,
) -> Resultat {
    let filtres = Filtres::lire(&parametres)?;
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let contexte = Contexte::charger(&mut op, filtres.annee).await?;
    let (nom, enseignant, famille): (Option<String>, Option<Uuid>, bool) = sqlx::query_as(
        "SELECT (SELECT concat_ws(' ', p.first_name, p.last_name) FROM persons p
                  WHERE p.tenant_id = $1 AND p.user_id = $2),
                (SELECT t.id FROM persons p
                   JOIN teachers t ON t.tenant_id = p.tenant_id AND t.person_id = p.id
                  WHERE p.tenant_id = $1 AND p.user_id = $2 AND t.status = 'active'),
                EXISTS (SELECT 1 FROM membership_role_assignments a
                  WHERE a.tenant_id = $1 AND a.membership_id = $3
                    AND a.role_code IN ('PARENT', 'ELEVE'))",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(acteur.session.membership_id)
    .fetch_one(&mut *op)
    .await?;
    let vue = Vue::choisir(&op, enseignant.is_some(), famille);

    let mut corps = json!({
        "view": vue.code(),
        "user_name": nom,
        "generated_at": contexte.genere_le,
        "today": contexte.aujourdhui,
        "year": contexte.annee_en_json(),
        "base_currency": contexte.devise_base,
        "period": periode_courante(&mut op, &contexte).await?,
        "actions": [],
        "indicators": [],
        "chart": null,
        "day": null,
        "cash": null,
    });
    // Le parent et l'élève ont leur propre espace, fondé sur le lien vérifié.
    if vue != Vue::Famille {
        let portees = Portees::charger(&mut op).await?;
        let mesures = chiffres::Mesures::charger(&mut op, &contexte, &portees, vue).await?;
        corps["actions"] = json!(actions::lister(&mut op, &contexte, &portees, &mesures).await?);
        corps["indicators"] = json!(mesures.indicateurs(&contexte, vue));
        corps["chart"] = mesures.graphique(&contexte);
        if vue == Vue::Finances && portees.paiements {
            corps["cash"] = mesures.caisse(&mut op, &contexte).await?;
        }
        if let Some(enseignant) = enseignant
            && contexte.annee_en_cours()
        {
            corps["day"] = journee::lire(&mut op, &contexte, enseignant).await?;
        }
    }
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Période ouverte qui couvre aujourd'hui, la plus fine d'abord.
async fn periode_courante(op: &mut Operation<'_>, contexte: &Contexte) -> Result<Value, ErreurApi> {
    let periode: Option<(Uuid, String, chrono::NaiveDate, String)> = sqlx::query_as(
        "SELECT id, name, end_date, status FROM academic_periods
         WHERE tenant_id = $1 AND academic_year_id = $2 AND $3 BETWEEN start_date AND end_date
         ORDER BY end_date - start_date LIMIT 1",
    )
    .bind(op.acteur.tenant_id())
    .bind(contexte.annee_id)
    .bind(contexte.aujourdhui)
    .fetch_optional(&mut **op)
    .await?;
    Ok(periode.map_or(Value::Null, |(id, nom, fin, statut)| {
        json!({ "id": id, "name": nom, "end_date": fin, "status": statut })
    }))
}

/// « 1re A, 2e B, 3e C et 4 autres ».
fn enumerer(noms: &[String], total: i64) -> Option<String> {
    if noms.is_empty() {
        return None;
    }
    let reste = total - noms.len() as i64;
    let liste = noms.join(", ");
    Some(match reste {
        ..=0 => liste,
        1 => format!("{liste} et 1 autre"),
        _ => format!("{liste} et {reste} autres"),
    })
}

/// « 1 classe », « 12 classes ».
fn compter(nombre: i64, singulier: &str, pluriel: &str) -> String {
    let mot = if nombre > 1 { pluriel } else { singulier };
    format!("{} {mot}", crate::rapport::milliers(nombre.unsigned_abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_enumeration_dit_combien_de_noms_sont_tus() {
        let noms = ["1re A".to_string(), "1re B".to_string()];
        assert_eq!(enumerer(&noms, 2).as_deref(), Some("1re A, 1re B"));
        assert_eq!(
            enumerer(&noms, 3).as_deref(),
            Some("1re A, 1re B et 1 autre")
        );
        assert_eq!(
            enumerer(&noms, 9).as_deref(),
            Some("1re A, 1re B et 7 autres")
        );
        assert_eq!(enumerer(&[], 0), None);
        assert_eq!(compter(1, "classe", "classes"), "1 classe");
        assert_eq!(compter(1200, "classe", "classes"), "1\u{a0}200 classes");
    }
}
