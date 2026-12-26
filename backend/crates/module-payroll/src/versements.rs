//! Versement d'une fiche à la fois (US-14-05). Un virement peut échouer pour un
//! seul salarié : sa fiche reste due, se signale, et se verse plus tard.
//!
//! `payslip_payments` garde une ligne par tentative, une seule en vigueur, dans la
//! devise réellement remise (`remise.rs`). Une avance n'est imputée qu'au versement
//! réel de la fiche qui la retient, et rétablie si le virement revient.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use kernel::Devise;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::notifier::{Notification, comptes_habilites};
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::annulation;
use crate::commun::{
    Controle, Etablissement, Identifiant, Montants, introuvable, pieces_lisibles, regle_champ,
    separation,
};
use crate::cycles::{Cycle, masquer, verrouiller};
use crate::remise::{Change, Net, lire_nets};

/// Ce que l'on sait d'un versement, pour tout un cycle ou pour une fiche.
#[derive(Debug, Deserialize, Serialize)]
pub struct Paiement {
    pub payment_method_id: Uuid,
    pub reference: String,
    pub payment_date: Option<NaiveDate>,
    pub document_id: Option<Uuid>,
    /// Devise remise à tous ; absente, chacun reçoit celle de son contrat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<Devise>,
    /// Taux que l'écran a montré : un autre ne s'applique pas sans le dire.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exchange_rate_id: Option<Uuid>,
    /// Exigé de l'auteur du cycle, dans une école sans troisième personne (BR-PAY-05).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exception_reason: Option<String>,
}

/// Virement refusé au moment où le cycle est versé.
#[derive(Debug, Deserialize, Serialize)]
pub struct Echec {
    item_id: Uuid,
    reason: String,
}

/// Versement contrôlé, prêt à être inscrit.
pub(crate) struct Reglement {
    pub mode: Uuid,
    pub nom_du_mode: String,
    pub reference: String,
    pub date: NaiveDate,
    pub piece: Option<Uuid>,
    /// Présent quand au moins un salaire change de devise.
    pub change: Option<Change>,
}

impl Reglement {
    /// Ce qui se garde au journal d'un versement, sans aucun montant.
    pub fn trace(&self) -> Value {
        json!({
            "payment_date": self.date,
            "payment_method_id": self.mode,
            "reference": self.reference,
            "document_id": self.piece,
            "currency": self.change.as_ref().map(|change| change.vers),
            "exchange_rate_id": self.change.as_ref().map(Change::taux),
        })
    }
}

/// `nets` : les salaires que ce versement remet.
pub(crate) async fn controler(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    saisie: &Paiement,
    nets: &[Net],
) -> Result<Reglement, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let aujourd_hui = Etablissement::lire(op).await?.jour;
    let date = saisie.payment_date.unwrap_or(aujourd_hui);
    let mut controle = Controle::default();
    let reference = controle.texte(
        "reference",
        &saisie.reference,
        (2, 100),
        "Indiquez la référence du versement (ordre de virement, bordereau, pièce de caisse).",
    );
    if date > aujourd_hui {
        controle.refuser(
            "payment_date",
            "La date de versement ne peut pas être dans le futur.",
        );
    } else if date < cycle.period_start {
        controle.refuser(
            "payment_date",
            "Le versement ne peut pas précéder la période payée.",
        );
    }
    let nom_du_mode: Option<String> = sqlx::query_scalar(
        "SELECT name FROM payment_methods WHERE tenant_id = $1 AND id = $2 AND active",
    )
    .bind(tenant_id)
    .bind(saisie.payment_method_id)
    .fetch_optional(&mut **op)
    .await?;
    if nom_du_mode.is_none() {
        controle.refuser("payment_method_id", "Choisissez un mode de paiement actif.");
    }
    if let Some(piece) = saisie.document_id
        && !module_document::acces::est_lisible(op, piece).await?
    {
        controle.refuser("document_id", "Cette pièce justificative est introuvable.");
    }
    controle.conclure()?;
    let change = Change::preparer(op, nets, saisie.currency, date, saisie.exchange_rate_id).await?;
    Ok(Reglement {
        mode: saisie.payment_method_id,
        nom_du_mode: nom_du_mode.unwrap_or_default(),
        reference,
        date,
        piece: saisie.document_id,
        change,
    })
}

