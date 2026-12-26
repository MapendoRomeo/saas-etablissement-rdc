//! Lecture et enregistrement du calendrier d'une année (US-06-03).
//!
//! Toute écriture de période passe par [`enregistrer_periodes`], qui contrôle
//! l'état FINAL du calendrier : deux périodes voisines se déplacent donc
//! ensemble, sans étape intermédiaire interdite.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveDate, Utc, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::json;
use socle::{ErreurApi, Operation};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::saisie::{Saisie, date_longue, present};

pub const ANNEE_ABSENTE: &str = "Année scolaire introuvable.";
pub const PERIODE_ABSENTE: &str = "Période introuvable.";

const CONTRAINTES: &[(&str, &str, &str)] = &[
    (
        "academic_periods_sans_chevauchement",
        "PERIOD_OVERLAP",
        "Deux périodes de même niveau ne peuvent pas se chevaucher.",
    ),
    (
        "academic_periods_sequence_unique",
        "PERIOD_SEQUENCE_TAKEN",
        "Une autre période porte déjà ce rang.",
    ),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct Periode {
    pub id: Uuid,
    pub academic_year_id: Uuid,
    pub parent_period_id: Option<Uuid>,
    pub name: String,
    pub sequence: i32,
    pub period_type: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
    pub grading_open_at: Option<DateTime<Utc>>,
    pub grading_close_at: Option<DateTime<Utc>>,
    pub version: i64,
    /// Évaluations rattachées, et parmi elles celles dont les notes ne sont
    /// pas publiées : seulement dans le détail d'une année, pour la direction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evaluation_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unpublished_count: Option<i64>,
}

/// Jours sans période entre deux périodes qui se suivent (BR-ACD-02). Permis, car des
/// vacances en laissent ; signalé, car une évaluation de ces jours n'irait nulle part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Trou {
    pub after: String,
    pub before: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

/// Trous entre périodes de même niveau. Un samedi ou un dimanche n'en est pas un, ni
/// la fin d'un semestre après sa dernière période : ce sont les examens.
fn trous(periodes: &[Periode]) -> Vec<Trou> {
    let mut ordre: Vec<&Periode> = periodes.iter().collect();
    ordre.sort_by_key(|periode| (periode.parent_period_id, periode.start_date));
    let mut trous: Vec<Trou> = ordre
        .windows(2)
        .filter(|paire| paire[0].parent_period_id == paire[1].parent_period_id)
        .filter_map(|paire| {
            let start_date = paire[0].end_date.succ_opt()?;
            let end_date = paire[1].start_date.pred_opt()?;
            let ouvre = start_date
                .iter_days()
                .take_while(|jour| *jour <= end_date)
                .any(|jour| !matches!(jour.weekday(), Weekday::Sat | Weekday::Sun));
            ouvre.then(|| Trou {
                after: paire[0].name.clone(),
                before: paire[1].name.clone(),
                start_date,
                end_date,
            })
        })
        .collect();
    trous.sort_by_key(|trou| trou.start_date);
    trous
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Annee {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
    pub closed_at: Option<DateTime<Utc>>,
    pub version: i64,
    #[sqlx(skip)]
    pub periods: Vec<Periode>,
    #[sqlx(skip)]
    pub gaps: Vec<Trou>,
}

impl Annee {
    /// Champs propres à l'année, pour le journal d'audit.
    pub fn resume(&self) -> serde_json::Value {
        json!({
            "name": self.name,
            "start_date": self.start_date,
            "end_date": self.end_date,
            "status": self.status,
        })
    }

    pub fn exiger_modifiable(&self) -> Result<(), ErreurApi> {
        if matches!(self.status.as_str(), "closed" | "archived") {
            return Err(ErreurApi::conflit(
                "YEAR_CLOSED",
                "Cette année est clôturée. Rouvrez-la, avec un motif, pour la modifier.",
            ));
        }
        Ok(())
    }
}

/// Années de l'établissement, la plus récente d'abord, avec leurs périodes
/// dans l'ordre chronologique (un semestre précède ses périodes).
pub async fn charger_annees(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    annee: Option<Uuid>,
    avec_evaluations: bool,
) -> Result<Vec<Annee>, sqlx::Error> {
    let mut annees: Vec<Annee> = sqlx::query_as(
        "SELECT id, name, start_date, end_date, status, closed_at, version
         FROM academic_years
         WHERE tenant_id = $1 AND ($2::uuid IS NULL OR id = $2)
         ORDER BY start_date DESC, name DESC",
    )
    .bind(tenant_id)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = annees.iter().map(|annee| annee.id).collect();
    let periodes: Vec<Periode> = sqlx::query_as(
        "SELECT p.id, p.academic_year_id, p.parent_period_id, p.name, p.sequence, p.period_type,
                p.start_date, p.end_date, p.status, p.grading_open_at, p.grading_close_at,
                p.version, e.total AS evaluation_count, e.non_publiees AS unpublished_count
         FROM academic_periods p
         LEFT JOIN LATERAL (
             SELECT count(*) AS total, count(*) FILTER (WHERE v.status <> 'published') AS non_publiees
             FROM evaluations v
             WHERE v.tenant_id = p.tenant_id AND v.period_id = p.id
         ) e ON $3
         WHERE p.tenant_id = $1 AND p.academic_year_id = ANY($2)
         ORDER BY p.start_date, p.parent_period_id NULLS FIRST, p.sequence",
    )
    .bind(tenant_id)
    .bind(&ids)
    .bind(avec_evaluations)
    .fetch_all(conn)
    .await?;
    let mut par_annee: HashMap<Uuid, Vec<Periode>> = HashMap::new();
    for periode in periodes {
        par_annee
            .entry(periode.academic_year_id)
            .or_default()
            .push(periode);
    }
    for annee in &mut annees {
        annee.periods = par_annee.remove(&annee.id).unwrap_or_default();
        annee.gaps = trous(&annee.periods);
    }
    Ok(annees)
}

pub async fn charger_annee(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    annee: Uuid,
    avec_evaluations: bool,
) -> Result<Annee, ErreurApi> {
    charger_annees(conn, tenant_id, Some(annee), avec_evaluations)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable(ANNEE_ABSENTE))
}

/// Charge l'année et la verrouille : les écritures d'un même calendrier se
/// suivent, elles ne se croisent pas.
pub async fn verrouiller_annee(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    annee: Uuid,
) -> Result<Annee, ErreurApi> {
    sqlx::query("SELECT 1 FROM academic_years WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
        .bind(tenant_id)
        .bind(annee)
        .execute(&mut *conn)
        .await?;
    charger_annee(conn, tenant_id, annee, false).await
}

/// Période telle que saisie. Avec `id`, elle modifie l'existante ; sans, elle
/// en crée une. `periods` crée des périodes à l'intérieur de celle-ci.
#[derive(Debug, Deserialize)]
pub struct SaisiePeriode {
    pub id: Option<Uuid>,
    pub version: Option<i64>,
    pub parent_period_id: Option<Uuid>,
    pub name: String,
    pub period_type: Option<String>,
    pub sequence: Option<i32>,
    pub start_date: String,
    pub end_date: String,
    #[serde(default, deserialize_with = "present")]
    pub grading_open_at: Option<Option<DateTime<Utc>>>,
    #[serde(default, deserialize_with = "present")]
    pub grading_close_at: Option<Option<DateTime<Utc>>>,
    #[serde(default)]
    pub periods: Vec<SaisiePeriode>,
}

/// Période après enregistrement, avec son état précédent.
struct Voulue {
    /// Préfixe des champs dans les messages (`periods.0.`).
    chemin: String,
    avant: Option<Periode>,
    apres: Periode,
}

impl Voulue {
    fn change(&self) -> bool {
        self.avant.as_ref() != Some(&self.apres)
    }
}

/// Rang suivant parmi les périodes de même niveau de l'année.
struct Rangs {
    racines: i32,
    filles: i32,
}

impl Rangs {
    fn suivant(&mut self, racine: bool) -> i32 {
        let compteur = if racine {
            &mut self.racines
        } else {
            &mut self.filles
        };
        *compteur += 1;
        *compteur
    }
}

struct Preparation<'a> {
    annee: &'a Annee,
    saisie: Saisie,
    rangs: Rangs,
    voulues: Vec<Voulue>,
}

impl Preparation<'_> {
    fn ajouter(
        &mut self,
        saisies: Vec<SaisiePeriode>,
        parent: Option<Uuid>,
        chemin: &str,
        liste: bool,
    ) -> Result<(), ErreurApi> {
        for (rang, periode) in saisies.into_iter().enumerate() {
            let chemin = if liste {
                format!("{chemin}periods.{rang}.")
            } else {
                chemin.to_string()
            };
            self.ajouter_une(periode, parent, chemin)?;
        }
        Ok(())
    }

    fn ajouter_une(
        &mut self,
        saisie: SaisiePeriode,
        parent: Option<Uuid>,
        chemin: String,
    ) -> Result<(), ErreurApi> {
        let avant = match saisie.id {
            None => None,
            Some(id) => {
                let existante = self
                    .annee
                    .periods
                    .iter()
                    .find(|periode| periode.id == id)
                    .cloned()
                    .ok_or_else(|| ErreurApi::introuvable(PERIODE_ABSENTE))?;
                if saisie.version != Some(existante.version) {
                    return Err(ErreurApi::version_perimee());
                }
                Some(existante)
            }
        };
        let parent = parent.or(saisie.parent_period_id);
        if let (Some(existante), Some(parent)) = (&avant, parent)
            && existante.parent_period_id != Some(parent)
        {
            self.saisie.refuser(
                &format!("{chemin}parent_period_id"),
                "Une période ne passe pas d'une partie de l'année à l'autre. Supprimez-la, puis recréez-la.",
            );
        }
        let parent = avant
            .as_ref()
            .map_or(parent, |existante| existante.parent_period_id);

        let nom = self.saisie.texte(
            &format!("{chemin}name"),
            &saisie.name,
            80,
            "Donnez un nom à la période.",
        );
        let type_periode = match (saisie.period_type, &avant, parent) {
            (Some(choisi), _, _) => choisi,
            (None, Some(existante), _) => existante.period_type.clone(),
            (None, None, Some(_)) => "term".to_string(),
            (None, None, None) => String::new(),
        };
        let type_admis = match type_periode.as_str() {
            "term" | "custom" => true,
            "semester" | "trimester" => parent.is_none(),
            _ => false,
        };
        if !type_admis {
            self.saisie.refuser(
                &format!("{chemin}period_type"),
                if parent.is_some() {
                    "Seules des périodes se placent à l'intérieur."
                } else {
                    "Choisissez semestre, trimestre, période ou autre."
                },
            );
        }
        let intervalle = self
            .saisie
            .intervalle(&chemin, &saisie.start_date, &saisie.end_date);
        let ouverture = saisie
            .grading_open_at
            .unwrap_or_else(|| avant.as_ref().and_then(|p| p.grading_open_at));
        let cloture = saisie
            .grading_close_at
            .unwrap_or_else(|| avant.as_ref().and_then(|p| p.grading_close_at));
        if let (Some(ouverture), Some(cloture)) = (ouverture, cloture)
            && ouverture >= cloture
        {
            self.saisie.refuser(
                &format!("{chemin}grading_close_at"),
                "La fin de la saisie des notes doit suivre son début.",
            );
        }
        if saisie
            .sequence
            .is_some_and(|rang| !(1..=99).contains(&rang))
        {
            self.saisie.refuser(
                &format!("{chemin}sequence"),
                "Indiquez un rang entre 1 et 99.",
            );
        }
        let sequence = saisie
            .sequence
            .or(avant.as_ref().map(|p| p.sequence))
            .unwrap_or_else(|| self.rangs.suivant(parent.is_none()));

        let id = avant.as_ref().map_or_else(Uuid::now_v7, |p| p.id);
        // Des dates illisibles sont déjà signalées : inutile d'aller plus loin
        // pour cette période.
        if let Some((debut, fin)) = intervalle {
            self.voulues.push(Voulue {
                chemin: chemin.clone(),
                apres: Periode {
                    id,
                    academic_year_id: self.annee.id,
                    parent_period_id: parent,
                    name: nom,
                    sequence,
                    period_type: type_periode,
                    start_date: debut,
                    end_date: fin,
                    status: avant
                        .as_ref()
                        .map_or_else(|| "planned".to_string(), |p| p.status.clone()),
                    grading_open_at: ouverture,
                    grading_close_at: cloture,
                    version: avant.as_ref().map_or(1, |p| p.version),
                    evaluation_count: None,
                    unpublished_count: None,
                },
                avant,
            });
        }
        if parent.is_some() && !saisie.periods.is_empty() {
            self.saisie.refuser(
                &format!("{chemin}periods"),
                "Une période ne se subdivise pas davantage.",
            );
            return Ok(());
        }
        self.ajouter(saisie.periods, Some(id), &chemin, true)
    }

    /// Contrôle chaque période saisie dans le calendrier final. Renvoie les
    /// chevauchements, qui forment un conflit et non une erreur de saisie.
    fn controler(&mut self) -> Vec<String> {
        let finales: Vec<Periode> = self
            .annee
            .periods
            .iter()
            .filter(|p| !self.voulues.iter().any(|v| v.apres.id == p.id))
            .chain(self.voulues.iter().map(|v| &v.apres))
            .cloned()
            .collect();
        let mut chevauchements = Vec::new();
        for Voulue { chemin, apres, .. } in &self.voulues {
            let champ = |nom: &str| format!("{chemin}{nom}");
            let (debut, fin) = (apres.start_date, apres.end_date);
            if debut < self.annee.start_date {
                self.saisie.refuser(
                    &champ("start_date"),
                    format!(
                        "L'année commence le {}.",
                        date_longue(self.annee.start_date)
                    ),
                );
            }
            if fin > self.annee.end_date {
                self.saisie.refuser(
                    &champ("end_date"),
                    format!(
                        "L'année se termine le {}.",
                        date_longue(self.annee.end_date)
                    ),
                );
            }
            if let Some(id_parent) = apres.parent_period_id {
                match finales.iter().find(|p| p.id == id_parent) {
                    None => self.saisie.refuser(
                        &champ("parent_period_id"),
                        "Cette partie de l'année n'existe pas.",
                    ),
                    Some(parent)
                        if parent.parent_period_id.is_some() || parent.period_type == "term" =>
                    {
                        self.saisie.refuser(
                            &champ("parent_period_id"),
                            "Une période ne se subdivise pas.",
                        );
                    }
                    Some(parent) => {
                        if debut < parent.start_date {
                            self.saisie.refuser(
                                &champ("start_date"),
                                format!(
                                    "« {} » commence le {}.",
                                    parent.name,
                                    date_longue(parent.start_date)
                                ),
                            );
                        }
                        if fin > parent.end_date {
                            self.saisie.refuser(
                                &champ("end_date"),
                                format!(
                                    "« {} » se termine le {}.",
                                    parent.name,
                                    date_longue(parent.end_date)
                                ),
                            );
                        }
                    }
                }
            }
            if apres.period_type == "term"
                && finales.iter().any(|p| p.parent_period_id == Some(apres.id))
            {
                self.saisie.refuser(
                    &champ("period_type"),
                    "Elle contient des périodes : gardez semestre, trimestre ou autre.",
                );
            }
            // Une période intérieure non saisie doit rester dans ses limites.
            for fille in finales.iter().filter(|p| {
                p.parent_period_id == Some(apres.id)
                    && !self.voulues.iter().any(|v| v.apres.id == p.id)
            }) {
                if fille.start_date < debut {
                    self.saisie.refuser(
                        &champ("start_date"),
                        format!(
                            "« {} » commence le {}.",
                            fille.name,
                            date_longue(fille.start_date)
                        ),
                    );
                }
                if fille.end_date > fin {
                    self.saisie.refuser(
                        &champ("end_date"),
                        format!(
                            "« {} » se termine le {}.",
                            fille.name,
                            date_longue(fille.end_date)
                        ),
                    );
                }
            }
            for soeur in finales
                .iter()
                .filter(|p| p.id != apres.id && p.parent_period_id == apres.parent_period_id)
            {
                if soeur.name.to_lowercase() == apres.name.to_lowercase() {
                    self.saisie
                        .refuser(&champ("name"), "Une autre période porte déjà ce nom.");
                }
                if debut <= soeur.end_date && soeur.start_date <= fin {
                    chevauchements.push(format!(
                        "{} : Chevauche « {} », du {} au {}.",
                        champ(if debut < soeur.start_date {
                            "end_date"
                        } else {
                            "start_date"
                        }),
                        soeur.name,
                        date_longue(soeur.start_date),
                        date_longue(soeur.end_date)
                    ));
                }
            }
        }
        chevauchements
    }
}

