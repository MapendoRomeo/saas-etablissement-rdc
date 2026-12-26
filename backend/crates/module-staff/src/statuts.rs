//! Congé, suspension, fin de collaboration, reprise et archivage (US-08-05).
//!
//! L'aperçu (`status-impact`) et le changement calculent les mêmes effets avec
//! la même fonction : ce que l'écran annonce est ce qui sera fait. L'accès est
//! coupé dans la transaction, l'historique est conservé.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{self, Compte};
use crate::affectations::{self, Retrait, Touchee, identifiants};
use crate::avis;
use crate::commun::{
    Controle, Filtres, Identifiant, aujourd_hui, exiger_partout, exiger_version, jour, partout,
};
use crate::employes::fiche;
use crate::remplacements::{self, Ligne};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Statut {
    Actif,
    Conge,
    Suspendu,
    Termine,
    Archive,
}

impl Statut {
    fn lire(code: &str) -> Option<Self> {
        Some(match code {
            "active" => Self::Actif,
            "on_leave" => Self::Conge,
            "suspended" => Self::Suspendu,
            "terminated" => Self::Termine,
            "archived" => Self::Archive,
            _ => return None,
        })
    }

    const fn code(self) -> &'static str {
        match self {
            Self::Actif => "active",
            Self::Conge => "on_leave",
            Self::Suspendu => "suspended",
            Self::Termine => "terminated",
            Self::Archive => "archived",
        }
    }

    const fn libelle(self) -> &'static str {
        match self {
            Self::Actif => "actif",
            Self::Conge => "en congé",
            Self::Suspendu => "suspendu",
            Self::Termine => "parti",
            Self::Archive => "archivé",
        }
    }

    const fn en_activite(self) -> bool {
        matches!(self, Self::Actif | Self::Conge)
    }

    /// Statut du profil enseignant correspondant.
    const fn enseignant(self) -> &'static str {
        match self {
            Self::Actif | Self::Conge => "active",
            Self::Suspendu | Self::Termine => "inactive",
            Self::Archive => "archived",
        }
    }
}

/// Permission exigée par une transition, `None` si elle n'existe pas. Un congé
/// est un acte de gestion ; suspendre, terminer, reprendre ou archiver relève
/// de la direction.
fn permission_requise(de: Statut, vers: Statut) -> Option<&'static str> {
    use Statut::{Actif, Archive, Conge, Suspendu, Termine};
    match (de, vers) {
        (Actif, Conge) | (Conge, Actif) => Some("employee.update"),
        (Actif | Conge, Suspendu)
        | (Suspendu | Termine, Actif)
        | (Actif | Conge | Suspendu, Termine)
        | (Termine, Archive)
        | (Archive, Termine) => Some("employee.archive"),
        _ => None,
    }
}

#[derive(sqlx::FromRow)]
struct Dossier {
    id: Uuid,
    person_id: Uuid,
    user_id: Option<Uuid>,
    status: String,
    hire_date: NaiveDate,
    version: i64,
}

impl Dossier {
    fn statut(&self) -> Result<Statut, ErreurApi> {
        Statut::lire(&self.status).ok_or_else(|| ErreurApi::interne(&"statut d'employé inconnu"))
    }
}

async fn dossier(op: &mut Operation<'_>, id: Uuid) -> Result<Dossier, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let dossier: Dossier = sqlx::query_as(
        "SELECT e.id, e.person_id, p.user_id, e.status, e.hire_date,
                e.version + p.version AS version
         FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE e.tenant_id = $1 AND e.id = $2
         FOR UPDATE OF e, p",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Employé introuvable."))?;
    // Attend les affectations en cours d'écriture, qui tiennent ce profil en
    // partage : elles seront vues, donc retirées.
    sqlx::query("SELECT id FROM teachers WHERE tenant_id = $1 AND employee_id = $2 FOR UPDATE")
        .bind(tenant_id)
        .bind(id)
        .execute(&mut **op)
        .await?;
    Ok(dossier)
}

#[derive(Debug, sqlx::FromRow)]
struct ContratTouche {
    id: Uuid,
    type_name: String,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
}

/// Effets d'une transition, calculés avant toute écriture.
struct Effets {
    de: Statut,
    vers: Statut,
    affectations: Retrait,
    contrats: Vec<ContratTouche>,
    compte: Option<Compte>,
    /// Remplacements qui s'arrêtent : ceux qu'il assure s'il s'en va, ceux où on le
    /// remplace s'il reprend son service.
    remplacements: Vec<Ligne>,
}