/// Fiches d'un cycle que la banque a refusées, avec leur motif.
pub(crate) fn controler_echecs(
    echecs: &[Echec],
    nets: &HashMap<Uuid, i64>,
) -> Result<HashMap<Uuid, String>, ErreurApi> {
    let mut controle = Controle::default();
    let mut motifs = HashMap::with_capacity(echecs.len());
    for (rang, echec) in echecs.iter().enumerate() {
        let motif = controler_motif(
            &mut controle,
            &format!("failures.{rang}.reason"),
            &echec.reason,
        );
        let champ = format!("failures.{rang}.item_id");
        match nets.get(&echec.item_id) {
            None => controle.refuser(&champ, "Cette paie n'est pas dans ce cycle."),
            Some(0) => controle.refuser(&champ, "Cette paie n'a rien à verser."),
            Some(_) => {}
        }
        if motifs.insert(echec.item_id, motif).is_some() {
            controle.refuser(&champ, "Cette paie figure deux fois.");
        }
    }
    controle.conclure()?;
    Ok(motifs)
}

fn controler_motif(controle: &mut Controle, champ: &str, motif: &str) -> String {
    controle.texte(
        champ,
        motif,
        (3, 300),
        "Indiquez pourquoi ce virement n'a pas abouti.",
    )
}

/// Qui d'autre que l'auteur d'un cycle peut l'approuver, et qui peut le verser.
struct Suivants {
    approbateurs: Vec<Uuid>,
    payeurs: Vec<Uuid>,
}

impl Suivants {
    async fn lire(op: &mut Operation<'_>, cycle: &Cycle) -> Result<Self, ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        let mut approbateurs = comptes_habilites(op, tenant_id, "payroll.approve", None).await?;
        let mut payeurs = comptes_habilites(op, tenant_id, "payroll.pay", None).await?;
        approbateurs.retain(|compte| *compte != cycle.created_by);
        payeurs.retain(|compte| *compte != cycle.created_by);
        Ok(Self {
            approbateurs,
            payeurs,
        })
    }

    /// Une paie peut passer par trois personnes différentes.
    fn a_trois(&self) -> bool {
        self.approbateurs
            .iter()
            .any(|approbateur| self.payeurs.iter().any(|payeur| payeur != approbateur))
    }
}

/// Préparer, approuver et verser une paie reviennent à trois personnes. L'auteur ne
/// verse donc la sienne que si l'école n'en a pas trois : personne d'autre que lui ne
/// peut verser une paie qu'un autre encore aurait approuvée (BR-PAY-05).
pub(crate) async fn auteur_faute_de_mieux(
    op: &mut Operation<'_>,
    cycle: &Cycle,
) -> Result<bool, ErreurApi> {
    Ok(cycle.created_by == op.acteur.user_id() && !Suivants::lire(op, cycle).await?.a_trois())
}

/// Seule personne qui pourrait ensuite verser ce cycle, quand une autre peut l'approuver :
/// l'approuver elle-même le laisserait sans payeur.
pub(crate) async fn a_garder_pour_verser(
    op: &mut Operation<'_>,
    cycle: &Cycle,
) -> Result<bool, ErreurApi> {
    let moi = op.acteur.user_id();
    if cycle.reverses_run_id.is_some() || cycle.created_by == moi {
        return Ok(false);
    }
    let suivants = Suivants::lire(op, cycle).await?;
    Ok(suivants.a_trois() && suivants.payeurs == [moi])
}

pub(crate) const A_GARDER: &str = "Vous êtes la seule personne qui pourra verser cette paie : \
                                   laissez une autre personne l'approuver.";

/// Refuse l'approbateur, et l'auteur sauf s'il manque quelqu'un d'autre. Rend `true`
/// quand cet auteur agit par exception.
async fn exiger_separation(op: &mut Operation<'_>, cycle: &Cycle) -> Result<bool, ErreurApi> {
    let Some(raison) = cycle.obstacle_au_versement(op.acteur.user_id()) else {
        return Ok(false);
    };
    if auteur_faute_de_mieux(op, cycle).await? {
        Ok(true)
    } else {
        Err(separation(raison))
    }
}

