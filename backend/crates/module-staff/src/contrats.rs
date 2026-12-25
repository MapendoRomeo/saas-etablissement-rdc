//! Contrats de travail (US-08-02) : brouillon, activation, fin. Un contrat
//! activé n'est plus réécrit ; deux contrats en vigueur ne se chevauchent pas.
//!
//! Les montants ne quittent la base que si l'acteur détient `salary.read`, et
//! ils n'entrent jamais dans l'audit, lisible sans cette permission.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::Devise;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::affectations;
use crate::commun::{
    Auteurs, Controle, Identifiant, aujourd_hui, exiger_partout, exiger_version, jour, partout,
    regle_champ,
};

/// Situation d'un contrat aujourd'hui. Aucune tâche ne ferme un contrat arrivé
/// à terme : il reste `active` en base et s'affiche ici comme échu.
pub fn situation(
    statut: &str,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
    aujourd_hui: NaiveDate,
) -> &'static str {
    match statut {
        "active" if debut > aujourd_hui => "upcoming",
        "active" if fin.is_some_and(|fin| fin < aujourd_hui) => "expired",
        "active" => "in_force",
        "draft" => "draft",
        "suspended" => "suspended",
        _ => "ended",
    }
}

#[derive(sqlx::FromRow)]
struct LigneContrat {
    id: Uuid,
    employee_id: Uuid,
    type_id: Uuid,
    type_code: String,
    type_name: String,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    weekly_hours: Option<Decimal>,
    status: String,
    end_reason: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    version: i64,
    base_minor: Option<i64>,
    base_currency: Option<String>,
    current_minor: Option<i64>,
    current_currency: Option<String>,
    current_since: Option<NaiveDate>,
}

macro_rules! contrats {
    ($suite:literal) => {
        concat!(
            // $2 : jour, $3 : l'acteur détient-il salary.read ?
            "SELECT c.id, c.employee_id, y.id AS type_id, y.code AS type_code,
                    y.name AS type_name, c.start_date, c.end_date, c.weekly_hours, c.status,
                    c.end_reason, c.created_by, c.created_at, c.version,
                    CASE WHEN $3 THEN c.base_salary_minor END AS base_minor,
                    CASE WHEN $3 THEN c.currency END AS base_currency,
                    CASE WHEN $3 THEN coalesce(r.base_salary_minor, c.base_salary_minor) END
                        AS current_minor,
                    CASE WHEN $3 THEN coalesce(r.currency, c.currency) END AS current_currency,
                    CASE WHEN $3 THEN coalesce(r.effective_date, c.start_date) END AS current_since
             FROM contracts c
             JOIN contract_types y ON y.tenant_id = c.tenant_id AND y.id = c.contract_type_id
             LEFT JOIN LATERAL (
                 SELECT s.base_salary_minor, s.currency, s.effective_date
                 FROM salary_revisions s
                 WHERE s.tenant_id = c.tenant_id AND s.contract_id = c.id
                   AND s.effective_date <= $2::date
                 ORDER BY s.effective_date DESC, s.created_at DESC LIMIT 1
             ) r ON true
             WHERE c.tenant_id = $1 AND ",
            $suite
        )
    };
}

impl LigneContrat {
    fn en_json(&self, jour: NaiveDate, montants: bool, auteurs: &Auteurs) -> Value {
        let mut valeur = json!({
            "id": self.id,
            "employee_id": self.employee_id,
            "contract_type": { "id": self.type_id, "code": self.type_code, "name": self.type_name },
            "start_date": self.start_date,
            "end_date": self.end_date,
            "weekly_hours": self.weekly_hours,
            "status": self.status,
            "state": situation(&self.status, self.start_date, self.end_date, jour),
            "end_reason": self.end_reason,
            "created_by": auteurs.en_json(self.created_by),
            "created_at": self.created_at,
            "salary_visible": montants,
            "version": self.version,
        });
        if montants {
            valeur["base_salary"] =
                json!({ "amount_minor": self.base_minor, "currency": self.base_currency });
            valeur["current_salary"] = json!({
                "amount_minor": self.current_minor,
                "currency": self.current_currency,
                "effective_date": self.current_since,
            });
        }
        valeur
    }
}

