//! Facturation des frais (US-13-02) : aperçu, création et émission, pour un
//! élève, une classe ou un grade.
//!
//! Un frais n'est facturé qu'une fois par élève et par année, sauf si la
//! facture a été annulée, ou refaite après un avoir total. L'inscription est verrouillée avant de lire les
//! factures existantes : deux facturations simultanées se suivent, la seconde
//! ne trouve plus rien à créer.

use std::collections::{BTreeMap, HashMap, HashSet};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{Datelike, NaiveDate};
use kernel::Devise;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::notifier::{Notification, comptes_des_tuteurs};
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Perimetre, Resultat};
use uuid::Uuid;

use crate::calcul::{Echeance, Ligne, Remise, ValeurRemise, appliquer_remises, echeancier};
use crate::commun::{Annee, annee, aujourdhui, consomme_ses_remises, devise, nom_personne};
use crate::{factures, reglages};

/// Au-delà, la facturation se fait par grade ou par classe.
const ELEVES_MAX: usize = 1_000;

#[derive(Debug, Clone, Copy)]
enum Cible {
    Classe(Uuid),
    Grade(Uuid),
    Eleve(Uuid),
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct Inscrit {
    inscription: Uuid,
    eleve: Uuid,
    matricule: String,
    nom: String,
    classe: Uuid,
    classe_nom: String,
    niveau: String,
    grade: Uuid,
    section: Option<Uuid>,
    campus: Option<Uuid>,
    categorie: Option<Uuid>,
}

#[derive(Debug, sqlx::FromRow)]
struct FraisAFacturer {
    id: Uuid,
    version: i64,
    name: String,
    amount_minor: i64,
    currency: String,
}

#[derive(Debug, sqlx::FromRow)]
struct Critere {
    fee_id: Uuid,
    class_id: Option<Uuid>,
    level_code: Option<String>,
    grade_id: Option<Uuid>,
    section_id: Option<Uuid>,
    student_category_id: Option<Uuid>,
    campus_id: Option<Uuid>,
}

impl Critere {
    fn concerne(&self, inscrit: &Inscrit) -> bool {
        self.class_id.is_none_or(|id| id == inscrit.classe)
            && self
                .level_code
                .as_ref()
                .is_none_or(|niveau| *niveau == inscrit.niveau)
            && self.grade_id.is_none_or(|id| id == inscrit.grade)
            && self.section_id.is_none_or(|id| Some(id) == inscrit.section)
            && self
                .student_category_id
                .is_none_or(|id| Some(id) == inscrit.categorie)
            && self.campus_id.is_none_or(|id| Some(id) == inscrit.campus)
    }
}

#[derive(Debug, sqlx::FromRow)]
struct DejaFacture {
    student_id: Uuid,
    fee_id: Uuid,
    invoice_id: Uuid,
    number: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct RemiseApprouvee {
    id: Uuid,
    student_id: Uuid,
    fee_id: Option<Uuid>,
    percentage: Option<Decimal>,
    amount_minor: Option<i64>,
    currency: Option<String>,
    deduit: i64,
}

/// Facture à créer pour un élève, dans une seule devise.
#[derive(Debug)]
struct Projet {
    devise: Devise,
    lignes: Vec<Ligne>,
    echeances: Vec<Echeance>,
    echeance_finale: NaiveDate,
}

impl Projet {
    fn brut(&self) -> i64 {
        self.lignes.iter().map(|ligne| ligne.brut).sum()
    }

    fn total(&self) -> i64 {
        self.lignes.iter().map(Ligne::net).sum()
    }