/// Séparation des tâches, et rien à verser tant qu'une annulation est demandée. Rend
/// le motif de l'auteur qui verse lui-même, faute d'une troisième personne.
pub(crate) async fn exiger_payeur(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    motif: Option<&str>,
) -> Result<Option<String>, ErreurApi> {
    let par_exception = exiger_separation(op, cycle).await?;
    annulation::exiger_aucune_demande(op, cycle).await?;
    if !par_exception {
        return Ok(None);
    }
    let motif = motif.unwrap_or_default();
    if motif.trim().is_empty() {
        return Err(regle_champ(
            "PAYROLL_PAYER_IS_AUTHOR",
            "exception_reason",
            "Vous avez préparé cette paie, et votre école n'a pas de troisième personne pour la \
             verser. Motivez cette exception : elle sera inscrite au journal et signalée au \
             propriétaire de l'école.",
        ));
    }
    let mut controle = Controle::default();
    let motif = controle.texte(
        "exception_reason",
        motif,
        (10, 500),
        "Motivez l'exception en au moins 10 caractères.",
    );
    controle.conclure()?;
    Ok(Some(motif))
}

/// Le propriétaire de l'école apprend qu'une seule personne a préparé et versé une
/// paie. Le motif se lit sur le cycle.
pub(crate) async fn signaler_exception(
    op: &mut Operation<'_>,
    cycle: &Cycle,
) -> Result<(), ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let proprietaires: Vec<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM tenant_memberships
         WHERE tenant_id = $1 AND is_owner AND status = 'active' AND user_id <> $2",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_all(&mut **op)
    .await?;
    op.notifier(
        &proprietaires,
        &Notification {
            type_code: "payroll.paid_by_author",
            titre: "Paie versée sans troisième personne",
            corps: &format!(
                "« {} » : la personne qui a préparé cette paie l'a aussi versée. Son motif se lit \
                 sur la paie.",
                cycle.period_label
            ),
            lien: Some(&format!("/personnel/paie/{}", cycle.id)),
            donnees: json!({ "run_id": cycle.id }),
        },
    )
    .await?;
    Ok(())
}

/// Une tentative par paie : versée, ou échouée si `echecs` donne son motif. Le taux et
/// la somme remise se figent avec elle, même si le virement n'aboutit pas.
pub(crate) async fn inscrire(
    op: &mut Operation<'_>,
    nets: &[Net],
    reglement: &Reglement,
    echecs: &HashMap<Uuid, String>,
    exception: Option<&str>,
) -> Result<(), ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let paies: Vec<Uuid> = nets.iter().map(|net| net.paie).collect();
    let motifs: Vec<Option<&str>> = paies
        .iter()
        .map(|paie| echecs.get(paie).map(String::as_str))
        .collect();
    let remises = match &reglement.change {
        Some(change) => {
            change.verrouiller(op).await?;
            nets.iter()
                .map(|net| change.remettre(net))
                .collect::<Result<Vec<_>, _>>()?
        }
        None => vec![None; nets.len()],
    };
    let montants: Vec<Option<i64>> = remises.iter().map(|r| r.map(|r| r.montant)).collect();
    let arrondis: Vec<Option<i64>> = remises.iter().map(|r| r.map(|r| r.arrondi)).collect();
    sqlx::query(
        "INSERT INTO payslip_payments
             (id, tenant_id, payslip_id, status, payment_method_id, payment_method_name, reference,
              payment_date, document_id, recorded_by, failure_reason, failed_by, failed_at,
              currency, amount_minor, exchange_rate_id, rounding_minor, exception_reason)
         SELECT gen_random_uuid(), f.tenant_id, f.id,
                CASE WHEN x.motif IS NULL THEN 'paid' ELSE 'failed' END, $4, $5, $6, $7, $8, $9,
                x.motif, CASE WHEN x.motif IS NOT NULL THEN $9 END,
                CASE WHEN x.motif IS NOT NULL THEN now() END,
                CASE WHEN x.montant IS NOT NULL THEN $12 END, x.montant,
                CASE WHEN x.montant IS NOT NULL THEN $13 END, x.arrondi, $14
         FROM unnest($2::uuid[], $3::text[], $10::bigint[], $11::bigint[])
              AS x(paie, motif, montant, arrondi)
         JOIN payslips f ON f.tenant_id = $1 AND f.payroll_item_id = x.paie",
    )
    .bind(tenant_id)
    .bind(&paies)
    .bind(&motifs)
    .bind(reglement.mode)
    .bind(&reglement.nom_du_mode)
    .bind(&reglement.reference)
    .bind(reglement.date)
    .bind(reglement.piece)
    .bind(user_id)
    .bind(&montants)
    .bind(&arrondis)
    .bind(reglement.change.as_ref().map(|change| change.vers.code()))
    .bind(reglement.change.as_ref().map(Change::taux))
    .bind(exception)
    .execute(&mut **op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[
                (
                    "payslip_payments_verse_unique",
                    "PAYSLIP_ALREADY_PAID",
                    DEJA_VERSEE,
                ),
                ("payroll_cloture", "PAYROLL_CLOSED", CLOTUREE),
            ],
        )
    })?;
    Ok(())
}