async fn en_json(
    op: &mut Operation<'_>,
    lignes: Vec<LigneContrat>,
) -> Result<Vec<Value>, ErreurApi> {
    let jour = aujourd_hui(op).await?;
    let montants = partout(op, "salary.read").await?;
    let comptes: Vec<Uuid> = lignes.iter().map(|ligne| ligne.created_by).collect();
    let auteurs = Auteurs::charger(op, &comptes).await?;
    Ok(lignes
        .iter()
        .map(|ligne| ligne.en_json(jour, montants, &auteurs))
        .collect())
}

/// Contrat en vigueur de l'employé, à défaut le plus récent qui l'a été.
pub async fn courant(op: &mut Operation<'_>, employe: Uuid) -> Result<Option<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let jour = aujourd_hui(op).await?;
    let montants = partout(op, "salary.read").await?;
    let lignes: Vec<LigneContrat> = sqlx::query_as(contrats!(
        "c.employee_id = $4 AND c.status IN ('active', 'suspended')
         ORDER BY daterange(c.start_date, c.end_date, '[]') @> $2::date DESC, c.start_date DESC
         LIMIT 1"
    ))
    .bind(tenant_id)
    .bind(jour)
    .bind(montants)
    .bind(employe)
    .fetch_all(&mut **op)
    .await?;
    Ok(en_json(op, lignes).await?.pop())
}

async fn un(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let jour = aujourd_hui(op).await?;
    let montants = partout(op, "salary.read").await?;
    let lignes: Vec<LigneContrat> = sqlx::query_as(contrats!("c.id = $4"))
        .bind(tenant_id)
        .bind(jour)
        .bind(montants)
        .bind(id)
        .fetch_all(&mut **op)
        .await?;
    en_json(op, lignes)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Contrat introuvable."))
}

/// `GET /staff/employees/{id}/contracts`, du plus récent au plus ancien.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(employe): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "contract.read").await?;
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employees WHERE tenant_id = $1 AND id = $2)",
    )
    .bind(acteur.tenant_id())
    .bind(employe)
    .fetch_one(&mut *op)
    .await?;
    if !existe {
        return Err(ErreurApi::introuvable("Employé introuvable."));
    }
    let jour = aujourd_hui(&mut op).await?;
    let montants = partout(&mut op, "salary.read").await?;
    let lignes: Vec<LigneContrat> = sqlx::query_as(contrats!(
        "c.employee_id = $4 ORDER BY c.start_date DESC, c.created_at DESC"
    ))
    .bind(acteur.tenant_id())
    .bind(jour)
    .bind(montants)
    .bind(employe)
    .fetch_all(&mut *op)
    .await?;
    let items = en_json(&mut op, lignes).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