impl Effets {
    async fn calculer(
        op: &mut Operation<'_>,
        dossier: &Dossier,
        vers: Statut,
        aujourd_hui: NaiveDate,
    ) -> Result<Self, ErreurApi> {
        let de = dossier.statut()?;
        let tenant_id = op.acteur.tenant_id();
        let mut affectations = affectations::en_cours(op, dossier.id).await?;
        let concernes = remplacements::de_l_employe(op, dossier.id, aujourd_hui).await?;
        let remplacements = match vers {
            // Un cours qu'il ne tient plus ne lui revient pas : les élèves gardent alors leur
            // remplaçant jusqu'au bout.
            Statut::Actif => concernes
                .subis
                .into_iter()
                .filter(|ligne| affectations.contient(ligne.class_id, ligne.subject_id))
                .collect(),
            Statut::Suspendu | Statut::Termine => concernes.assures,
            Statut::Conge | Statut::Archive => Vec::new(),
        };
        if matches!((de, vers), (Statut::Suspendu, Statut::Actif)) {
            affectations
                .cours
                .retain(|cours| cours.status == "suspended");
            affectations.titulariats.clear();
        } else if vers == Statut::Suspendu {
            affectations
                .cours
                .retain(|cours| cours.status != "suspended");
        } else if vers != Statut::Termine {
            affectations = Retrait::default();
        }
        let statuts: &[&str] = match (de, vers) {
            (_, Statut::Suspendu) => &["active"],
            (Statut::Suspendu, Statut::Actif) => &["suspended"],
            (Statut::Archive, _) => &[],
            (_, Statut::Termine) => &["active", "suspended"],
            _ => &[],
        };
        let contrats: Vec<ContratTouche> = sqlx::query_as(
            "SELECT c.id, y.name AS type_name, c.start_date, c.end_date
             FROM contracts c
             JOIN contract_types y ON y.tenant_id = c.tenant_id AND y.id = c.contract_type_id
             WHERE c.tenant_id = $1 AND c.employee_id = $2 AND c.status = ANY($3)
             ORDER BY c.start_date",
        )
        .bind(tenant_id)
        .bind(dossier.id)
        .bind(statuts)
        .fetch_all(&mut **op)
        .await?;
        let compte = acces::compte_de(op, dossier.person_id).await?;
        Ok(Self {
            de,
            vers,
            affectations,
            contrats,
            compte,
            remplacements,
        })
    }

    /// Le changement coupe-t-il l'accès du compte ?
    fn coupe_l_acces(&self) -> bool {
        self.de.en_activite() && matches!(self.vers, Statut::Suspendu | Statut::Termine)
            || (self.de == Statut::Suspendu && self.vers == Statut::Termine)
    }

    fn rouvre_l_activite(&self) -> bool {
        self.vers == Statut::Actif && !self.de.en_activite()
    }

    fn effet_cours(&self, cours: &Touchee) -> &'static str {
        match self.vers {
            // Prévu, il n'a rien à suspendre : le changement est annulé, sinon il prendrait
            // le cours à sa date sans pouvoir l'ouvrir.
            Statut::Suspendu if cours.status == "active" => "suspended",
            Statut::Actif if cours.restorable => "restored",
            _ => "ended",
        }
    }

    fn en_json(
        &self,
        contrats_visibles: bool,
        compte_visible: bool,
        aujourd_hui: NaiveDate,
    ) -> Value {
        let cours: Vec<Value> = self
            .affectations
            .cours
            .iter()
            .map(|cours| {
                let mut valeur = cours.en_json();
                valeur["effect"] = json!(self.effet_cours(cours));
                valeur
            })
            .collect();
        let titulariats: Vec<Value> = self
            .affectations
            .titulariats
            .iter()
            .map(|classe| {
                let mut valeur = classe.en_json();
                valeur["effect"] = json!("ended");
                valeur
            })
            .collect();
        let mut valeur = json!({
            "from": self.de.code(),
            "to": self.vers.code(),
            "courses": cours,
            "homerooms": titulariats,
            "replacements": self
                .remplacements
                .iter()
                .map(|ligne| ligne.en_json(aujourd_hui))
                .collect::<Vec<_>>(),
            "contract_count": self.contrats.len(),
            "account": self.compte.as_ref().map(|compte| {
                let effet = if self.coupe_l_acces() && compte.est_actif() {
                    "blocked"
                } else if self.rouvre_l_activite() && compte.statut == "suspended" {
                    "restorable"
                } else {
                    "none"
                };
                let mut valeur = json!({
                    "effect": effet,
                    "active_sessions": compte.sessions,
                    "pending_invitations_sent": compte.invitations,
                    "is_family": compte.famille,
                    "can_keep_family_access": compte.est_familial(),
                });
                if compte_visible {
                    valeur["email"] = json!(compte.email);
                }
                valeur
            }),
        });
        if contrats_visibles {
            valeur["contracts"] = self
                .contrats
                .iter()
                .map(|contrat| {
                    json!({
                        "id": contrat.id,
                        "contract_type": contrat.type_name,
                        "start_date": contrat.start_date,
                        "end_date": contrat.end_date,
                        "effect": match self.vers {
                            Statut::Suspendu => "suspended",
                            Statut::Actif => "restored",
                            _ => "ended",
                        },
                    })
                })
                .collect();
        }
        valeur
    }
}