const DEJA_VERSEE: &str = "Cette fiche est déjà versée. Aucun second versement n'a été enregistré.";
pub(crate) const CLOTUREE: &str = "Cette paie est clôturée : elle ne reçoit plus ni versement ni \
                                   échec. Ouvrez un cycle correctif pour ce mois.";

/// Retenues d'avances de ces paies, par avance.
async fn retenues(op: &mut Operation<'_>, paies: &[Uuid]) -> Result<Vec<(Uuid, i64)>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let retenues: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT d.advance_id, sum(d.amount_minor)::bigint
         FROM payroll_item_details d
         WHERE d.tenant_id = $1 AND d.payroll_item_id = ANY($2) AND d.advance_id IS NOT NULL
         GROUP BY d.advance_id ORDER BY d.advance_id",
    )
    .bind(tenant_id)
    .bind(paies)
    .fetch_all(&mut **op)
    .await?;
    let avances: Vec<Uuid> = retenues.iter().map(|(avance, _)| *avance).collect();
    // Verrou dans un ordre fixe : deux versements ne s'attendent pas l'un l'autre.
    sqlx::query(
        "SELECT 1 FROM employee_advances WHERE tenant_id = $1 AND id = ANY($2)
         ORDER BY id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(&avances)
    .execute(&mut **op)
    .await?;
    Ok(retenues)
}

/// Une retenue ne s'impute qu'au versement réel. Si une avance ne couvre plus
/// celle qui est prévue, le versement entier est refusé.
pub(crate) async fn imputer_avances(
    op: &mut Operation<'_>,
    paies: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (avances, montants): (Vec<Uuid>, Vec<i64>) = retenues(op, paies).await?.into_iter().unzip();
    let imputees = sqlx::query(
        "UPDATE employee_advances a
         SET remaining_minor = a.remaining_minor - x.montant,
             status = CASE WHEN a.remaining_minor = x.montant THEN 'repaid' ELSE a.status END,
             updated_at = now()
         FROM unnest($2::uuid[], $3::bigint[]) AS x(id, montant)
         WHERE a.tenant_id = $1 AND a.id = x.id AND a.status = 'approved'
           AND a.remaining_minor >= x.montant",
    )
    .bind(tenant_id)
    .bind(&avances)
    .bind(&montants)
    .execute(&mut **op)
    .await?
    .rows_affected();
    if usize::try_from(imputees).ok() != Some(avances.len()) {
        return Err(ErreurApi::conflit(
            "PAYROLL_ADVANCE_CHANGED",
            "Une avance retenue par ce cycle a changé depuis l'approbation. Annulez le cycle avec \
             un motif, puis recalculez-en un nouveau.",
        ));
    }
    Ok(())
}