/// `GET /staff/contracts/{id}`
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "contract.read").await?;
    let contrat = un(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(contrat).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieContrat {
    contract_type_id: Option<Uuid>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    weekly_hours: Option<Decimal>,
    base_salary_minor: Option<i64>,
    currency: Option<String>,
    /// Met le contrat en vigueur dès sa création.
    #[serde(default)]
    activate: bool,
}

#[derive(Debug)]
pub struct Contrat {
    contract_type_id: Uuid,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    weekly_hours: Option<Decimal>,
    salaire: Option<(i64, Devise)>,
    activate: bool,
}

impl SaisieContrat {
    pub async fn exiger_droits(&self, op: &mut Operation<'_>) -> Result<(), ErreurApi> {
        exiger_partout(op, "contract.create").await?;
        if self.activate {
            exiger_partout(op, "contract.update").await?;
        }
        Ok(())
    }

    /// Contrat à créer : le salaire est obligatoire.
    pub fn valider(
        &self,
        controle: &mut Controle,
        prefixe: &'static str,
        embauche: Option<NaiveDate>,
    ) -> Option<Contrat> {
        let mut local = Controle::de(prefixe);
        if self.base_salary_minor.is_none() {
            local.refuser("base_salary_minor", "Indiquez le salaire de base.");
        }
        let contrat = self.lire(&mut local, embauche);
        controle.absorber(local);
        contrat
    }

    fn lire(&self, controle: &mut Controle, embauche: Option<NaiveDate>) -> Option<Contrat> {
        let type_id = controle.present(
            "contract_type_id",
            self.contract_type_id,
            "Choisissez le type de contrat.",
        );
        let debut = controle.present("start_date", self.start_date, "Indiquez la date de début.");
        if let (Some(debut), Some(embauche)) = (debut, embauche)
            && debut < embauche
        {
            controle.refuser(
                "start_date",
                &format!(
                    "Le contrat commence à l'embauche au plus tôt ({}).",
                    jour(embauche)
                ),
            );
        }
        if let (Some(debut), Some(fin)) = (debut, self.end_date)
            && fin < debut
        {
            controle.refuser("end_date", "La fin suit le début du contrat.");
        }
        // Lus avant tout abandon : chaque champ fautif doit être signalé.
        let salaire = self.salaire(controle);
        let weekly_hours = controle.heures("weekly_hours", self.weekly_hours);
        Some(Contrat {
            contract_type_id: type_id?,
            start_date: debut?,
            end_date: self.end_date,
            weekly_hours,
            salaire,
            activate: self.activate,
        })
    }

    fn salaire(&self, controle: &mut Controle) -> Option<(i64, Devise)> {
        let montant = self.base_salary_minor?;
        if montant < 0 {
            controle.refuser("base_salary_minor", "Le salaire ne peut pas être négatif.");
        }
        match self.currency.as_deref().map(str::parse::<Devise>) {
            Some(Ok(devise)) => Some((montant, devise)),
            _ => {
                controle.refuser("currency", "Choisissez la devise : USD ou CDF.");
                None
            }
        }
    }
}

/// Employé verrouillé : ses contrats se créent et se ferment l'un après
/// l'autre.
async fn verrouiller_employe(
    op: &mut Operation<'_>,
    employe: Uuid,
) -> Result<(NaiveDate, String), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(
        "SELECT hire_date, status FROM employees WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(employe)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Employé introuvable."))
}

fn exiger_en_activite(statut: &str) -> Result<(), ErreurApi> {
    if matches!(statut, "active" | "on_leave") {
        return Ok(());
    }
    Err(ErreurApi::conflit(
        "EMPLOYEE_NOT_ACTIVE",
        "Cet employé n'est pas en activité : aucun contrat ne peut entrer en vigueur.",
    ))
}

async fn exiger_type(op: &mut Operation<'_>, type_contrat: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let actif: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM contract_types
          WHERE tenant_id = $1 AND id = $2 AND active)",
    )
    .bind(tenant_id)
    .bind(type_contrat)
    .fetch_one(&mut **op)
    .await?;
    if actif {
        Ok(())
    } else {
        Err(ErreurApi::validation(vec![
            "contract_type_id : Ce type de contrat n'est pas disponible.".into(),
        ]))
    }
}