/// Crée ou modifie des périodes d'une année verrouillée, dans la transaction
/// de l'appelant. `liste` indique que les champs sont cités `periods.0.name`
/// (formulaire d'une année) et non `name` (formulaire d'une période).
/// Renvoie les identifiants saisis, dans l'ordre.
pub async fn enregistrer_periodes(
    op: &mut Operation<'_>,
    annee: &Annee,
    saisies: Vec<SaisiePeriode>,
    liste: bool,
) -> Result<Vec<Uuid>, ErreurApi> {
    let rang_max = |racine: bool| {
        annee
            .periods
            .iter()
            .filter(|p| p.parent_period_id.is_none() == racine)
            .map(|p| p.sequence)
            .max()
            .unwrap_or(0)
    };
    let mut preparation = Preparation {
        annee,
        saisie: Saisie::default(),
        rangs: Rangs {
            racines: rang_max(true),
            filles: rang_max(false),
        },
        voulues: Vec::new(),
    };
    preparation.ajouter(saisies, None, "", liste)?;
    let chevauchements = preparation.controler();
    let Preparation {
        saisie, voulues, ..
    } = preparation;
    saisie.conclure()?;
    if !chevauchements.is_empty() {
        return Err(ErreurApi::conflit(
            "PERIOD_OVERLAP",
            "Deux périodes de même niveau ne peuvent pas se chevaucher.",
        )
        .avec_details(chevauchements));
    }
    let ids = voulues.iter().map(|voulue| voulue.apres.id).collect();
    let changees: Vec<&Voulue> = voulues.iter().filter(|voulue| voulue.change()).collect();
    if let Some(figee) = changees
        .iter()
        .filter_map(|voulue| voulue.avant.as_ref())
        .find(|avant| matches!(avant.status.as_str(), "closed" | "locked"))
    {
        return Err(ErreurApi::conflit(
            "PERIOD_CLOSED",
            format!(
                "« {} » est clôturée. Rouvrez-la, avec un motif, pour la modifier.",
                figee.name
            ),
        ));
    }
    exiger_evaluations_couvertes(op, &changees).await?;

    // Déplacer deux périodes voisines les fait se chevaucher un instant : la
    // contrainte est vérifiée une fois toutes les dates écrites.
    let tenant_id = op.acteur.tenant_id();
    sqlx::query("SET CONSTRAINTS academic_periods_sans_chevauchement DEFERRED")
        .execute(&mut **op)
        .await?;
    let (nouvelles, modifiees): (Vec<&Voulue>, Vec<&Voulue>) = changees
        .into_iter()
        .partition(|voulue| voulue.avant.is_none());
    inserer(op, tenant_id, &nouvelles).await?;
    mettre_a_jour(op, tenant_id, &modifiees).await?;
    sqlx::query("SET CONSTRAINTS academic_periods_sans_chevauchement IMMEDIATE")
        .execute(&mut **op)
        .await
        .map_err(|err| ErreurApi::contrainte(err, CONTRAINTES))?;

    for voulue in &nouvelles {
        op.auditer(
            "period.created",
            "academic_period",
            Some(voulue.apres.id),
            None,
            Some(&json!(voulue.apres)),
        )
        .await?;
    }
    for voulue in &modifiees {
        op.auditer(
            "period.updated",
            "academic_period",
            Some(voulue.apres.id),
            voulue.avant.as_ref().map(|avant| json!(avant)).as_ref(),
            Some(&json!(voulue.apres)),
        )
        .await?;
    }
    Ok(ids)
}

