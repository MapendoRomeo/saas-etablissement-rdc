//! Réglages financiers de l'école : mentions des factures et des reçus
//! (FR-FIN-021), seuil des dépenses à deux approbations (FR-FIN-015).

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::comptes_habilites;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::frais::MONTANT_MAX;

/// Un parent détient `fee.read` : il n'a pas à lire les règles internes.
const LECTURE: &[&str] = &[
    "fee.manage",
    "payment.create",
    "expense.read",
    "tenant.settings.update",
];
const TEXTE_MAX: usize = 500;
const BAS_DE_PAGE_MAX: usize = 200;
const LIGNES_MAX: usize = 8;
/// Une dépense à deux approbations occupe trois personnes : celle qui la saisit
/// et deux autres qui l'approuvent.
const PERSONNES_POUR_DEUX_APPROBATIONS: usize = 3;

#[derive(Debug, Default, sqlx::FromRow)]
struct Reglages {
    payment_terms: Option<String>,
    bank_details: Option<String>,
    footer: Option<String>,
    expense_threshold_minor: Option<i64>,
    version: i64,
}

impl Reglages {
    fn audit(&self) -> Value {
        json!({
            "payment_terms": self.payment_terms, "bank_details": self.bank_details,
            "footer": self.footer, "expense_threshold_minor": self.expense_threshold_minor,
        })
    }
}

async fn charger(op: &mut Operation<'_>) -> Result<Reglages, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT payment_terms, bank_details, footer, expense_threshold_minor, version
         FROM finance_settings WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(&mut **op)
    .await?
    .unwrap_or_default())
}