/// Crée le contrat, et le met en vigueur si la saisie le demande.
pub async fn inserer(
    op: &mut Operation<'_>,
    employe: Uuid,
    contrat: &Contrat,
) -> Result<Uuid, ErreurApi> {
    let acteur = op.acteur;
    exiger_type(op, contrat.contract_type_id).await?;
    let (montant, devise) = contrat.salaire.ok_or_else(|| {
        ErreurApi::validation(vec![
            "base_salary_minor : Indiquez le salaire de base.".into(),
        ])
    })?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO contracts
             (id, tenant_id, employee_id, contract_type_id, start_date, end_date,
              base_salary_minor, currency, weekly_hours, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(employe)
    .bind(contrat.contract_type_id)
    .bind(contrat.start_date)
    .bind(contrat.end_date)
    .bind(montant)
    .bind(devise.code())
    .bind(contrat.weekly_hours)
    .bind(acteur.user_id())
    .execute(&mut **op)
    .await?;
    op.auditer(
        "contract.created",
        "contract",
        Some(id),
        None,
        Some(&json!({
            "employee_id": employe,
            "contract_type_id": contrat.contract_type_id,
            "start_date": contrat.start_date,
            "end_date": contrat.end_date,
            "weekly_hours": contrat.weekly_hours,
        })),
    )
    .await?;
    if contrat.activate {
        mettre_en_vigueur(op, employe, id, contrat.start_date, contrat.end_date).await?;
    }
    Ok(id)
}

async fn mettre_en_vigueur(
    op: &mut Operation<'_>,
    employe: Uuid,
    id: Uuid,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let en_conflit: Option<(NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT start_date, end_date FROM contracts
         WHERE tenant_id = $1 AND employee_id = $2 AND id <> $3
           AND status IN ('active', 'suspended')
           AND daterange(start_date, end_date, '[]') && daterange($4::date, $5::date, '[]')
         ORDER BY start_date LIMIT 1",
    )
    .bind(tenant_id)
    .bind(employe)
    .bind(id)
    .bind(debut)
    .bind(fin)
    .fetch_optional(&mut **op)
    .await?;
    if let Some((debut, fin)) = en_conflit {
        let periode = match fin {
            Some(fin) => format!("du {} au {}", jour(debut), jour(fin)),
            None => format!("depuis le {}, sans date de fin", jour(debut)),
        };
        return Err(ErreurApi::conflit(
            "CONTRACT_OVERLAP",
            format!("Un autre contrat est en vigueur {periode}. Terminez-le d'abord."),
        ));
    }
    sqlx::query(
        "UPDATE contracts SET status = 'active', version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .execute(&mut **op)
    .await
    .map_err(|erreur| {
        ErreurApi::contrainte(
            erreur,
            &[(
                "contracts_sans_chevauchement",
                "CONTRACT_OVERLAP",
                "Un autre contrat est déjà en vigueur sur cette période.",
            )],
        )
    })?;
    op.auditer(
        "contract.activated",
        "contract",
        Some(id),
        Some(&json!({ "status": "draft" })),
        Some(&json!({ "status": "active", "start_date": debut, "end_date": fin })),
    )
    .await
}

/// `POST /staff/employees/{id}/contracts`
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(employe): Identifiant,
    Corps(saisie): Corps<SaisieContrat>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "contract.create")
        .await?;
    saisie.exiger_droits(&mut op).await?;
    let (embauche, statut) = verrouiller_employe(&mut op, employe).await?;
    exiger_en_activite(&statut)?;
    let mut controle = Controle::default();
    let contrat = saisie.valider(&mut controle, "", Some(embauche));
    controle.verifier()?;
    let contrat = contrat.ok_or_else(|| ErreurApi::validation(Vec::new()))?;
    let id = inserer(&mut op, employe, &contrat).await?;
    let contrat = un(&mut op, id).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(contrat)).into_response())
}

#[derive(sqlx::FromRow)]
struct Avant {
    contract_type_id: Uuid,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    weekly_hours: Option<Decimal>,
    status: String,
    version: i64,
}

/// Verrouille l'employé puis le contrat, toujours dans cet ordre.
async fn verrouiller(
    op: &mut Operation<'_>,
    id: Uuid,
) -> Result<(Uuid, NaiveDate, String, Avant), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let absent = || ErreurApi::introuvable("Contrat introuvable.");
    let employe: Uuid =
        sqlx::query_scalar("SELECT employee_id FROM contracts WHERE tenant_id = $1 AND id = $2")
            .bind(tenant_id)
            .bind(id)
            .fetch_optional(&mut **op)
            .await?
            .ok_or_else(absent)?;
    let (embauche, statut) = verrouiller_employe(op, employe).await?;
    let avant: Avant = sqlx::query_as(
        "SELECT contract_type_id, start_date, end_date, weekly_hours, status, version
         FROM contracts WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(absent)?;
    Ok((employe, embauche, statut, avant))
}

fn exiger_brouillon(statut: &str) -> Result<(), ErreurApi> {
    if statut == "draft" {
        return Ok(());
    }
    Err(ErreurApi::conflit(
        "CONTRACT_NOT_DRAFT",
        "Un contrat activé ne se modifie plus. Terminez-le et créez le suivant, ou révisez le salaire.",
    ))
}

#[derive(Debug, Deserialize)]
pub struct ModificationContrat {
    #[serde(flatten)]
    contrat: SaisieContrat,
    version: i64,
}

