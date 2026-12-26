//! Catalogue des rubriques de paie (US-14-01).
//!
//! Les valeurs par défaut ne servent qu'aux nouveaux rattachements : chaque
//! contrat garde les siennes, datées. Modifier le catalogue ne change donc
//! jamais une paie passée ; `appliquer` fait évoluer les contrats à une date.
//! Une rubrique à l'unité (heure, vacation) n'est sur aucun contrat : sa
//! quantité se saisit chaque mois (`variables.rs`), qui fige son prix une fois payée.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{
    Controle, Identifiant, Montants, exiger_partout, exiger_piece, introuvable, regle_champ,
    taux_json,
};
use crate::contrats::controler_motif;

#[derive(sqlx::FromRow)]
struct Rubrique {
    id: Uuid,
    code: String,
    name: String,
    kind: String,
    calculation_type: String,
    base: String,
    default_percentage: Option<Decimal>,
    default_amount_minor: Option<i64>,
    currency: Option<String>,
    unit_label: Option<String>,
    mandatory: bool,
    sequence: i32,
    active: bool,
    version: i64,
    contract_count: i64,
    used: bool,
}

impl Rubrique {
    fn json(&self, montants: Montants) -> Value {
        json!({
            "id": self.id,
            "code": self.code,
            "name": self.name,
            "kind": self.kind,
            "calculation_type": self.calculation_type,
            "base": self.base,
            "default_percentage": taux_json(self.default_percentage),
            "default_amount_minor": montants.json(self.default_amount_minor),
            "currency": self.currency,
            "unit_label": self.unit_label,
            "mandatory": self.mandatory,
            "sequence": self.sequence,
            "active": self.active,
            "contract_count": self.contract_count,
            "used": self.used,
            "version": self.version,
        })
    }

    /// Les montants restent hors du journal d'audit, lisible sans `salary.read`.
    fn trace(&self) -> Value {
        json!({
            "code": self.code,
            "name": self.name,
            "kind": self.kind,
            "calculation_type": self.calculation_type,
            "base": self.base,
            "default_percentage": taux_json(self.default_percentage),
            "currency": self.currency,
            "unit_label": self.unit_label,
            "mandatory": self.mandatory,
            "active": self.active,
            "version": self.version,
        })
    }
}

async fn charger(op: &mut Operation<'_>, id: Option<Uuid>) -> Result<Vec<Rubrique>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT s.id, s.code, s.name, s.kind, s.calculation_type, s.base, s.default_percentage,
                s.default_amount_minor, s.currency, s.unit_label, s.mandatory, s.sequence,
                s.active, s.version,
                (SELECT count(DISTINCT k.contract_id) FROM contract_salary_components k
                   JOIN contracts c ON c.tenant_id = k.tenant_id AND c.id = k.contract_id
                  WHERE k.tenant_id = s.tenant_id AND k.component_id = s.id AND c.status = 'active'
                    AND (k.effective_to IS NULL OR k.effective_to >= current_date)) AS contract_count,
                (EXISTS (SELECT 1 FROM contract_salary_components k
                          WHERE k.tenant_id = s.tenant_id AND k.component_id = s.id)
                 OR EXISTS (SELECT 1 FROM payroll_variables v
                             WHERE v.tenant_id = s.tenant_id AND v.component_id = s.id)
                 OR EXISTS (SELECT 1 FROM payroll_item_details d
                             WHERE d.tenant_id = s.tenant_id AND d.component_id = s.id)) AS used
         FROM salary_components s
         WHERE s.tenant_id = $1 AND ($2::uuid IS NULL OR s.id = $2)
         ORDER BY CASE s.kind WHEN 'earning' THEN 1 WHEN 'deduction' THEN 2 ELSE 3 END,
                  s.sequence, s.name",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?)
}

async fn une(op: &mut Operation<'_>, id: Uuid) -> Result<Rubrique, ErreurApi> {
    charger(op, Some(id)).await?.pop().ok_or_else(introuvable)
}

pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.read").await?;
    let montants = Montants::de(&mut op).await?;
    let rubriques = charger(&mut op, None).await?;
    op.valider().await?;
    let items: Vec<Value> = rubriques.iter().map(|r| r.json(montants)).collect();
    Ok(Json(json!({ "items": items, "amounts_visible": montants.visibles })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Saisie {
    code: String,
    name: String,
    kind: String,
    calculation_type: String,
    base: Option<String>,
    default_percentage: Option<Decimal>,
    default_amount_minor: Option<i64>,
    currency: Option<String>,
    /// « heure », « jour » : rubrique à l'unité seulement.
    unit_label: Option<String>,
    #[serde(default)]
    mandatory: bool,
    sequence: Option<i32>,
    active: Option<bool>,
    version: Option<i64>,
}

impl Saisie {
    /// Normalise la saisie ; les champs sans objet pour le mode de calcul sont
    /// refusés plutôt qu'ignorés.
    fn controler(mut self) -> Result<Self, ErreurApi> {
        let mut controle = Controle::default();
        self.code = self.code.trim().to_uppercase();
        if !(2..=20).contains(&self.code.len())
            || !self
                .code
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
        {
            controle.refuser(
                "code",
                "2 à 20 caractères : lettres sans accent, chiffres, tiret.",
            );
        }
        self.name = controle.texte("name", &self.name, (2, 80), "Indiquez le libellé.");
        if !matches!(
            self.kind.as_str(),
            "earning" | "deduction" | "employer_contribution"
        ) {
            controle.refuser(
                "kind",
                "Choisissez un gain, une retenue ou une contribution.",
            );
        }
        let base = self.base.get_or_insert_with(|| "base_salary".into());
        if !matches!(base.as_str(), "base_salary" | "gross") {
            controle.refuser("base", "Choisissez le salaire de base ou le brut.");
        } else if base == "gross" && self.kind == "earning" {
            controle.refuser(
                "base",
                "Un gain se calcule sur le salaire de base : il fait lui-même partie du brut.",
            );
        }
        if self.calculation_type == "per_unit" {
            let unite = self.unit_label.as_deref().unwrap_or_default();
            self.unit_label = Some(controle.texte(
                "unit_label",
                unite,
                (1, 20),
                "Indiquez l'unité comptée : heure, jour, vacation.",
            ));
            if self.mandatory {
                controle.refuser(
                    "mandatory",
                    "Une rubrique à l'unité se saisit au mois : elle n'est sur aucun contrat.",
                );
            }
        } else if self.unit_label.is_some() {
            controle.refuser("unit_label", "Seule une rubrique à l'unité a une unité.");
        }
        match self.calculation_type.as_str() {
            "percentage" => {
                if self.default_amount_minor.is_some() || self.currency.is_some() {
                    controle.refuser(
                        "default_amount_minor",
                        "Une rubrique en pourcentage n'a pas de montant.",
                    );
                }
                if let Some(taux) = self.default_percentage {
                    controle.pourcentage("default_percentage", taux);
                }
            }
            "fixed" => {
                if self.default_percentage.is_some() {
                    controle.refuser(
                        "default_percentage",
                        "Une rubrique à montant fixe n'a pas de pourcentage.",
                    );
                }
                if base == "gross" {
                    controle.refuser("base", "Un montant fixe n'a pas d'assiette.");
                }
                if let Some(montant) = self.default_amount_minor {
                    controle.montant("default_amount_minor", montant, 1);
                    if !matches!(self.currency.as_deref(), Some("USD" | "CDF")) {
                        controle.refuser("currency", "Choisissez la devise du montant.");
                    }
                } else {
                    self.currency = None;
                }
            }
            "per_unit" => {
                if self.default_percentage.is_some() {
                    controle.refuser(
                        "default_percentage",
                        "Une rubrique à l'unité n'a pas de pourcentage.",
                    );
                }
                if base == "gross" {
                    controle.refuser("base", "Un prix par unité n'a pas d'assiette.");
                }
                match self.default_amount_minor {
                    Some(prix) => controle.montant("default_amount_minor", prix, 1),
                    None => {
                        controle.refuser("default_amount_minor", "Indiquez le prix d'une unité.")
                    }
                }
                if !matches!(self.currency.as_deref(), Some("USD" | "CDF")) {
                    controle.refuser("currency", "Choisissez la devise du montant.");
                }
            }
            _ => controle.refuser(
                "calculation_type",
                "Choisissez un pourcentage, un montant fixe ou un prix par unité.",
            ),
        }
        if self.sequence.is_some_and(|rang| !(1..=999).contains(&rang)) {
            controle.refuser("sequence", "Le rang va de 1 à 999.");
        }
        controle.conclure()?;
        Ok(self)
    }
}

const CONTRAINTES: &[(&str, &str, &str)] = &[(
    "salary_components_code_unique",
    "COMPONENT_CODE_EXISTS",
    "Une rubrique porte déjà ce code.",
)];

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.manage").await?;
    let saisie = saisie.controler()?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO salary_components
             (id, tenant_id, code, name, kind, calculation_type, base, default_percentage,
              default_amount_minor, currency, mandatory, sequence, active, unit_label)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(&saisie.code)
    .bind(&saisie.name)
    .bind(&saisie.kind)
    .bind(&saisie.calculation_type)
    .bind(&saisie.base)
    .bind(saisie.default_percentage)
    .bind(saisie.default_amount_minor)
    .bind(&saisie.currency)
    .bind(saisie.mandatory)
    .bind(saisie.sequence.unwrap_or(1))
    .bind(saisie.active.unwrap_or(true))
    .bind(&saisie.unit_label)
    .execute(&mut *op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, CONTRAINTES))?;
    let rubrique = une(&mut op, id).await?;
    op.auditer(
        "payroll.component_saved",
        "salary_component",
        Some(id),
        None,
        Some(&rubrique.trace()),
    )
    .await?;
    let corps = rubrique.json(Montants::de(&mut op).await?);
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.manage").await?;
    // Le formulaire renvoie tous les champs : sans voir le montant habituel, on
    // l'effacerait en croyant ne changer que le libellé.
    exiger_partout(&mut op, "salary.read").await?;
    let avant = une(&mut op, id).await?;
    let saisie = saisie.controler()?;
    let version = saisie.version.ok_or_else(|| {
        ErreurApi::validation(vec!["version : valeur manquante ou invalide.".into()])
    })?;
    // Des quantités sont saisies, parfois payées, dans cette devise et cette unité.
    let structure_changee = avant.kind != saisie.kind
        || avant.calculation_type != saisie.calculation_type
        || Some(&avant.base) != saisie.base.as_ref()
        || (avant.calculation_type == "per_unit"
            && (avant.currency != saisie.currency || avant.unit_label != saisie.unit_label));
    if avant.used && structure_changee {
        return Err(ErreurApi::conflit(
            "PAYROLL_COMPONENT_USED",
            "Cette rubrique est déjà utilisée : sa nature, son mode de calcul, et la devise et \
             l'unité d'un prix par unité ne changent plus. Désactivez-la et créez-en une nouvelle.",
        ));
    }
    let modifiees = sqlx::query(
        "UPDATE salary_components
         SET code = $4, name = $5, kind = $6, calculation_type = $7, base = $8,
             default_percentage = $9, default_amount_minor = $10, currency = $11, mandatory = $12,
             sequence = $13, active = $14, unit_label = $15, updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(version)
    .bind(&saisie.code)
    .bind(&saisie.name)
    .bind(&saisie.kind)
    .bind(&saisie.calculation_type)
    .bind(&saisie.base)
    .bind(saisie.default_percentage)
    .bind(saisie.default_amount_minor)
    .bind(&saisie.currency)
    .bind(saisie.mandatory)
    .bind(saisie.sequence.unwrap_or(avant.sequence))
    .bind(saisie.active.unwrap_or(avant.active))
    .bind(&saisie.unit_label)
    .execute(&mut *op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, CONTRAINTES))?
    .rows_affected();
    if modifiees == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let apres = une(&mut op, id).await?;
    let mut trace = apres.trace();
    trace["default_amount_changed"] =
        json!(avant.default_amount_minor != apres.default_amount_minor);
    op.auditer(
        "payroll.component_saved",
        "salary_component",
        Some(id),
        Some(&avant.trace()),
        Some(&trace),
    )
    .await?;
    let corps = apres.json(Montants::de(&mut op).await?);
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Application {
    effective_from: NaiveDate,
    percentage: Option<Decimal>,
    amount_minor: Option<i64>,
    currency: Option<String>,
    reason: Option<String>,
    /// Décision commune, citée par chaque contrat.
    document_id: Option<Uuid>,
}

/// `POST /payroll/components/{id}/apply` : rattache la rubrique à tous les
/// contrats actifs à partir d'une date. La valeur précédente se termine la
/// veille ; une valeur déjà prévue à une date ultérieure n'est pas écrasée.
pub async fn appliquer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Application>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.manage").await?;
    let tenant_id = acteur.tenant_id();
    let rubrique = une(&mut op, id).await?;
    if !rubrique.active {
        return Err(ErreurApi::conflit(
            "PAYROLL_COMPONENT_INACTIVE",
            "Cette rubrique est désactivée : réactivez-la avant de l'appliquer.",
        ));
    }
    refuser_a_l_unite(&rubrique.calculation_type)?;
    let fixe = rubrique.calculation_type == "fixed";
    let mut controle = Controle::default();
    let (taux, montant, devise) = if fixe {
        let montant = saisie.amount_minor.or(rubrique.default_amount_minor);
        let devise = saisie.currency.or(rubrique.currency.clone());
        match montant {
            Some(montant) => controle.montant("amount_minor", montant, 1),
            None => controle.refuser("amount_minor", "Indiquez le montant de la rubrique."),
        }
        if !matches!(devise.as_deref(), Some("USD" | "CDF")) {
            controle.refuser("currency", "Choisissez la devise du montant.");
        }
        (None, montant, devise)
    } else {
        let taux = saisie.percentage.or(rubrique.default_percentage);
        match taux {
            Some(taux) => controle.pourcentage("percentage", taux),
            None => controle.refuser("percentage", "Indiquez le pourcentage de la rubrique."),
        }
        (taux, None, None)
    };
    let motif = controler_motif(&mut controle, &rubrique.kind, saisie.reason.as_deref());
    controle.conclure()?;
    exiger_piece(&mut op, "document_id", saisie.document_id).await?;

    // Contrats visés : actifs à la date ou après, dans la devise d'un montant
    // fixe, sans la même valeur déjà en vigueur ni valeur future.
    let cibles: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT c.id, greatest($3, c.start_date)
         FROM contracts c
         WHERE c.tenant_id = $1 AND c.status = 'active'
           AND (c.end_date IS NULL OR c.end_date >= $3)
           AND ($4::text IS NULL OR c.currency = $4)
           AND NOT EXISTS (
               SELECT 1 FROM contract_salary_components k
               WHERE k.tenant_id = c.tenant_id AND k.contract_id = c.id AND k.component_id = $2
                 AND (k.effective_from >= greatest($3, c.start_date)
                      OR (k.effective_to IS NULL AND k.percentage IS NOT DISTINCT FROM $5
                          AND k.amount_minor IS NOT DISTINCT FROM $6)))
         FOR UPDATE OF c",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(saisie.effective_from)
    .bind(&devise)
    .bind(taux)
    .bind(montant)
    .fetch_all(&mut *op)
    .await?;
    let (actifs, autre_devise): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE currency <> $3)
         FROM contracts WHERE tenant_id = $1 AND status = 'active'
           AND (end_date IS NULL OR end_date >= $2)",
    )
    .bind(tenant_id)
    .bind(saisie.effective_from)
    .bind(&devise)
    .fetch_one(&mut *op)
    .await?;
    let (contrats, debuts): (Vec<Uuid>, Vec<NaiveDate>) = cibles.into_iter().unzip();
    sqlx::query(
        "UPDATE contract_salary_components k SET effective_to = x.debut - 1
         FROM unnest($3::uuid[], $4::date[]) AS x(contrat, debut)
         WHERE k.tenant_id = $1 AND k.component_id = $2 AND k.contract_id = x.contrat
           AND k.effective_from < x.debut AND (k.effective_to IS NULL OR k.effective_to >= x.debut)",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(&contrats)
    .bind(&debuts)
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "INSERT INTO contract_salary_components
             (id, tenant_id, contract_id, component_id, percentage, amount_minor, effective_from,
              reason, created_by, document_id)
         SELECT gen_random_uuid(), $1, x.contrat, $2, $5, $6, x.debut, $7, $8, $9
         FROM unnest($3::uuid[], $4::date[]) AS x(contrat, debut)",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(&contrats)
    .bind(&debuts)
    .bind(taux)
    .bind(montant)
    .bind(&motif)
    .bind(acteur.user_id())
    .bind(saisie.document_id)
    .execute(&mut *op)
    .await?;
    let appliques = i64::try_from(contrats.len()).unwrap_or(i64::MAX);
    op.auditer(
        "payroll.contract_component_saved",
        "salary_component",
        Some(id),
        None,
        Some(&json!({
            "code": rubrique.code,
            "effective_from": saisie.effective_from,
            "percentage": taux_json(taux),
            "reason": motif,
            "document_id": saisie.document_id,
            "applied_contracts": appliques,
        })),
    )
    .await?;
    op.valider().await?;
    Ok(Json(json!({
        "applied": appliques,
        "other_currency": autre_devise,
        "unchanged": actifs - autre_devise - appliques,
        "effective_from": saisie.effective_from,
    }))
    .into_response())
}