/// Une évaluation déjà créée garde sa date : elle doit rester dans sa période.
async fn exiger_evaluations_couvertes(
    conn: &mut PgConnection,
    changees: &[&Voulue],
) -> Result<(), ErreurApi> {
    let deplacees: Vec<&Voulue> = changees
        .iter()
        .copied()
        .filter(|voulue| {
            voulue.avant.as_ref().is_some_and(|avant| {
                avant.start_date != voulue.apres.start_date
                    || avant.end_date != voulue.apres.end_date
            })
        })
        .collect();
    if deplacees.is_empty() {
        return Ok(());
    }
    let dehors: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT p.id, count(*)
         FROM unnest($1::uuid[], $2::date[], $3::date[]) AS p(id, debut, fin)
         JOIN evaluations e
           ON e.tenant_id = current_setting('app.tenant_id')::uuid AND e.period_id = p.id
          AND (e.evaluation_date < p.debut OR e.evaluation_date > p.fin)
         GROUP BY p.id",
    )
    .bind(deplacees.iter().map(|v| v.apres.id).collect::<Vec<_>>())
    .bind(
        deplacees
            .iter()
            .map(|v| v.apres.start_date)
            .collect::<Vec<_>>(),
    )
    .bind(
        deplacees
            .iter()
            .map(|v| v.apres.end_date)
            .collect::<Vec<_>>(),
    )
    .fetch_all(conn)
    .await?;
    if dehors.is_empty() {
        return Ok(());
    }
    let details = deplacees
        .iter()
        .filter_map(|voulue| {
            let (_, nombre) = dehors.iter().find(|(id, _)| *id == voulue.apres.id)?;
            Some(format!(
                "{}start_date : {} hors de ces dates.",
                voulue.chemin,
                if *nombre == 1 {
                    "Une évaluation de cette période serait".to_string()
                } else {
                    format!("{nombre} évaluations de cette période seraient")
                }
            ))
        })
        .collect();
    Err(ErreurApi::conflit(
        "EVALUATIONS_OUTSIDE_PERIOD",
        "Des évaluations existent déjà en dehors de ces dates.",
    )
    .avec_details(details))
}