/// L'argent n'est pas arrivé, ou la paie est annulée : ce qu'elle retenait
/// redevient dû.
pub(crate) async fn retablir_avances(
    op: &mut Operation<'_>,
    paies: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (avances, montants): (Vec<Uuid>, Vec<i64>) = retenues(op, paies).await?.into_iter().unzip();
    sqlx::query(
        "UPDATE employee_advances a
         SET remaining_minor = a.remaining_minor + x.montant, status = 'approved',
             updated_at = now()
         FROM unnest($2::uuid[], $3::bigint[]) AS x(id, montant)
         WHERE a.tenant_id = $1 AND a.id = x.id",
    )
    .bind(tenant_id)
    .bind(&avances)
    .bind(&montants)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Prévient ceux qui versent la paie. Ni nom, ni montant, ni motif : le détail
/// se lit sur le cycle, après contrôle des droits.
pub(crate) async fn alerter(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    nombre: usize,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let payeurs = comptes_habilites(op, tenant_id, "payroll.pay", None).await?;
    let corps = if nombre == 1 {
        format!(
            "« {} » : un virement n'a pas abouti. Ce salaire reste à verser.",
            cycle.period_label
        )
    } else {
        format!(
            "« {} » : {nombre} virements n'ont pas abouti. Ces salaires restent à verser.",
            cycle.period_label
        )
    };
    op.notifier(
        &payeurs,
        &Notification {
            type_code: "payroll.payment_failed",
            titre: "Salaire à verser de nouveau",
            corps: &corps,
            lien: Some(&format!("/personnel/paie/{}", cycle.id)),
            donnees: json!({ "run_id": cycle.id }),
        },
    )
    .await?;
    Ok(())
}

/// Ce que devient une fiche après son émission.
pub(crate) enum Suite {
    /// Le virement est refusé, ou revenu : le salaire reste dû.
    Attente,
    /// Le salaire resté dû est versé.
    Versee,
    Annulee,
}

/// Prévient les employés de ces paies. Ni montant, ni motif de la banque ou de
/// l'école : la fiche, ouverte après contrôle des droits, dit le reste.
pub(crate) async fn prevenir_employes(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    paies: &[Uuid],
    suite: Suite,
) -> Result<(), ErreurApi> {
    let comptes = comptes_des_employes(op, paies).await?;
    let periode = &cycle.period_label;
    let (titre, corps) = match suite {
        Suite::Attente => (
            "Salaire en attente de versement",
            format!(
                "Le versement de votre salaire « {periode} » n'a pas abouti : il vous reste dû. \
                 Votre fiche de paie dira quand il est versé."
            ),
        ),
        Suite::Versee => (
            "Salaire versé",
            format!("Votre salaire « {periode} », resté dû jusqu'ici, est versé."),
        ),
        Suite::Annulee => (
            "Fiche de paie annulée",
            format!(
                "Votre fiche de paie « {periode} » est annulée : elle ne compte plus. Pour en \
                 savoir plus, adressez-vous à l'école."
            ),
        ),
    };
    op.notifier(
        &comptes,
        &Notification {
            type_code: "payroll.payslip_updated",
            titre,
            corps: &corps,
            lien: Some("/compte/fiches-de-paie"),
            donnees: json!({ "run_id": cycle.id }),
        },
    )
    .await?;
    Ok(())
}

/// Comptes des employés de ces paies : tous n'en ont pas.
pub(crate) async fn comptes_des_employes(
    op: &mut Operation<'_>,
    paies: &[Uuid],
) -> Result<Vec<Uuid>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT p.user_id FROM payroll_items i
         JOIN employees e ON e.tenant_id = i.tenant_id AND e.id = i.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE i.tenant_id = $1 AND i.id = ANY($2) AND p.user_id IS NOT NULL",
    )
    .bind(tenant_id)
    .bind(paies)
    .fetch_all(&mut **op)
    .await?)
}

#[derive(sqlx::FromRow)]
pub(crate) struct Fiche {
    pub paie: Uuid,
    pub cycle: Uuid,
    employe: Uuid,
    numero: String,
    net: i64,
    /// Versement en vigueur ; absent, la fiche attend le sien.
    versement: Option<Uuid>,
}

pub(crate) async fn lire_fiche(op: &mut Operation<'_>, id: Uuid) -> Result<Fiche, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(
        "SELECT i.id AS paie, i.payroll_run_id AS cycle, i.employee_id AS employe,
                f.number AS numero, i.net_minor AS net, v.id AS versement
         FROM payslips f
         JOIN payroll_items i ON i.tenant_id = f.tenant_id AND i.id = f.payroll_item_id
         LEFT JOIN payslip_payments v ON v.tenant_id = f.tenant_id AND v.payslip_id = f.id
              AND v.status = 'paid'
         WHERE f.tenant_id = $1 AND f.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(introuvable)
}