/// `PUT /staff/contracts/{id}` : brouillon seulement. Sans salaire dans la
/// saisie, le montant en place est gardé : qui ne peut pas le lire ne doit pas
/// l'effacer.
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<ModificationContrat>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "contract.update")
        .await?;
    let (_, embauche, _, avant) = verrouiller(&mut op, id).await?;
    exiger_version(saisie.version, avant.version)?;
    exiger_brouillon(&avant.status)?;
    let mut controle = Controle::default();
    let contrat = saisie.contrat.lire(&mut controle, Some(embauche));
    controle.verifier()?;
    let contrat = contrat.ok_or_else(|| ErreurApi::validation(Vec::new()))?;
    if contrat.contract_type_id != avant.contract_type_id {
        exiger_type(&mut op, contrat.contract_type_id).await?;
    }
    sqlx::query(
        "UPDATE contracts
         SET contract_type_id = $3, start_date = $4, end_date = $5, weekly_hours = $6,
             base_salary_minor = coalesce($7, base_salary_minor),
             currency = coalesce($8, currency), version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(contrat.contract_type_id)
    .bind(contrat.start_date)
    .bind(contrat.end_date)
    .bind(contrat.weekly_hours)
    .bind(contrat.salaire.map(|(montant, _)| montant))
    .bind(contrat.salaire.map(|(_, devise)| devise.code()))
    .execute(&mut *op)
    .await?;
    op.auditer(
        "contract.updated",
        "contract",
        Some(id),
        Some(&json!({
            "contract_type_id": avant.contract_type_id,
            "start_date": avant.start_date,
            "end_date": avant.end_date,
            "weekly_hours": avant.weekly_hours,
        })),
        Some(&json!({
            "contract_type_id": contrat.contract_type_id,
            "start_date": contrat.start_date,
            "end_date": contrat.end_date,
            "weekly_hours": contrat.weekly_hours,
            "salary_entered": contrat.salaire.is_some(),
        })),
    )
    .await?;
    let contrat = un(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(contrat).into_response())
}

#[derive(Debug, Deserialize)]
pub struct VersionLue {
    version: i64,
}

/// `POST /staff/contracts/{id}/activate`
pub async fn activer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<VersionLue>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "contract.update")
        .await?;
    let (employe, embauche, statut, avant) = verrouiller(&mut op, id).await?;
    exiger_version(saisie.version, avant.version)?;
    exiger_brouillon(&avant.status)?;
    exiger_en_activite(&statut)?;
    if avant.start_date < embauche {
        return Err(ErreurApi::regle(
            "CONTRACT_BEFORE_HIRE",
            format!(
                "Ce contrat commence le {}, avant l'embauche ({}).",
                jour(avant.start_date),
                jour(embauche)
            ),
        ));
    }
    mettre_en_vigueur(&mut op, employe, id, avant.start_date, avant.end_date).await?;
    let contrat = un(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(contrat).into_response())
}

#[derive(Debug, Deserialize)]
pub struct FinContrat {
    end_date: Option<NaiveDate>,
    reason: Option<String>,
    version: i64,
}