    fn json(&self) -> Value {
        json!({
            "currency": self.devise,
            "subtotal_minor": self.brut(),
            "discount_minor": self.brut() - self.total(),
            "total_minor": self.total(),
            "due_date": self.echeance_finale,
            "lines": self.lignes.iter().map(|ligne| json!({
                "fee_id": ligne.frais,
                "description": ligne.libelle,
                "quantity": 1,
                "unit_amount_minor": ligne.brut,
                "discount_minor": ligne.remise(),
                "total_minor": ligne.net(),
                "due_date": ligne.echeance,
            })).collect::<Vec<_>>(),
            "installments": self.echeances.iter().enumerate().map(|(rang, echeance)| json!({
                "sequence": rang + 1,
                "label": echeance.libelle,
                "due_date": echeance.date,
                "amount_minor": echeance.montant,
            })).collect::<Vec<_>>(),
        })
    }
}

#[derive(Debug)]
struct PlanEleve {
    inscrit: Inscrit,
    projets: Vec<Projet>,
    deja: Vec<Value>,
}

impl PlanEleve {
    fn statut(&self) -> &'static str {
        if !self.projets.is_empty() {
            "to_invoice"
        } else if !self.deja.is_empty() {
            "up_to_date"
        } else {
            "no_fee"
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotalAttendu {
    currency: Devise,
    invoice_count: i64,
    total_minor: i64,
}

struct Plan {
    annee: Annee,
    intitule: String,
    eleves: Vec<PlanEleve>,
}

impl Plan {
    fn totaux(&self) -> Vec<TotalAttendu> {
        [Devise::Usd, Devise::Cdf]
            .into_iter()
            .filter_map(|devise| {
                let projets: Vec<&Projet> = self
                    .eleves
                    .iter()
                    .flat_map(|eleve| &eleve.projets)
                    .filter(|projet| projet.devise == devise)
                    .collect();
                (!projets.is_empty()).then(|| TotalAttendu {
                    currency: devise,
                    invoice_count: i64::try_from(projets.len()).unwrap_or(i64::MAX),
                    total_minor: projets.iter().map(|projet| projet.total()).sum(),
                })
            })
            .collect()
    }

    fn compter(&self, statut: &str) -> usize {
        self.eleves
            .iter()
            .filter(|eleve| eleve.statut() == statut)
            .count()
    }

    fn resume(&self) -> Value {
        json!({
            "year": self.annee.json(),
            "scope_label": self.intitule,
            "student_count": self.eleves.len(),
            "to_invoice_count": self.compter("to_invoice"),
            "up_to_date_count": self.compter("up_to_date"),
            "no_fee_count": self.compter("no_fee"),
            "totals": self.totaux(),
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Demande {
    year_id: Option<Uuid>,
    class_id: Option<Uuid>,
    grade_id: Option<Uuid>,
    student_id: Option<Uuid>,
    /// À défaut : tous les frais obligatoires applicables.
    fee_ids: Option<Vec<Uuid>>,
    /// Émet les factures créées (défaut du lot) ; sinon elles restent en
    /// brouillon.
    issue: Option<bool>,
    /// Totaux de l'aperçu accepté : s'ils ont changé, rien n'est créé.
    expected_totals: Option<Vec<TotalAttendu>>,
    /// Refait une facture soldée par avoir : celles qu'un avoir a entièrement
    /// soldées ne comptent plus comme « déjà facturées ». Jamais lu dans une requête.
    #[serde(skip)]
    refaite: bool,
}

impl Demande {
    fn cible(&self) -> Result<Cible, ErreurApi> {
        match (self.class_id, self.grade_id, self.student_id) {
            (Some(classe), None, None) => Ok(Cible::Classe(classe)),
            (None, Some(grade), None) => Ok(Cible::Grade(grade)),
            (None, None, Some(eleve)) => Ok(Cible::Eleve(eleve)),
            _ => Err(ErreurApi::validation(vec![
                "class_id : choisissez une classe, un grade ou un élève.".into(),
            ])),
        }
    }
}

/// Vérifie que la cible existe et entre dans le périmètre ; renvoie son nom.
async fn nommer_cible(
    op: &mut Operation<'_>,
    perimetre: &Perimetre,
    annee: &Annee,
    cible: Cible,
) -> Result<String, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (nom, visible, absent): (Option<String>, bool, &'static str) = match cible {
        Cible::Classe(id) => (
            sqlx::query_scalar(
                "SELECT display_name FROM classes
                 WHERE tenant_id = $1 AND id = $2 AND academic_year_id = $3",
            )
            .bind(tenant_id)
            .bind(id)
            .bind(annee.id)
            .fetch_optional(&mut **op)
            .await?,
            perimetre.couvre_classe(id),
            "Classe introuvable.",
        ),
        Cible::Grade(id) => (
            sqlx::query_scalar("SELECT name FROM grades WHERE tenant_id = $1 AND id = $2")
                .bind(tenant_id)
                .bind(id)
                .fetch_optional(&mut **op)
                .await?,
            // La liste des inscrits est limitée aux classes visibles.
            true,
            "Grade introuvable.",
        ),
        Cible::Eleve(id) => (
            sqlx::query_scalar(concat!(
                "SELECT ",
                nom_personne!(),
                " FROM students s
                  JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
                  WHERE s.tenant_id = $1 AND s.id = $2 AND s.status <> 'archived'"
            ))
            .bind(tenant_id)
            .bind(id)
            .fetch_optional(&mut **op)
            .await?,
            perimetre.couvre_eleve(op, tenant_id, id).await?,
            "Élève introuvable.",
        ),
    };
    nom.filter(|_| visible)
        .ok_or_else(|| ErreurApi::introuvable(absent))
}

/// Calcule les factures à créer. Avec `verrouiller`, les inscriptions sont
/// verrouillées avant la lecture des classes, des factures et des remises déjà
/// consommées.
async fn planifier(
    op: &mut Operation<'_>,
    demande: &Demande,
    emission: NaiveDate,
    verrouiller: bool,
) -> Result<Plan, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let cible = demande.cible()?;
    let annee = annee(op, demande.year_id).await?;
    annee.exiger_ouverte()?;
    let perimetre = op.perimetre("invoice.create").await?;
    let intitule = nommer_cible(op, &perimetre, &annee, cible).await?;
    let (classe, grade, eleve) = match cible {
        Cible::Classe(id) => (Some(id), None, None),
        Cible::Grade(id) => (None, Some(id), None),
        Cible::Eleve(id) => (None, None, Some(id)),
    };
    let verrouillees: Option<Vec<Uuid>> = if verrouiller {
        // Avant de lire la classe : un élève qui en change pendant ce temps est
        // facturé dans la nouvelle. `NO KEY` ne bloque pas les présences ni les
        // notes en cours de saisie.
        let ids = sqlx::query_scalar(
            "SELECT e.id FROM enrollments e
             WHERE e.tenant_id = $1 AND e.academic_year_id = $2 AND e.status = 'active'
               AND ($3::uuid IS NULL OR e.class_id = $3)
               AND ($4::uuid IS NULL OR e.class_id = ANY (ARRAY(
                       SELECT id FROM classes WHERE tenant_id = $1 AND grade_id = $4)))
               AND ($5::uuid IS NULL OR e.student_id = $5) AND ($6 OR e.class_id = ANY($7))
             ORDER BY e.id FOR NO KEY UPDATE",
        )
        .bind(tenant_id)
        .bind(annee.id)
        .bind(classe)
        .bind(grade)
        .bind(eleve)
        .bind(perimetre.complet)
        .bind(perimetre.classes_visibles())
        .fetch_all(&mut **op)
        .await?;
        Some(ids)
    } else {
        None
    };
    let inscrits: Vec<Inscrit> = sqlx::query_as(concat!(
        "SELECT e.id AS inscription, e.student_id AS eleve, s.matricule, ",
        nom_personne!(),
        " AS nom, c.id AS classe, c.display_name AS classe_nom, l.level_code AS niveau,
            c.grade_id AS grade, c.section_id AS section, c.campus_id AS campus,
            s.category_id AS categorie
         FROM enrollments e
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE e.tenant_id = $1 AND e.academic_year_id = $2 AND e.status = 'active'
           AND s.status <> 'archived'
           AND ($3::uuid IS NULL OR e.class_id = $3) AND ($4::uuid IS NULL OR c.grade_id = $4)
           AND ($5::uuid IS NULL OR e.student_id = $5) AND ($6 OR e.class_id = ANY($7))
           AND ($8::uuid[] IS NULL OR e.id = ANY($8))
         ORDER BY c.display_name, p.search_name, e.id"
    ))
    .bind(tenant_id)
    .bind(annee.id)
    .bind(classe)
    .bind(grade)
    .bind(eleve)
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .bind(verrouillees)
    .fetch_all(&mut **op)
    .await?;
    if inscrits.is_empty() && eleve.is_some() {
        return Err(ErreurApi::regle(
            "NO_ACTIVE_ENROLLMENT",
            format!(
                "Cet élève n'a pas d'inscription active pour l'année {}.",
                annee.nom
            ),
        ));
    }
    if inscrits.len() > ELEVES_MAX {
        return Err(ErreurApi::regle(
            "BATCH_TOO_LARGE",
            format!("Facturez {ELEVES_MAX} élèves au plus à la fois : procédez classe par classe."),
        ));
    }
    if verrouiller {
        // Un frais modifié pendant la facturation mêlerait le montant d'une
        // version aux échéances d'une autre : la modification attend.
        sqlx::query(
            "SELECT id FROM fees WHERE tenant_id = $1 AND academic_year_id = $2
             ORDER BY id FOR SHARE",
        )
        .bind(tenant_id)
        .bind(annee.id)
        .execute(&mut **op)
        .await?;
    }
    let sources = Sources::charger(op, &annee, demande, &inscrits).await?;
    let eleves = inscrits
        .into_iter()
        .map(|inscrit| sources.projeter(inscrit, emission))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Plan {
        annee,
        intitule,
        eleves,
    })
}

/// Données de tarification lues en une fois pour tout le lot.
struct Sources {
    frais: Vec<FraisAFacturer>,
    criteres: HashMap<Uuid, Vec<Critere>>,
    echeances: HashMap<Uuid, Vec<Echeance>>,
    deja: HashMap<Uuid, Vec<DejaFacture>>,
    remises: HashMap<Uuid, Vec<RemiseApprouvee>>,
}

fn grouper<T>(lignes: Vec<T>, cle: impl Fn(&T) -> Uuid) -> HashMap<Uuid, Vec<T>> {
    let mut groupes: HashMap<Uuid, Vec<T>> = HashMap::new();
    for ligne in lignes {
        groupes.entry(cle(&ligne)).or_default().push(ligne);
    }
    groupes
}

impl Sources {
    async fn charger(
        op: &mut Operation<'_>,
        annee: &Annee,
        demande: &Demande,
        inscrits: &[Inscrit],
    ) -> Result<Self, ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        let choisis = demande.fee_ids.as_deref();
        let frais: Vec<FraisAFacturer> = sqlx::query_as(
            "SELECT id, version, name, amount_minor, currency FROM fees
             WHERE tenant_id = $1 AND academic_year_id = $2 AND active
               AND CASE WHEN $3::uuid[] IS NULL THEN mandatory ELSE id = ANY($3) END
             ORDER BY mandatory DESC, name, id",
        )
        .bind(tenant_id)
        .bind(annee.id)
        .bind(choisis)
        .fetch_all(&mut **op)
        .await?;
        if let Some(choisis) = choisis {
            let distincts: HashSet<&Uuid> = choisis.iter().collect();
            if distincts.is_empty() || distincts.len() != frais.len() {
                return Err(ErreurApi::validation(vec![
                    "fee_ids : un frais choisi n'existe pas, est archivé ou concerne une autre année.".into(),
                ]));
            }
        }
        let frais_ids: Vec<Uuid> = frais.iter().map(|f| f.id).collect();
        let eleves: Vec<Uuid> = inscrits.iter().map(|inscrit| inscrit.eleve).collect();
        let criteres: Vec<Critere> = sqlx::query_as(
            "SELECT fee_id, class_id, level_code, grade_id, section_id, student_category_id, campus_id
             FROM fee_applicabilities WHERE tenant_id = $1 AND fee_id = ANY($2)",
        )
        .bind(tenant_id)
        .bind(&frais_ids)
        .fetch_all(&mut **op)
        .await?;
        let tranches: Vec<(Uuid, String, NaiveDate, i64)> = sqlx::query_as(
            "SELECT fee_id, label, due_date, amount_minor FROM fee_installments
             WHERE tenant_id = $1 AND fee_id = ANY($2) ORDER BY fee_id, sequence",
        )
        .bind(tenant_id)
        .bind(&frais_ids)
        .fetch_all(&mut **op)
        .await?;
        let mut echeances: HashMap<Uuid, Vec<Echeance>> = HashMap::new();
        for (frais, libelle, date, montant) in tranches {
            echeances.entry(frais).or_default().push(Echeance {
                libelle,
                date,
                montant,
            });
        }
        let deja: Vec<DejaFacture> = sqlx::query_as(
            "SELECT i.student_id, l.fee_id, i.id AS invoice_id, i.number
             FROM invoices i
             JOIN invoice_lines l ON l.tenant_id = i.tenant_id AND l.invoice_id = i.id
             WHERE i.tenant_id = $1 AND i.academic_year_id = $2 AND i.status <> 'void'
               AND i.student_id = ANY($3) AND l.fee_id = ANY($4)
               AND NOT ($5 AND i.credited_minor > 0 AND i.credited_minor = i.total_minor)",
        )
        .bind(tenant_id)
        .bind(annee.id)
        .bind(&eleves)
        .bind(&frais_ids)
        .bind(demande.refaite)
        .fetch_all(&mut **op)
        .await?;
        let remises: Vec<RemiseApprouvee> = sqlx::query_as(concat!(
            "SELECT d.id, d.student_id, d.fee_id, d.percentage, d.amount_minor, d.currency,
                    coalesce((SELECT sum(a.amount_minor) FROM invoice_line_discounts a
                                JOIN invoices i ON i.tenant_id = a.tenant_id AND i.id = a.invoice_id
                               WHERE a.tenant_id = d.tenant_id AND a.discount_id = d.id
                                 AND ",
            consomme_ses_remises!(),
            "), 0)::bigint AS deduit
             FROM discounts d
             WHERE d.tenant_id = $1 AND d.academic_year_id = $2 AND d.status = 'approved'
               AND d.student_id = ANY($3)
             ORDER BY d.decided_at, d.id"
        ))
        .bind(tenant_id)
        .bind(annee.id)
        .bind(&eleves)
        .fetch_all(&mut **op)
        .await?;
        Ok(Self {
            frais,
            criteres: grouper(criteres, |critere| critere.fee_id),
            echeances,
            deja: grouper(deja, |ligne| ligne.student_id),
            remises: grouper(remises, |remise| remise.student_id),
        })
    }

    fn projeter(&self, inscrit: Inscrit, emission: NaiveDate) -> Result<PlanEleve, ErreurApi> {
        let deja = self
            .deja
            .get(&inscrit.eleve)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut deja_factures = Vec::new();
        let mut par_devise: BTreeMap<&'static str, (Devise, Vec<Ligne>)> = BTreeMap::new();
        for frais in &self.frais {
            // Sans critère, un frais concerne tout l'établissement.
            let applicable = self
                .criteres
                .get(&frais.id)
                .is_none_or(|criteres| criteres.iter().any(|critere| critere.concerne(&inscrit)));
            if let Some(facture) = deja.iter().find(|ligne| ligne.fee_id == frais.id) {
                deja_factures.push(json!({
                    "fee_id": frais.id, "name": frais.name,
                    "invoice_id": facture.invoice_id, "number": facture.number,
                }));
            } else if applicable {
                let devise = devise(&frais.currency)?;
                par_devise
                    .entry(devise.code())
                    .or_insert_with(|| (devise, Vec::new()))
                    .1
                    .push(Ligne::nouvelle(
                        frais.id,
                        frais.version,
                        &frais.name,
                        frais.amount_minor,
                    ));
            }
        }
        let remises = self
            .remises
            .get(&inscrit.eleve)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|remise| {
                let valeur = match (remise.percentage, remise.amount_minor, &remise.currency) {
                    (Some(taux), _, _) => ValeurRemise::Pourcentage(taux),
                    (None, Some(montant), Some(monnaie)) => ValeurRemise::Fixe {
                        devise: monnaie.parse().ok()?,
                        reste: (montant - remise.deduit).max(0),
                    },
                    _ => return None,
                };
                Some(Remise {
                    id: remise.id,
                    frais: remise.fee_id,
                    valeur,
                })
            })
            .collect::<Vec<_>>();
        let projets = par_devise
            .into_values()
            // USD d'abord, comme partout dans l'application.
            .rev()
            .map(|(devise, mut lignes)| {
                appliquer_remises(devise, &mut lignes, &remises);
                let entrees: Vec<(i64, &[Echeance])> = lignes
                    .iter()
                    .map(|ligne| {
                        let modele = self.echeances.get(&ligne.frais);
                        (ligne.net(), modele.map(Vec::as_slice).unwrap_or_default())
                    })
                    .collect();
                let echeances = echeancier(&entrees, emission);
                let echeance_finale = echeances.last().map_or(emission, |e| e.date);
                for ligne in &mut lignes {
                    // Une ligne entièrement remise suit la facture : elle n'a
                    // rien à payer après elle.
                    let derniere = self.echeances.get(&ligne.frais).and_then(|e| e.last());
                    ligne.echeance = Some(derniere.map_or(echeance_finale, |e| {
                        e.date.max(emission).min(echeance_finale)
                    }));
                }
                Projet {
                    devise,
                    lignes,
                    echeances,
                    echeance_finale,
                }
            })
            .collect();
        Ok(PlanEleve {
            inscrit,
            projets,
            deja: deja_factures,
        })
    }
}

/// Colonnes envoyées en une requête par table (`unnest`), quel que soit le
/// nombre de factures du lot.
#[derive(Default)]
struct ColonnesLignes {
    id: Vec<Uuid>,
    facture: Vec<Uuid>,
    frais: Vec<Uuid>,
    version: Vec<i64>,
    libelle: Vec<String>,
    brut: Vec<i64>,
    remise: Vec<i64>,
    echeance: Vec<Option<NaiveDate>>,
}

#[derive(Default)]
struct ColonnesTraces {
    facture: Vec<Uuid>,
    ligne: Vec<Uuid>,
    remise: Vec<Uuid>,
    montant: Vec<i64>,
}

#[derive(Default)]
struct ColonnesEcheances {
    facture: Vec<Uuid>,
    rang: Vec<i32>,
    libelle: Vec<String>,
    date: Vec<NaiveDate>,
    montant: Vec<i64>,
}

/// Écrit les factures d'un plan en brouillon ; renvoie leurs identifiants dans
/// l'ordre du plan.
async fn enregistrer(op: &mut Operation<'_>, plan: &Plan) -> Result<Vec<Uuid>, ErreurApi> {
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let mut ids = Vec::new();
    let mut audits = Vec::new();
    let (mut eleves, mut inscriptions, mut devises) = (Vec::new(), Vec::new(), Vec::new());
    let (mut bruts, mut remises, mut echeances) = (Vec::new(), Vec::new(), Vec::new());
    let mut lignes = ColonnesLignes::default();
    let mut traces = ColonnesTraces::default();
    let mut tranches = ColonnesEcheances::default();
    for eleve in &plan.eleves {
        for projet in &eleve.projets {
            let id = Uuid::now_v7();
            ids.push(id);
            eleves.push(eleve.inscrit.eleve);
            inscriptions.push(eleve.inscrit.inscription);
            devises.push(projet.devise.code().to_string());
            bruts.push(projet.brut());
            remises.push(projet.brut() - projet.total());
            echeances.push(projet.echeance_finale);
            for ligne in &projet.lignes {
                let ligne_id = Uuid::now_v7();
                lignes.id.push(ligne_id);
                lignes.facture.push(id);
                lignes.frais.push(ligne.frais);
                lignes.version.push(ligne.version);
                lignes.libelle.push(ligne.libelle.clone());
                lignes.brut.push(ligne.brut);
                lignes.remise.push(ligne.remise());
                lignes.echeance.push(ligne.echeance);
                for (remise, montant) in &ligne.remises {
                    traces.facture.push(id);
                    traces.ligne.push(ligne_id);
                    traces.remise.push(*remise);
                    traces.montant.push(*montant);
                }
            }
            for (rang, echeance) in projet.echeances.iter().enumerate() {
                tranches.facture.push(id);
                tranches
                    .rang
                    .push(i32::try_from(rang + 1).unwrap_or(i32::MAX));
                tranches.libelle.push(echeance.libelle.clone());
                tranches.date.push(echeance.date);
                tranches.montant.push(echeance.montant);
            }
            audits.push((
                id,
                json!({
                    "student_id": eleve.inscrit.eleve,
                    "academic_year_id": plan.annee.id,
                    "currency": projet.devise,
                    "total_minor": projet.total(),
                    "discount_minor": projet.brut() - projet.total(),
                    "fee_ids": projet.lignes.iter().map(|ligne| ligne.frais).collect::<Vec<_>>(),
                }),
            ));
        }
    }
    if ids.is_empty() {
        return Ok(ids);
    }
    sqlx::query(
        "INSERT INTO invoices
             (id, tenant_id, academic_year_id, student_id, enrollment_id, currency,
              subtotal_minor, discount_minor, total_minor, due_date, created_by)
         SELECT v.id, $1, $2, v.eleve, v.inscription, v.devise, v.brut, v.remise,
                v.brut - v.remise, v.echeance, $3
         FROM unnest($4::uuid[], $5::uuid[], $6::uuid[], $7::text[], $8::bigint[], $9::bigint[],
                     $10::date[]) AS v(id, eleve, inscription, devise, brut, remise, echeance)",
    )
    .bind(tenant_id)
    .bind(plan.annee.id)
    .bind(auteur)
    .bind(&ids)
    .bind(&eleves)
    .bind(&inscriptions)
    .bind(&devises)
    .bind(&bruts)
    .bind(&remises)
    .bind(&echeances)
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "INSERT INTO invoice_lines
             (id, tenant_id, invoice_id, fee_id, fee_version, description, unit_amount_minor,
              discount_minor, total_minor, due_date)
         SELECT v.id, $1, v.facture, v.frais, v.version, v.libelle, v.brut, v.remise,
                v.brut - v.remise, v.echeance
         FROM unnest($2::uuid[], $3::uuid[], $4::uuid[], $5::bigint[], $6::text[], $7::bigint[],
                     $8::bigint[], $9::date[])
              AS v(id, facture, frais, version, libelle, brut, remise, echeance)",
    )
    .bind(tenant_id)
    .bind(&lignes.id)
    .bind(&lignes.facture)
    .bind(&lignes.frais)
    .bind(&lignes.version)
    .bind(&lignes.libelle)
    .bind(&lignes.brut)
    .bind(&lignes.remise)
    .bind(&lignes.echeance)
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "INSERT INTO invoice_line_discounts
             (id, tenant_id, invoice_id, invoice_line_id, discount_id, amount_minor)
         SELECT gen_random_uuid(), $1, v.facture, v.ligne, v.remise, v.montant
         FROM unnest($2::uuid[], $3::uuid[], $4::uuid[], $5::bigint[])
              AS v(facture, ligne, remise, montant)",
    )
    .bind(tenant_id)
    .bind(&traces.facture)
    .bind(&traces.ligne)
    .bind(&traces.remise)
    .bind(&traces.montant)
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "INSERT INTO invoice_installments
             (id, tenant_id, invoice_id, sequence, label, due_date, amount_minor)
         SELECT gen_random_uuid(), $1, v.facture, v.rang, v.libelle, v.echeance, v.montant
         FROM unnest($2::uuid[], $3::int[], $4::text[], $5::date[], $6::bigint[])
              AS v(facture, rang, libelle, echeance, montant)",
    )
    .bind(tenant_id)
    .bind(&tranches.facture)
    .bind(&tranches.rang)
    .bind(&tranches.libelle)
    .bind(&tranches.date)
    .bind(&tranches.montant)
    .execute(&mut **op)
    .await?;
    for (id, donnees) in &audits {
        op.auditer("invoice.created", "invoice", Some(*id), None, Some(donnees))
            .await?;
    }
    Ok(ids)
}

/// Émettre demande `invoice.update` pour la classe de chaque facture : le rôle
/// qui permet de la créer peut porter sur d'autres classes.
async fn exiger_emission(op: &mut Operation<'_>, factures: &[Uuid]) -> Result<(), ErreurApi> {
    let perimetre = op.perimetre("invoice.update").await?;
    if perimetre.complet {
        return Ok(());
    }
    let tenant_id = op.acteur.tenant_id();
    let hors_portee: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM invoices i
           JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
          WHERE i.tenant_id = $1 AND i.id = ANY($2) AND e.class_id <> ALL($3))",
    )
    .bind(tenant_id)
    .bind(factures)
    .bind(perimetre.classes_visibles())
    .fetch_one(&mut **op)
    .await?;
    if hors_portee {
        return Err(ErreurApi::interdit());
    }
    Ok(())
}