/// Verrouille le cycle, puis lit la fiche : deux versements simultanés de la
/// même fiche passent l'un après l'autre.
async fn verrouiller_fiche(op: &mut Operation<'_>, id: Uuid) -> Result<(Cycle, Fiche), ErreurApi> {
    let cycle = lire_fiche(op, id).await?.cycle;
    let cycle = verrouiller(op, cycle).await?;
    if !cycle.verse() {
        return Err(ErreurApi::conflit(
            "PAYSLIP_CANCELLED",
            "La paie de cette fiche est annulée : elle ne se verse plus. Une somme déjà versée se \
             récupère sur les paies suivantes, ou se note remboursée.",
        ));
    }
    if cycle.closed_at.is_some() {
        return Err(ErreurApi::conflit("PAYROLL_CLOSED", CLOTUREE));
    }
    Ok((cycle, lire_fiche(op, id).await?))
}

fn piece_citee(tentative: &Value) -> Option<Uuid> {
    tentative["document_id"].as_str()?.parse().ok()
}

/// Tait, dans ces fiches, les pièces que l'acteur ne peut pas ouvrir.
pub(crate) async fn taire_pieces(
    op: &mut Operation<'_>,
    fiches: &mut [&mut Value],
) -> Result<(), ErreurApi> {
    let citees = fiches
        .iter()
        .filter_map(|fiche| fiche["payments"].as_array())
        .flatten()
        .filter_map(piece_citee)
        .collect();
    let lisibles = pieces_lisibles(op, citees).await?;
    for fiche in fiches {
        for tentative in fiche["payments"].as_array_mut().into_iter().flatten() {
            if piece_citee(tentative).is_some_and(|piece| !lisibles.contains(&piece)) {
                tentative["document_id"] = Value::Null;
            }
        }
    }
    Ok(())
}

/// Tentatives de versement d'une fiche, de la plus récente à la plus ancienne.
async fn representer(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut fiche: Value = sqlx::query_scalar(concat!(
        "SELECT jsonb_build_object('id', f.id, 'number', f.number,
                    'payment_status', ",
        crate::etat_de_fiche!(),
        ", 'payments', ",
        crate::tentatives!(),
        ") FROM payslips f
           JOIN payroll_items i ON i.tenant_id = f.tenant_id AND i.id = f.payroll_item_id
           JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
          WHERE f.tenant_id = $1 AND f.id = $2"
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut **op)
    .await?;
    taire_pieces(op, &mut [&mut fiche]).await?;
    if !Montants::de(op).await?.visibles {
        masquer(&mut fiche);
    }
    Ok(fiche)
}

/// Tentatives de versement de la fiche `f` de la paie `i`, en JSON : la somme et la
/// devise remises, avec leur taux quand ce ne sont pas celles du contrat.
#[macro_export]
#[doc(hidden)]
macro_rules! tentatives {
    () => {
        "coalesce((SELECT jsonb_agg(jsonb_build_object(
              'id', v.id, 'status', v.status, 'payment_date', v.payment_date,
              'method', v.payment_method_name, 'reference', v.reference,
              'document_id', v.document_id, 'recorded_at', v.recorded_at,
              'failure_reason', v.failure_reason, 'failed_at', v.failed_at,
              'exception_reason', v.exception_reason,
              'currency', coalesce(v.currency, i.currency),
              'amount_minor', coalesce(v.amount_minor, i.net_minor),
              'rounding_minor', coalesce(v.rounding_minor, 0),
              'exchange_rate', CASE WHEN v.exchange_rate_id IS NOT NULL THEN
                  (SELECT jsonb_build_object('id', t.id, 'from_currency', t.from_currency,
                              'to_currency', t.to_currency, 'rate', trim_scale(t.rate)::text,
                              'effective_at', t.effective_at)
                     FROM exchange_rates t
                    WHERE t.tenant_id = v.tenant_id AND t.id = v.exchange_rate_id) END)
              ORDER BY v.recorded_at DESC, v.id DESC)
            FROM payslip_payments v
           WHERE v.tenant_id = f.tenant_id AND v.payslip_id = f.id), '[]'::jsonb)"
    };
}

/// État de versement de la fiche `f` du cycle `r` : `NULL` tant qu'aucune fiche
/// n'est émise.
#[macro_export]
#[doc(hidden)]
macro_rules! etat_de_fiche {
    () => {
        "CASE WHEN f.id IS NULL THEN NULL WHEN r.status = 'cancelled' THEN 'cancelled'
              WHEN EXISTS (SELECT 1 FROM payslips_due x
                            WHERE x.tenant_id = f.tenant_id AND x.payslip_id = f.id)
              THEN 'pending' ELSE 'paid' END"
    };
}