async fn inserer(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    nouvelles: &[&Voulue],
) -> Result<(), ErreurApi> {
    let Some(premiere) = nouvelles.first() else {
        return Ok(());
    };
    let periodes = || nouvelles.iter().map(|voulue| &voulue.apres);
    sqlx::query(
        "INSERT INTO academic_periods
             (id, tenant_id, academic_year_id, parent_period_id, name, sequence, period_type,
              start_date, end_date, grading_open_at, grading_close_at)
         SELECT p.id, $1, $2, p.parent, p.nom, p.rang, p.type, p.debut, p.fin, p.ouverture,
                p.cloture
         FROM unnest($3::uuid[], $4::uuid[], $5::text[], $6::int[], $7::text[], $8::date[],
                     $9::date[], $10::timestamptz[], $11::timestamptz[])
              AS p(id, parent, nom, rang, type, debut, fin, ouverture, cloture)",
    )
    .bind(tenant_id)
    .bind(premiere.apres.academic_year_id)
    .bind(periodes().map(|p| p.id).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.parent_period_id).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.name.clone()).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.sequence).collect::<Vec<_>>())
    .bind(
        periodes()
            .map(|p| p.period_type.clone())
            .collect::<Vec<_>>(),
    )
    .bind(periodes().map(|p| p.start_date).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.end_date).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.grading_open_at).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.grading_close_at).collect::<Vec<_>>())
    .execute(conn)
    .await
    .map_err(|err| ErreurApi::contrainte(err, CONTRAINTES))?;
    Ok(())
}