/// Une rubrique à l'unité n'a pas de valeur mensuelle : sur un contrat, elle
/// paierait une unité par mois sans que personne ne l'ait comptée.
pub(crate) fn refuser_a_l_unite(calculation_type: &str) -> Result<(), ErreurApi> {
    if calculation_type == "per_unit" {
        return Err(regle_champ(
            "PAYROLL_COMPONENT_PER_UNIT",
            "component_id",
            "Cette rubrique se paie à l'unité : saisissez sa quantité chaque mois, avec les \
             absences et heures.",
        ));
    }
    Ok(())
}

/// Montant fixe ou pourcentage retenu pour un contrat, à partir de la saisie
/// et, à défaut, du catalogue.
pub(crate) fn valeur_du_contrat(
    calculation_type: &str,
    devise_contrat: &str,
    (defaut_taux, defaut_montant, defaut_devise): (Option<Decimal>, Option<i64>, Option<&str>),
    (taux, montant): (Option<Decimal>, Option<i64>),
) -> Result<(Option<Decimal>, Option<i64>), ErreurApi> {
    let mut controle = Controle::default();
    let valeur = if calculation_type == "percentage" {
        if montant.is_some() {
            controle.refuser("amount_minor", "Cette rubrique se calcule en pourcentage.");
        }
        let taux = taux.or(defaut_taux);
        match taux {
            Some(taux) => controle.pourcentage("percentage", taux),
            None => controle.refuser("percentage", "Indiquez le pourcentage de la rubrique."),
        }
        (taux, None)
    } else {
        if taux.is_some() {
            controle.refuser("percentage", "Cette rubrique a un montant fixe.");
        }
        if montant.is_none() && defaut_montant.is_some() && defaut_devise != Some(devise_contrat) {
            return Err(regle_champ(
                "PAYROLL_CURRENCY_MISMATCH",
                "amount_minor",
                &format!(
                    "Le montant habituel de cette rubrique n'est pas en {devise_contrat}, la devise \
                     du contrat. Saisissez un montant en {devise_contrat}."
                ),
            ));
        }
        let montant = montant.or(defaut_montant);
        match montant {
            Some(montant) => controle.montant("amount_minor", montant, 1),
            None => controle.refuser("amount_minor", "Indiquez le montant de la rubrique."),
        }
        (None, montant)
    };
    controle.conclure()?;
    Ok(valeur)
}