/// Réponse des trois routes : les réglages, la devise du seuil et le nombre de
/// personnes qui peuvent approuver une dépense.
async fn en_json(op: &mut Operation<'_>) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let reglages = charger(op).await?;
    let devise: String = sqlx::query_scalar("SELECT base_currency FROM tenant_courant()")
        .fetch_one(&mut **op)
        .await?;
    let decideurs = comptes_habilites(&mut *op, tenant_id, "expense.manage", None).await?;
    let mut corps = reglages.audit();
    corps["base_currency"] = json!(devise);
    corps["expense_managers"] = json!(decideurs.len());
    corps["version"] = json!(reglages.version);
    Ok(corps)
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let corps = en_json(&mut op).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Garde les retours à la ligne, retire le reste : ce texte s'imprime.
fn texte_imprime(
    champ: &str,
    saisi: Option<&str>,
    max: usize,
    erreurs: &mut Vec<String>,
) -> Option<String> {
    let lignes: Vec<String> = saisi
        .unwrap_or_default()
        .lines()
        .map(|ligne| ligne.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let propre = lignes.join("\n").trim().to_string();
    if propre.chars().count() > max {
        erreurs.push(format!("{champ} : {max} caractères au plus."));
    }
    if propre.lines().count() > LIGNES_MAX {
        erreurs.push(format!("{champ} : {LIGNES_MAX} lignes au plus."));
    }
    (!propre.is_empty()).then_some(propre)
}

#[derive(Debug, Deserialize)]
pub struct SaisieMentions {
    payment_terms: Option<String>,
    bank_details: Option<String>,
    footer: Option<String>,
    version: i64,
}

/// Mentions des prochaines factures et des prochains reçus. Ceux déjà émis
/// gardent les leurs.
pub async fn enregistrer_mentions(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieMentions>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    let mut erreurs = Vec::new();
    let mut texte = |champ: &str, saisi: &Option<String>, max| {
        texte_imprime(champ, saisi.as_deref(), max, &mut erreurs)
    };
    let conditions = texte("payment_terms", &saisie.payment_terms, TEXTE_MAX);
    let banque = texte("bank_details", &saisie.bank_details, TEXTE_MAX);
    let bas = texte("footer", &saisie.footer, BAS_DE_PAGE_MAX);
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    let avant = charger(&mut op).await?;
    let voulus = Reglages {
        payment_terms: conditions,
        bank_details: banque,
        footer: bas,
        expense_threshold_minor: avant.expense_threshold_minor,
        version: saisie.version,
    };
    ecrire(&mut op, &avant, &voulus).await?;
    let corps = en_json(&mut op).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieCircuit {
    /// Devise de référence ; `null` : une seule approbation suffit toujours.
    threshold_minor: Option<i64>,
    version: i64,
}

/// Le seuil est une règle de la direction : la personne qui saisit les dépenses
/// ne le change pas, sinon elle se dispenserait du second accord.
pub async fn enregistrer_circuit(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieCircuit>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "tenant.settings.update")
        .await?;
    if let Some(seuil) = saisie.threshold_minor {
        if !(1..=MONTANT_MAX).contains(&seuil) {
            return Err(ErreurApi::validation(vec![
                "threshold_minor : indiquez un montant supérieur à zéro.".into(),
            ]));
        }
        let personnes =
            comptes_habilites(&mut op, acteur.tenant_id(), "expense.manage", None).await?;
        if personnes.len() < PERSONNES_POUR_DEUX_APPROBATIONS {
            return Err(ErreurApi::regle(
                "EXPENSE_APPROVERS_MISSING",
                format!(
                    "Il faut trois personnes qui gèrent les dépenses : une qui saisit et deux qui \
                     approuvent. Votre école en a {}.",
                    personnes.len()
                ),
            )
            .avec_donnees(json!({ "expense_managers": personnes.len() })));
        }
    }
    let avant = charger(&mut op).await?;
    let voulus = Reglages {
        payment_terms: avant.payment_terms.clone(),
        bank_details: avant.bank_details.clone(),
        footer: avant.footer.clone(),
        expense_threshold_minor: saisie.threshold_minor,
        version: saisie.version,
    };
    ecrire(&mut op, &avant, &voulus).await?;
    let corps = en_json(&mut op).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// `voulus.version` est celle que la personne a lue, 0 si rien n'était réglé.
/// La mise à jour conditionnelle départage deux écritures simultanées, première
/// saisie comprise.
async fn ecrire(
    op: &mut Operation<'_>,
    avant: &Reglages,
    voulus: &Reglages,
) -> Result<(), ErreurApi> {
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let ecrites = sqlx::query(
        "INSERT INTO finance_settings
             (id, tenant_id, payment_terms, bank_details, footer, expense_threshold_minor,
              updated_by)
         SELECT $1, $2, $3, $4, $5, $6, $7
          WHERE $8 = 0 OR EXISTS (SELECT 1 FROM finance_settings WHERE tenant_id = $2)
         ON CONFLICT (tenant_id) DO UPDATE
            SET payment_terms = excluded.payment_terms, bank_details = excluded.bank_details,
                footer = excluded.footer,
                expense_threshold_minor = excluded.expense_threshold_minor,
                updated_by = excluded.updated_by, updated_at = now(),
                version = finance_settings.version + 1
          WHERE finance_settings.version = $8",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(&voulus.payment_terms)
    .bind(&voulus.bank_details)
    .bind(&voulus.footer)
    .bind(voulus.expense_threshold_minor)
    .bind(auteur)
    .bind(voulus.version)
    .execute(&mut **op)
    .await?
    .rows_affected();
    if ecrites == 0 {
        return Err(ErreurApi::version_perimee());
    }
    op.auditer(
        "finance_settings.saved",
        "finance_settings",
        None,
        Some(&avant.audit()),
        Some(&voulus.audit()),
    )
    .await
}

/// Textes à figer dans une facture qui s'émet : ceux du jour, devise de l'école
/// comprise. Un texte absent n'y figure pas.
pub async fn mentions(op: &mut Operation<'_>) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT jsonb_strip_nulls(jsonb_build_object(
                    'motto', nullif(btrim(e.motto), ''), 'payment_terms', r.payment_terms,
                    'bank_details', r.bank_details, 'footer', r.footer))
         FROM (SELECT $1::uuid AS tenant_id) t
         LEFT JOIN schools e ON e.tenant_id = t.tenant_id
         LEFT JOIN finance_settings r ON r.tenant_id = t.tenant_id",
    )
    .bind(tenant_id)
    .fetch_one(&mut **op)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_texte_imprime_garde_ses_lignes_et_sa_longueur_est_bornee() {
        let mut erreurs = Vec::new();
        let mut lire = |saisi: &str| texte_imprime("footer", Some(saisi), 40, &mut erreurs);
        assert_eq!(
            lire("\n  Banque du Lac  00123 \r\n\tau nom de l'école\n\n"),
            Some("Banque du Lac 00123\nau nom de l'école".to_string())
        );
        assert_eq!(lire("   "), None);
        lire(&"a".repeat(41));
        lire(&"b\n".repeat(9));
        assert_eq!(
            erreurs,
            [
                "footer : 40 caractères au plus.",
                "footer : 8 lignes au plus."
            ]
        );
    }
}