async fn mettre_a_jour(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    modifiees: &[&Voulue],
) -> Result<(), ErreurApi> {
    if modifiees.is_empty() {
        return Ok(());
    }
    let periodes = || modifiees.iter().map(|voulue| &voulue.apres);
    let ecriture = sqlx::query(
        "UPDATE academic_periods c
         SET name = p.nom, sequence = p.rang, period_type = p.type, start_date = p.debut,
             end_date = p.fin, grading_open_at = p.ouverture, grading_close_at = p.cloture,
             updated_at = now(), version = c.version + 1
         FROM unnest($2::uuid[], $3::bigint[], $4::text[], $5::int[], $6::text[], $7::date[],
                     $8::date[], $9::timestamptz[], $10::timestamptz[])
              AS p(id, version, nom, rang, type, debut, fin, ouverture, cloture)
         WHERE c.tenant_id = $1 AND c.id = p.id AND c.version = p.version",
    )
    .bind(tenant_id)
    .bind(periodes().map(|p| p.id).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.version).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.name.clone()).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.sequence).collect::<Vec<_>>())
    .bind(
        periodes()
            .map(|p| p.period_type.clone())
            .collect::<Vec<_>>(),
    )
    .bind(periodes().map(|p| p.start_date).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.end_date).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.grading_open_at).collect::<Vec<_>>())
    .bind(periodes().map(|p| p.grading_close_at).collect::<Vec<_>>())
    .execute(conn)
    .await
    .map_err(|err| ErreurApi::contrainte(err, CONTRAINTES))?;
    if ecriture.rows_affected() != modifiees.len() as u64 {
        return Err(ErreurApi::version_perimee());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(mois: u32, jour: u32) -> NaiveDate {
        let annee = if mois > 7 { 2026 } else { 2027 };
        NaiveDate::from_ymd_opt(annee, mois, jour).expect("date")
    }

    fn periode(nom: &str, parent: Option<Uuid>, debut: NaiveDate, fin: NaiveDate) -> Periode {
        Periode {
            id: Uuid::now_v7(),
            academic_year_id: Uuid::nil(),
            parent_period_id: parent,
            name: nom.to_string(),
            sequence: 1,
            period_type: "term".to_string(),
            start_date: debut,
            end_date: fin,
            status: "planned".to_string(),
            grading_open_at: None,
            grading_close_at: None,
            version: 1,
            evaluation_count: None,
            unpublished_count: None,
        }
    }

    #[test]
    fn un_trou_entre_deux_periodes_se_voit_pas_un_week_end_ni_les_examens() {
        let t1 = periode("1er trimestre", None, jour(9, 7), jour(12, 18));
        let t2 = periode("2e trimestre", None, jour(1, 5), jour(3, 26));
        // Le 27 et le 28 mars 2027 sont un samedi et un dimanche.
        let t3 = periode("3e trimestre", None, jour(3, 29), jour(7, 2));
        // La 2e période finit avant le trimestre : la suite est aux examens.
        let p1 = periode("1re période", Some(t1.id), jour(9, 7), jour(10, 16));
        let p2 = periode("2e période", Some(t1.id), jour(10, 21), jour(12, 4));
        let vus: Vec<_> = trous(&[t3, p2, t1, p1, t2])
            .into_iter()
            .map(|trou| (trou.after, trou.before, trou.start_date, trou.end_date))
            .collect();
        assert_eq!(
            vus,
            [
                (
                    "1re période".to_string(),
                    "2e période".to_string(),
                    jour(10, 17),
                    jour(10, 20)
                ),
                (
                    "1er trimestre".to_string(),
                    "2e trimestre".to_string(),
                    jour(12, 19),
                    jour(1, 4)
                ),
            ]
        );
        assert!(trous(&[]).is_empty());
    }
}