const PORTEE_VERSEMENT: &str = "payroll.payslip_payment";
const PORTEE_ECHEC: &str = "payroll.payslip_payment_failure";

/// `POST /payroll/payslips/{id}/payment` : verse une fiche restée due.
pub async fn verser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    cle: CleIdempotence,
    entetes: HeaderMap,
    Corps(saisie): Corps<Paiement>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    if let Some(reponse) = op.reprendre(PORTEE_VERSEMENT, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let (cycle, fiche) = verrouiller_fiche(&mut op, id).await?;
    let exception = exiger_payeur(&mut op, &cycle, saisie.exception_reason.as_deref()).await?;
    if fiche.versement.is_some() {
        return Err(ErreurApi::conflit("PAYSLIP_ALREADY_PAID", DEJA_VERSEE));
    }
    let nets = lire_nets(&mut op, cycle.id, Some(fiche.paie)).await?;
    let reglement = controler(&mut op, &cycle, &saisie, &nets).await?;
    imputer_avances(&mut op, &[fiche.paie]).await?;
    inscrire(
        &mut op,
        &nets,
        &reglement,
        &HashMap::new(),
        exception.as_deref(),
    )
    .await?;
    let mut trace = reglement.trace();
    trace["status"] = json!("paid");
    trace["number"] = json!(fiche.numero);
    trace["employee_id"] = json!(fiche.employe);
    trace["run_id"] = json!(cycle.id);
    trace["exception_reason"] = json!(exception);
    op.auditer(
        "payroll.payslip_paid",
        "payslip",
        Some(id),
        Some(&json!({ "status": "pending" })),
        Some(&trace),
    )
    .await?;
    if exception.is_some() {
        signaler_exception(&mut op, &cycle).await?;
    }
    prevenir_employes(&mut op, &cycle, &[fiche.paie], Suite::Versee).await?;
    let corps = representer(&mut op, id).await?;
    let reponse = op
        .memoriser(PORTEE_VERSEMENT, &cle, StatusCode::CREATED, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Retour {
    reason: String,
}

/// `POST /payroll/payslips/{id}/payment/fail` : la banque a renvoyé le virement.
pub async fn signaler_retour(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    cle: CleIdempotence,
    entetes: HeaderMap,
    Corps(saisie): Corps<Retour>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    if let Some(reponse) = op.reprendre(PORTEE_ECHEC, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let (cycle, fiche) = verrouiller_fiche(&mut op, id).await?;
    exiger_separation(&mut op, &cycle).await?;
    let mut controle = Controle::default();
    let motif = controler_motif(&mut controle, "reason", &saisie.reason);
    controle.conclure()?;
    let Some(versement) = fiche.versement else {
        return Err(ErreurApi::conflit(
            "PAYSLIP_NOT_PAID",
            "Cette fiche attend déjà son versement.",
        ));
    };
    if fiche.net == 0 {
        return Err(ErreurApi::regle(
            "PAYSLIP_NOTHING_TO_PAY",
            "Cette fiche n'avait rien à verser : aucun virement ne peut être revenu.",
        ));
    }
    sqlx::query(
        "UPDATE payslip_payments
         SET status = 'failed', failure_reason = $3, failed_by = $4, failed_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(versement)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    retablir_avances(&mut op, &[fiche.paie]).await?;
    auditer_echec(&mut op, &cycle, (id, &fiche.numero, fiche.employe), &motif).await?;
    alerter(&mut op, &cycle, 1).await?;
    prevenir_employes(&mut op, &cycle, &[fiche.paie], Suite::Attente).await?;
    let corps = representer(&mut op, id).await?;
    let reponse = op
        .memoriser(PORTEE_ECHEC, &cle, StatusCode::OK, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

/// `fiche` : identifiant, numéro, employé.
pub(crate) async fn auditer_echec(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    (fiche, numero, employe): (Uuid, &str, Uuid),
    motif: &str,
) -> Result<(), ErreurApi> {
    op.auditer(
        "payroll.payslip_payment_failed",
        "payslip",
        Some(fiche),
        None,
        Some(&json!({
            "status": "pending",
            "number": numero,
            "employee_id": employe,
            "run_id": cycle.id,
            "reason": motif,
        })),
    )
    .await
}