/// Ce que devient un contrat auquel on fixe une fin.
#[derive(Debug, PartialEq, Eq)]
enum Issue {
    /// Il n'avait pas commencé : il redevient un brouillon, sans effet.
    Annule,
    /// La fin est à venir : le contrat court jusque-là.
    Prevu,
    /// Arrivé au terme prévu, ou rompu avant.
    Fini(&'static str),
}

fn issue(
    debut: NaiveDate,
    terme: Option<NaiveDate>,
    fin: NaiveDate,
    aujourd_hui: NaiveDate,
) -> Issue {
    if debut > aujourd_hui {
        Issue::Annule
    } else if fin > aujourd_hui {
        Issue::Prevu
    } else if terme == Some(fin) {
        Issue::Fini("ended")
    } else {
        Issue::Fini("terminated")
    }
}

/// `POST /staff/contracts/{id}/end`. Une fin atteinte retire les affectations
/// actives, sauf si un autre contrat prend la suite.
pub async fn terminer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<FinContrat>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "contract.update")
        .await?;
    let (employe, _, _, avant) = verrouiller(&mut op, id).await?;
    exiger_version(saisie.version, avant.version)?;
    if !matches!(avant.status.as_str(), "active" | "suspended") {
        return Err(ErreurApi::conflit(
            "CONTRACT_NOT_ACTIVE",
            "Seul un contrat en vigueur peut être terminé.",
        ));
    }
    let aujourd_hui = aujourd_hui(&mut op).await?;
    let mut controle = Controle::default();
    let fin = controle.present("end_date", saisie.end_date, "Indiquez la date de fin.");
    let motif = controle.requis(
        "reason",
        saisie.reason.as_deref(),
        300,
        "Indiquez le motif.",
    );
    controle.verifier()?;
    let fin = fin.unwrap_or(aujourd_hui);
    let issue = issue(avant.start_date, avant.end_date, fin, aujourd_hui);
    if issue != Issue::Annule {
        if fin < avant.start_date {
            return Err(regle_champ(
                "END_BEFORE_START",
                "end_date",
                format!("Le contrat a commencé le {}.", jour(avant.start_date)),
            ));
        }
        if let Some(terme) = avant.end_date
            && fin > terme
        {
            return Err(regle_champ(
                "END_AFTER_TERM",
                "end_date",
                format!(
                    "Le contrat se termine déjà le {}. Pour prolonger, créez le contrat suivant.",
                    jour(terme)
                ),
            ));
        }
    }

    let (statut, date_fin) = match issue {
        Issue::Annule => ("draft", avant.end_date),
        Issue::Prevu => (avant.status.as_str(), Some(fin)),
        Issue::Fini(statut) => (statut, Some(fin)),
    };
    sqlx::query(
        "UPDATE contracts SET status = $3, end_date = $4, end_reason = $5, version = version + 1,
                updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(statut)
    .bind(date_fin)
    .bind(&motif)
    .execute(&mut *op)
    .await?;

    let mut retrait = affectations::Retrait::default();
    if matches!(issue, Issue::Fini(_)) {
        let relais: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM contracts
              WHERE tenant_id = $1 AND employee_id = $2 AND id <> $3 AND status = 'active'
                AND (end_date IS NULL OR end_date >= $4))",
        )
        .bind(acteur.tenant_id())
        .bind(employe)
        .bind(id)
        .bind(aujourd_hui)
        .fetch_one(&mut *op)
        .await?;
        if !relais {
            retrait = affectations::retirer(&mut op, employe, fin).await?;
        }
    }
    let action = if issue == Issue::Prevu {
        "contract.updated"
    } else {
        "contract.ended"
    };
    op.auditer(
        action,
        "contract",
        Some(id),
        Some(&json!({ "status": avant.status, "end_date": avant.end_date })),
        Some(&json!({
            "status": statut,
            "end_date": date_fin,
            "reason": motif,
            "assignments_ended": retrait.pour_audit(),
        })),
    )
    .await?;
    let mut contrat = un(&mut op, id).await?;
    contrat["effects"] = json!({
        "courses_ended": retrait.cours.len(),
        "homerooms_ended": retrait.titulariats.len(),
    });
    op.valider().await?;
    Ok(Json(contrat).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(texte: &str) -> NaiveDate {
        texte.parse().expect("date")
    }

    #[test]
    fn la_situation_depend_du_statut_et_des_dates() {
        let jour = date("2026-12-24");
        let lire =
            |statut, debut, fin: Option<&str>| situation(statut, date(debut), fin.map(date), jour);
        assert_eq!(lire("active", "2026-09-01", None), "in_force");
        assert_eq!(lire("active", "2026-09-01", Some("2026-12-24")), "in_force");
        assert_eq!(lire("active", "2026-09-01", Some("2026-12-23")), "expired");
        assert_eq!(lire("active", "2027-01-04", None), "upcoming");
        assert_eq!(lire("suspended", "2026-09-01", None), "suspended");
        assert_eq!(
            lire("terminated", "2026-09-01", Some("2026-10-01")),
            "ended"
        );
        assert_eq!(lire("draft", "2026-09-01", None), "draft");
    }

    #[test]
    fn la_fin_d_un_contrat_distingue_terme_rupture_prevision_et_annulation() {
        let jour = date("2026-12-24");
        let debut = date("2026-09-01");
        let terme = Some(date("2026-12-20"));
        assert_eq!(
            issue(debut, terme, date("2026-12-20"), jour),
            Issue::Fini("ended")
        );
        assert_eq!(
            issue(debut, terme, date("2026-12-10"), jour),
            Issue::Fini("terminated")
        );
        assert_eq!(issue(debut, None, jour, jour), Issue::Fini("terminated"));
        assert_eq!(issue(debut, None, date("2027-01-31"), jour), Issue::Prevu);
        assert_eq!(issue(date("2027-01-04"), None, jour, jour), Issue::Annule);
    }
}