/// Émet des brouillons, dans l'ordre donné : numéro sans trou, dates figées,
/// audit, puis avis aux familles. Une facture sans rien à payer est soldée.
pub async fn emettre(
    op: &mut Operation<'_>,
    factures: &[Uuid],
    jour: NaiveDate,
) -> Result<Vec<(Uuid, String)>, ErreurApi> {
    if factures.is_empty() {
        return Ok(Vec::new());
    }
    exiger_emission(op, factures).await?;
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let mentions = reglages::mentions(op).await?;
    // Une échéance ne précède pas l'émission (brouillon émis plus tard).
    for requete in [
        "UPDATE invoice_installments SET due_date = $3
          WHERE tenant_id = $1 AND invoice_id = ANY($2) AND due_date < $3",
        "UPDATE invoice_lines SET due_date = $3
          WHERE tenant_id = $1 AND invoice_id = ANY($2) AND due_date < $3",
    ] {
        sqlx::query(requete)
            .bind(tenant_id)
            .bind(factures)
            .bind(jour)
            .execute(&mut **op)
            .await?;
    }
    let emises: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
        "WITH numeros AS (
             SELECT v.id, v.rang, prochain_numero($1, 'invoice', $3) AS numero
             FROM unnest($2::uuid[]) WITH ORDINALITY AS v(id, rang) ORDER BY v.rang)
         UPDATE invoices i
            SET status = CASE WHEN i.total_minor = 0 THEN 'paid' ELSE 'issued' END,
                number = n.numero, issue_date = $4, due_date = greatest(i.due_date, $4),
                issued_by = $5, mentions = $6, updated_at = now(), version = i.version + 1
           FROM numeros n
          WHERE i.tenant_id = $1 AND i.id = n.id AND i.status = 'draft'
        RETURNING i.id, i.number, i.student_id",
    )
    .bind(tenant_id)
    .bind(factures)
    .bind(jour.year())
    .bind(jour)
    .bind(auteur)
    .bind(mentions)
    .fetch_all(&mut **op)
    .await?;
    if emises.len() != factures.len() {
        // Un numéro attribué sans facture ferait un trou : tout est annulé.
        return Err(ErreurApi::conflit(
            "INVOICE_NOT_DRAFT",
            "Cette facture n'est plus un brouillon. Rechargez la page.",
        ));
    }
    for (id, numero, _) in &emises {
        op.auditer(
            "invoice.issued",
            "invoice",
            Some(*id),
            Some(&json!({ "status": "draft" })),
            Some(&json!({ "number": numero, "issue_date": jour })),
        )
        .await?;
    }
    let eleves: Vec<Uuid> = emises.iter().map(|(_, _, eleve)| *eleve).collect();
    // Le compte de l'élève n'est pas prévenu : son rôle n'ouvre pas les factures.
    let tuteurs: Vec<Uuid> = comptes_des_tuteurs(&mut *op, tenant_id, &eleves)
        .await?
        .into_iter()
        .map(|(compte, _)| compte)
        .collect();
    // Un lot n'envoie qu'un avis par compte, même pour une fratrie.
    let (lien, donnees) = match emises.as_slice() {
        [(id, numero, eleve)] => (
            format!("/famille/{eleve}?onglet=paiements"),
            json!({ "invoice_id": id, "number": numero, "student_id": eleve }),
        ),
        _ => ("/famille".to_string(), json!({})),
    };
    op.notifier(
        &tuteurs,
        &Notification {
            type_code: "invoice.issued",
            titre: "Nouvelle facture",
            corps: "Une facture de frais scolaires a été émise. Ouvrez l'application pour voir le \
                    détail et les échéances.",
            lien: Some(&lien),
            donnees,
        },
    )
    .await?;
    Ok(emises
        .into_iter()
        .map(|(id, numero, _)| (id, numero))
        .collect())
}