fn transition(de: Statut, vers: Statut) -> Result<&'static str, ErreurApi> {
    permission_requise(de, vers).ok_or_else(|| {
        ErreurApi::conflit(
            "INVALID_TRANSITION",
            if de == vers {
                format!("Cet employé est déjà {}.", de.libelle())
            } else {
                format!(
                    "Un employé {} ne peut pas devenir {}.",
                    de.libelle(),
                    vers.libelle()
                )
            },
        )
    })
}

fn statut_demande(code: Option<&str>) -> Result<Statut, ErreurApi> {
    code.and_then(Statut::lire)
        .ok_or_else(|| ErreurApi::validation(vec!["status : Choisissez un statut.".into()]))
}

const GESTION: [&str; 2] = ["employee.update", "employee.archive"];

async fn ouvrir_gestion<'a>(
    acteur: &'a Acteur,
    etat: &'a AppState,
) -> Result<Operation<'a>, ErreurApi> {
    let mut op = acteur.ouvrir_avec_une(etat, &GESTION).await?;
    for permission in GESTION {
        if partout(&mut op, permission).await? {
            return Ok(op);
        }
    }
    Err(ErreurApi::interdit())
}

#[derive(Debug, Deserialize)]
pub struct StatutVise {
    status: Option<String>,
}

/// `GET /staff/employees/{id}/status-impact?status=` : ce que le changement
/// retirera, à montrer avant confirmation.
pub async fn prevoir(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(vise): Filtres<StatutVise>,
) -> Resultat {
    let mut op = ouvrir_gestion(&acteur, &etat).await?;
    let vers = statut_demande(vise.status.as_deref())?;
    let dossier = dossier(&mut op, id).await?;
    exiger_partout(&mut op, transition(dossier.statut()?, vers)?).await?;
    let jour = aujourd_hui(&mut op).await?;
    let effets = Effets::calculer(&mut op, &dossier, vers, jour).await?;
    let contrats = partout(&mut op, "contract.read").await?;
    let corps = effets.en_json(contrats, op.peut("user.read"), jour);
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ActionCompte {
    /// Suspendre l'accès (défaut d'une suspension ou d'un départ).
    Block,
    /// Laisser le compte en l'état.
    Keep,
    /// Rouvrir un accès suspendu, lors d'une reprise.
    Restore,
}

#[derive(Debug, Deserialize)]
pub struct Changement {
    status: Option<String>,
    reason: Option<String>,
    effective_date: Option<NaiveDate>,
    account_action: Option<ActionCompte>,
    version: i64,
}

/// `POST /staff/employees/{id}/status`
pub async fn changer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Changement>,
) -> Resultat {
    let mut op = ouvrir_gestion(&acteur, &etat).await?;
    let vers = statut_demande(saisie.status.as_deref())?;
    let dossier = dossier(&mut op, id).await?;
    let de = dossier.statut()?;
    exiger_partout(&mut op, transition(de, vers)?).await?;
    exiger_version(saisie.version, dossier.version)?;
    if dossier.user_id == Some(acteur.user_id()) && !vers.en_activite() {
        return Err(ErreurApi::conflit(
            "SELF_STATUS_CHANGE",
            "Vous ne pouvez pas suspendre, terminer ou archiver votre propre fiche.",
        ));
    }

    let aujourd_hui = aujourd_hui(&mut op).await?;
    let mut controle = Controle::default();
    let motif = controle.libre("reason", saisie.reason.as_deref(), 500);
    if motif.is_none()
        && matches!(vers, Statut::Suspendu | Statut::Termine)
        && de != Statut::Archive
    {
        controle.refuser("reason", "Indiquez le motif.");
    }
    let effet = saisie.effective_date.unwrap_or(aujourd_hui);
    if effet > aujourd_hui {
        controle.refuser(
            "effective_date",
            "Le changement s'applique tout de suite : choisissez aujourd'hui ou une date passée.",
        );
    } else if effet < dossier.hire_date {
        controle.refuser(
            "effective_date",
            &format!("La date suit l'embauche ({}).", jour(dossier.hire_date)),
        );
    }
    controle.verifier()?;

    let effets = Effets::calculer(&mut op, &dossier, vers, aujourd_hui).await?;
    let acces_retire = appliquer_acces(&mut op, &effets, saisie.account_action).await?;
    appliquer_affectations(&mut op, &effets, effet).await?;
    remplacements::arreter(&mut op, &effets.remplacements, aujourd_hui, true).await?;
    let repris = effets
        .affectations
        .cours
        .iter()
        .any(|cours| cours.restorable);
    if vers == Statut::Actif && repris {
        avis::prevenir(
            &mut op,
            dossier.person_id,
            "Vos cours vous sont de nouveau confiés.",
            None,
        )
        .await?;
    }
    appliquer_contrats(&mut op, &effets, effet, motif.as_deref()).await?;
    let tenant_id = acteur.tenant_id();
    sqlx::query(
        "UPDATE teachers SET status = $3, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND employee_id = $2 AND status <> $3",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(vers.enseignant())
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE employees
         SET status = $3, status_reason = $4, version = version + 1, updated_at = now(),
             end_date = CASE WHEN $3 = 'terminated' THEN coalesce(end_date, $5)
                             WHEN $3 = 'archived' THEN end_date END
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(vers.code())
    .bind(&motif)
    .bind(effet)
    .execute(&mut *op)
    .await?;

    let mut resume = effets.en_json(true, false, aujourd_hui);
    resume["account_effect"] = json!(acces_retire.effet);
    resume["sessions_revoked"] = json!(acces_retire.sessions);
    let mut apres = resume.clone();
    apres["status"] = json!(vers.code());
    apres["reason"] = json!(motif);
    apres["effective_date"] = json!(effet);
    op.auditer(
        if vers == Statut::Archive {
            "employee.archived"
        } else {
            "employee.status_changed"
        },
        "employee",
        Some(id),
        Some(&json!({ "status": de.code() })),
        Some(&apres),
    )
    .await?;
    if !partout(&mut op, "contract.read").await?
        && let Some(objet) = resume.as_object_mut()
    {
        objet.remove("contracts");
    }
    let mut corps = if partout(&mut op, "employee.read").await? {
        fiche(&mut op, id).await?
    } else {
        json!({ "id": id, "status": vers.code() })
    };
    corps["effects"] = resume;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

struct AccesRetire {
    effet: &'static str,
    sessions: usize,
}

/// Applique l'effet sur le compte. Couper ou rouvrir un accès exige aussi la
/// permission correspondante sur les utilisateurs.
async fn appliquer_acces(
    op: &mut Operation<'_>,
    effets: &Effets,
    action: Option<ActionCompte>,
) -> Result<AccesRetire, ErreurApi> {
    let inchange = AccesRetire {
        effet: "none",
        sessions: 0,
    };
    let Some(compte) = &effets.compte else {
        return Ok(inchange);
    };
    if effets.coupe_l_acces() {
        if !compte.est_actif() {
            return Ok(inchange);
        }
        if action == Some(ActionCompte::Keep) {
            if compte.est_familial() {
                return Ok(AccesRetire {
                    effet: "kept",
                    sessions: 0,
                });
            }
            return Err(ErreurApi::regle(
                "ACCOUNT_HAS_STAFF_ROLES",
                "L'accès famille ne peut être gardé qu'après retrait des rôles professionnels de ce compte.",
            ));
        }
        if !partout(op, "user.disable").await? {
            return Err(ErreurApi::nouvelle(
                axum::http::StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "Cet employé a un compte de connexion : il faut aussi la permission de désactiver un utilisateur.",
            ));
        }
        let motif = if effets.vers == Statut::Suspendu {
            "employee_suspended"
        } else {
            "employee_terminated"
        };
        let sessions = acces::bloquer(op, compte, motif).await?;
        return Ok(AccesRetire {
            effet: "blocked",
            sessions,
        });
    }
    if effets.rouvre_l_activite() && action == Some(ActionCompte::Restore) {
        exiger_partout(op, "user.update").await?;
        if acces::retablir(op, compte).await? {
            return Ok(AccesRetire {
                effet: "restored",
                sessions: 0,
            });
        }
    }
    Ok(inchange)
}

async fn appliquer_affectations(
    op: &mut Operation<'_>,
    effets: &Effets,
    effet: NaiveDate,
) -> Result<(), ErreurApi> {
    let cours = &effets.affectations.cours;
    match effets.vers {
        Statut::Suspendu => {
            affectations::changer_cours(op, &identifiants(cours), "suspended", None).await?;
        }
        Statut::Actif => {
            let (repris, perdus): (Vec<&Touchee>, Vec<&Touchee>) =
                cours.iter().partition(|cours| cours.restorable);
            let ids = |liste: Vec<&Touchee>| -> Vec<Uuid> {
                liste.iter().map(|cours| cours.id).collect()
            };
            affectations::changer_cours(op, &ids(repris), "active", None).await?;
            affectations::changer_cours(op, &ids(perdus), "ended", Some(effet)).await?;
        }
        _ => {
            affectations::changer_cours(op, &identifiants(cours), "ended", Some(effet)).await?;
        }
    }
    affectations::terminer_titulariats(op, &identifiants(&effets.affectations.titulariats), effet)
        .await
}

/// Un contrat qui n'a pas commencé redevient un brouillon ; les autres sont
/// suspendus, repris ou fermés à la date d'effet, sans dépasser leur terme.
async fn appliquer_contrats(
    op: &mut Operation<'_>,
    effets: &Effets,
    effet: NaiveDate,
    motif: Option<&str>,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ids: Vec<Uuid> = effets.contrats.iter().map(|contrat| contrat.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    match effets.vers {
        Statut::Suspendu | Statut::Actif => {
            sqlx::query(
                "UPDATE contracts SET status = $3, version = version + 1, updated_at = now()
                 WHERE tenant_id = $1 AND id = ANY($2)",
            )
            .bind(tenant_id)
            .bind(&ids)
            .bind(effets.vers.code())
            .execute(&mut **op)
            .await?;
        }
        _ => {
            sqlx::query(
                "UPDATE contracts
                 SET status = CASE WHEN start_date > $3 THEN 'draft'
                                   WHEN end_date <= $3 THEN 'ended' ELSE 'terminated' END,
                     end_date = CASE WHEN start_date > $3 THEN end_date
                                     ELSE least(end_date, $3) END,
                     end_reason = $4, version = version + 1, updated_at = now()
                 WHERE tenant_id = $1 AND id = ANY($2)",
            )
            .bind(tenant_id)
            .bind(&ids)
            .bind(effet)
            .bind(motif)
            .execute(&mut **op)
            .await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seules_les_transitions_prevues_existent() {
        use Statut::{Actif, Archive, Conge, Suspendu, Termine};
        assert_eq!(permission_requise(Actif, Conge), Some("employee.update"));
        assert_eq!(
            permission_requise(Conge, Suspendu),
            Some("employee.archive")
        );
        assert_eq!(
            permission_requise(Suspendu, Termine),
            Some("employee.archive")
        );
        assert_eq!(permission_requise(Termine, Actif), Some("employee.archive"));
        assert_eq!(permission_requise(Actif, Archive), None);
        assert_eq!(permission_requise(Suspendu, Conge), None);
        assert_eq!(permission_requise(Archive, Actif), None);
        assert_eq!(permission_requise(Actif, Actif), None);
    }

    #[test]
    fn chaque_statut_a_un_code_relisible() {
        for code in crate::employes::STATUTS {
            assert_eq!(Statut::lire(code).map(Statut::code), Some(code));
        }
        assert_eq!(Statut::lire("inconnu"), None);
    }
}