/// Aperçu sans écriture : ce qui serait facturé, élève par élève.
pub async fn apercu(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(demande): Corps<Demande>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.create").await?;
    let jour = aujourdhui(&mut op).await?;
    let plan = planifier(&mut op, &demande, jour, false).await?;
    op.valider().await?;
    let mut corps = plan.resume();
    corps["students"] = plan
        .eleves
        .iter()
        .map(|eleve| {
            json!({
                "enrollment_id": eleve.inscrit.inscription,
                "student": {
                    "id": eleve.inscrit.eleve, "matricule": eleve.inscrit.matricule,
                    "display_name": eleve.inscrit.nom,
                },
                "class": { "id": eleve.inscrit.classe, "display_name": eleve.inscrit.classe_nom },
                "status": eleve.statut(),
                "invoices": eleve.projets.iter().map(Projet::json).collect::<Vec<_>>(),
                "already_invoiced": eleve.deja,
            })
        })
        .collect();
    Ok(Json(corps).into_response())
}

/// Facturation en lot. Relancer la même demande ne crée aucun doublon.
pub async fn facturer_lot(
    acteur: Acteur,
    State(etat): State<AppState>,
    cle: CleIdempotence,
    Corps(demande): Corps<Demande>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.create").await?;
    let emettre_factures = demande.issue.unwrap_or(true);
    if emettre_factures {
        op.exiger("invoice.update")?;
    }
    if let Some(reponse) = op
        .reprendre("finance.invoice_batch", &cle, &demande)
        .await?
    {
        return Ok(reponse);
    }
    let jour = aujourdhui(&mut op).await?;
    let plan = planifier(&mut op, &demande, jour, true).await?;
    let totaux = plan.totaux();
    if demande
        .expected_totals
        .as_ref()
        .is_some_and(|attendus| !memes_totaux(attendus, &totaux))
    {
        return Err(ErreurApi::conflit(
            "PREVIEW_STALE",
            "Les frais, les remises ou les inscriptions ont changé depuis l'aperçu. Relancez l'aperçu.",
        )
        .avec_donnees(json!({ "totals": totaux })));
    }
    let ids = enregistrer(&mut op, &plan).await?;
    let numeros: HashMap<Uuid, String> = if emettre_factures {
        emettre(&mut op, &ids, jour).await?.into_iter().collect()
    } else {
        HashMap::new()
    };
    let factures: Vec<Value> = plan
        .eleves
        .iter()
        .flat_map(|eleve| eleve.projets.iter().map(move |projet| (eleve, projet)))
        .zip(&ids)
        .map(|((eleve, projet), id)| {
            json!({
                "id": id,
                "number": numeros.get(id),
                "student": {
                    "id": eleve.inscrit.eleve, "matricule": eleve.inscrit.matricule,
                    "display_name": eleve.inscrit.nom,
                },
                "class": { "id": eleve.inscrit.classe, "display_name": eleve.inscrit.classe_nom },
                "currency": projet.devise,
                "total_minor": projet.total(),
            })
        })
        .collect();
    let mut corps = plan.resume();
    corps["created_count"] = json!(factures.len());
    corps["issued"] = json!(emettre_factures);
    corps["invoices"] = json!(factures);
    let statut = if ids.is_empty() {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let reponse = op
        .memoriser("finance.invoice_batch", &cle, statut, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

fn memes_totaux(attendus: &[TotalAttendu], calcules: &[TotalAttendu]) -> bool {
    attendus.len() == calcules.len() && calcules.iter().all(|total| attendus.contains(total))
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SaisieFacture {
    student_id: Uuid,
    year_id: Option<Uuid>,
    fee_ids: Option<Vec<Uuid>>,
    /// Nécessaire si les frais à facturer mêlent USD et CDF.
    currency: Option<Devise>,
    #[serde(default)]
    issue: bool,
}

/// Facture d'un élève, en brouillon sauf demande contraire.
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    cle: CleIdempotence,
    Corps(saisie): Corps<SaisieFacture>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.create").await?;
    if saisie.issue {
        op.exiger("invoice.update")?;
    }
    if let Some(reponse) = op.reprendre("finance.invoice", &cle, &saisie).await? {
        return Ok(reponse);
    }
    let demande = Demande {
        year_id: saisie.year_id,
        student_id: Some(saisie.student_id),
        fee_ids: saisie.fee_ids.clone(),
        ..Demande::default()
    };
    let jour = aujourdhui(&mut op).await?;
    let ids = creer_une(&mut op, &demande, saisie.currency, jour).await?;
    if saisie.issue {
        emettre(&mut op, &ids, jour).await?;
    }
    let corps = factures::detail(&mut op, ids[0], &Perimetre::tout(), jour).await?;
    let reponse = op
        .memoriser("finance.invoice", &cle, StatusCode::CREATED, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

/// Refait une facture qu'un avoir a entièrement soldée : mêmes frais, au tarif
/// du jour, en brouillon. Sans cela, un avoir total établi par erreur, qui ne se
/// reprend pas, empêcherait pour toujours de réclamer ces frais. La facturation
/// ordinaire, elle, ne les réclame jamais d'elle-même.
pub async fn refaire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    cle: CleIdempotence,
) -> Resultat {
    const PORTEE: &str = "finance.invoice_rebill";
    let mut op = acteur.ouvrir(&etat, "invoice.create").await?;
    let saisie = json!({ "invoice_id": id });
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &saisie).await? {
        return Ok(reponse);
    }
    let perimetre = op.perimetre("invoice.create").await?;
    let soldee = factures::verrouiller(&mut op, id, &perimetre).await?;
    if soldee.credited_minor == 0 || soldee.credited_minor < soldee.total_minor {
        return Err(ErreurApi::conflit(
            "INVOICE_NOT_CREDITED",
            "Cette facture n'est pas entièrement soldée par avoir : ses frais restent facturés.",
        ));
    }
    let (eleve, annee, frais): (Uuid, Uuid, Vec<Uuid>) = sqlx::query_as(
        "SELECT i.student_id, i.academic_year_id,
                ARRAY(SELECT DISTINCT l.fee_id FROM invoice_lines l
                       WHERE l.tenant_id = i.tenant_id AND l.invoice_id = i.id
                         AND l.fee_id IS NOT NULL)
         FROM invoices i WHERE i.tenant_id = $1 AND i.id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    let demande = Demande {
        year_id: Some(annee),
        student_id: Some(eleve),
        fee_ids: Some(frais),
        refaite: true,
        ..Demande::default()
    };
    let jour = aujourdhui(&mut op).await?;
    let ids = creer_une(&mut op, &demande, None, jour).await?;
    let corps = factures::detail(&mut op, ids[0], &Perimetre::tout(), jour).await?;
    let reponse = op
        .memoriser(PORTEE, &cle, StatusCode::CREATED, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

/// Enregistre la facture d'un élève, en brouillon : un seul projet, donc une
/// seule devise.
async fn creer_une(
    op: &mut Operation<'_>,
    demande: &Demande,
    devise: Option<Devise>,
    jour: NaiveDate,
) -> Result<Vec<Uuid>, ErreurApi> {
    let mut plan = planifier(op, demande, jour, true).await?;
    let Some(eleve) = plan.eleves.first_mut() else {
        return Err(ErreurApi::introuvable("Élève introuvable."));
    };
    if let Some(devise) = devise {
        eleve.projets.retain(|projet| projet.devise == devise);
    }
    match eleve.projets.len() {
        0 if !eleve.deja.is_empty() => {
            return Err(ErreurApi::conflit(
                "ALREADY_INVOICED",
                "Ces frais sont déjà facturés à cet élève pour cette année.",
            )
            .avec_donnees(json!({ "already_invoiced": eleve.deja })));
        }
        0 => {
            return Err(ErreurApi::regle(
                "NO_APPLICABLE_FEE",
                "Aucun frais ne s'applique à cet élève. Vérifiez la grille des frais.",
            ));
        }
        1 => {}
        _ => {
            return Err(ErreurApi::regle(
                "MIXED_CURRENCIES",
                "Ces frais mêlent dollars et francs : créez une facture par devise.",
            ));
        }
    }
    enregistrer(op, &plan).await
}
