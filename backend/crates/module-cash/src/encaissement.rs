//! Enregistrement d'un paiement au guichet (US-13-04).
//!
//! Paiement, affectations, reçu et crédit éventuel sont écrits dans une seule
//! transaction. Ordre des verrous, commun à toutes les écritures du module pour
//! écarter les interblocages : clé d'idempotence, paiement, session de caisse,
//! factures par identifiant croissant, taux, séquences.

use std::collections::{BTreeSet, HashMap};

use axum::extract::State;
use axum::http::StatusCode;
use chrono::{Days, NaiveDate};
use kernel::Devise;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::notifier::{Notification, comptes_des_eleves};
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{
    Controle, Etablissement, TauxEnVigueur, annee_scolaire, devise, exiger_eleve, exiger_taux,
    verrouiller_taux,
};
use crate::recus;
use crate::repartition::{Affectation, Demande, Refus, Repartition, repartir};
use crate::versement::{Moyen, Sens, Versement, controler};

pub const ELEVE_INTROUVABLE: &str = "Élève introuvable.";
const PORTEE: &str = "finance.payment";
const FACTURES_MAX: usize = 50;
/// Filtre une faute de frappe sur l'année d'une date de réception.
const RECEPTION_MAX: u64 = 366;

#[derive(Debug, Deserialize, Serialize)]
pub struct SaisieAffectation {
    pub invoice_id: Uuid,
    pub amount_invoice_minor: i64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SaisiePaiement {
    student_id: Uuid,
    amount_minor: i64,
    currency: String,
    payment_method_id: Uuid,
    cash_register_id: Option<Uuid>,
    reference: Option<String>,
    payer_name: String,
    /// `guardian`, `student`, `employee` ou `other` (défaut).
    payer_type: Option<String>,
    /// Parent ou élève connu : son nom enregistré remplace `payer_name`.
    payer_person_id: Option<Uuid>,
    /// Jour où l'argent est arrivé, s'il a été saisi plus tard. Jamais pour des
    /// espèces : la caisse les compte le jour même.
    received_on: Option<NaiveDate>,
    /// Taux affiché à l'utilisateur ; obligatoire dès qu'une facture est dans
    /// l'autre devise.
    exchange_rate_id: Option<Uuid>,
    #[serde(default)]
    allocations: Vec<SaisieAffectation>,
    /// Crédit annoncé à l'utilisateur avant sa confirmation : s'il diffère du
    /// calcul du serveur, rien n'est enregistré.
    expected_credit_minor: Option<i64>,
}

struct PaiementValide {
    devise: Devise,
    payeur: String,
}

/// Qui paie (BR-FIN-08) : une personne connue, ou un nom et ce qu'elle est.
struct Payeur {
    genre: String,
    personne: Option<Uuid>,
    nom: String,
}

impl SaisiePaiement {
    fn verifier(&self) -> Result<PaiementValide, ErreurApi> {
        let mut controle = Controle::default();
        controle.montant("amount_minor", self.amount_minor, 1);
        let devise = controle.devise("currency", &self.currency);
        let payeur = controle.texte("payer_name", &self.payer_name, 2, 150);
        verifier_affectations(&mut controle, &self.allocations);
        controle.conclure()?;
        Ok(PaiementValide { devise, payeur })
    }
}

/// Une personne choisie doit être l'élève, un de ses tuteurs ou un employé de
/// l'école : son nom vient alors de son dossier, pas de la saisie.
async fn identifier_payeur(
    op: &mut Operation<'_>,
    saisie: &SaisiePaiement,
    nom: &str,
) -> Result<Payeur, ErreurApi> {
    let genre = saisie.payer_type.as_deref().unwrap_or("other");
    if !["guardian", "student", "employee", "other"].contains(&genre) {
        return Err(ErreurApi::validation(vec![
            "payer_type : choisissez parent, élève, employé ou autre.".into(),
        ]));
    }
    if genre == "other" && saisie.payer_person_id.is_some() {
        return Err(ErreurApi::validation(vec![
            "payer_type : dites si cette personne est un parent, l'élève ou un employé.".into(),
        ]));
    }
    let libre = Payeur {
        genre: genre.to_string(),
        personne: None,
        nom: nom.to_string(),
    };
    if genre == "other" || (genre != "student" && saisie.payer_person_id.is_none()) {
        return Ok(libre);
    }
    let tenant_id = op.acteur.tenant_id();
    let connue: Option<(Uuid, String)> = sqlx::query_as(concat!(
        "SELECT pe.id, ",
        crate::commun::nom_personne!(),
        " FROM persons pe
         WHERE pe.tenant_id = $1 AND CASE $2
             WHEN 'student' THEN pe.id = (SELECT s.person_id FROM students s
                                           WHERE s.tenant_id = $1 AND s.id = $3)
             WHEN 'guardian' THEN pe.id = $4 AND EXISTS (
                 SELECT 1 FROM guardians g
                 JOIN guardian_students gs ON gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
                 WHERE g.tenant_id = $1 AND g.person_id = pe.id AND gs.student_id = $3
                   AND g.status = 'active' AND gs.status = 'active')
             ELSE pe.id = $4 AND EXISTS (SELECT 1 FROM employees e
                 WHERE e.tenant_id = $1 AND e.person_id = pe.id AND e.status <> 'archived') END"
    ))
    .bind(tenant_id)
    .bind(genre)
    .bind(saisie.student_id)
    .bind(saisie.payer_person_id)
    .fetch_optional(&mut **op)
    .await?;
    match connue {
        Some((personne, nom))
            if saisie
                .payer_person_id
                .is_none_or(|choisie| choisie == personne) =>
        {
            Ok(Payeur {
                personne: Some(personne),
                nom,
                ..libre
            })
        }
        // La confirmation à l'écran ne montre que le message.
        _ => Err(ErreurApi::regle(
            "PAYER_NOT_LINKED",
            "Cette personne n'est pas liée à cet élève. Choisissez qui paie dans la liste à jour.",
        )),
    }
}

/// Jour de réception à enregistrer ; `None` : maintenant.
fn jour_de_reception(
    saisie: &SaisiePaiement,
    especes: bool,
    jour: NaiveDate,
) -> Result<Option<NaiveDate>, ErreurApi> {
    let refuser = |message: &str| {
        Err(ErreurApi::validation(vec![format!(
            "received_on : {message}"
        )]))
    };
    match saisie.received_on {
        None => Ok(None),
        Some(recu) if recu == jour => Ok(None),
        Some(recu) if recu > jour => refuser("cette date est à venir."),
        Some(_) if especes => {
            refuser("des espèces portent la date du jour où elles entrent en caisse.")
        }
        Some(recu) if recu < jour - Days::new(RECEPTION_MAX) => {
            refuser("cette date est trop ancienne.")
        }
        Some(recu) => Ok(Some(recu)),
    }
}

pub fn verifier_affectations(controle: &mut Controle, affectations: &[SaisieAffectation]) {
    if affectations.len() > FACTURES_MAX {
        controle.refuser("allocations", "50 factures au plus par paiement.");
    }
    let mut vues = BTreeSet::new();
    for affectation in affectations {
        if affectation.amount_invoice_minor <= 0 {
            controle.refuser(
                "allocations",
                "chaque montant affecté doit être supérieur à zéro.",
            );
        }
        if !vues.insert(affectation.invoice_id) {
            controle.refuser("allocations", "une facture n'apparaît qu'une fois.");
        }
    }
}

#[derive(Debug, sqlx::FromRow)]
pub struct FactureDue {
    pub id: Uuid,
    number: Option<String>,
    student_id: Uuid,
    academic_year_id: Uuid,
    currency: String,
    balance_minor: i64,
    status: String,
}

/// Verrouille les factures à régler, par identifiant croissant, puis vérifie
/// qu'elles sont payables par cet élève à hauteur des montants demandés.
pub async fn reserver_factures(
    op: &mut Operation<'_>,
    eleve: Uuid,
    demandes: &[SaisieAffectation],
) -> Result<Vec<FactureDue>, ErreurApi> {
    if demandes.is_empty() {
        return Ok(Vec::new());
    }
    let tenant_id = op.acteur.tenant_id();
    let ids: Vec<Uuid> = demandes.iter().map(|demande| demande.invoice_id).collect();
    let factures: Vec<FactureDue> = sqlx::query_as(
        "SELECT id, number, student_id, academic_year_id, currency, balance_minor, status
         FROM invoices WHERE tenant_id = $1 AND id = ANY($2) ORDER BY id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(&ids)
    .fetch_all(&mut **op)
    .await?;
    if factures.len() != ids.len() {
        return Err(ErreurApi::introuvable("Facture introuvable."));
    }
    for facture in &factures {
        let numero = facture.number.as_deref().unwrap_or("brouillon");
        if facture.student_id != eleve {
            return Err(ErreurApi::regle(
                "INVOICE_STUDENT_MISMATCH",
                format!("La facture {numero} concerne un autre élève."),
            ));
        }
        if matches!(facture.status.as_str(), "draft" | "void") {
            return Err(ErreurApi::conflit(
                "INVOICE_NOT_PAYABLE",
                format!("La facture {numero} n'est pas émise ou a été annulée."),
            ));
        }
        let demande = demandes
            .iter()
            .find(|demande| demande.invoice_id == facture.id)
            .map_or(0, |demande| demande.amount_invoice_minor);
        if demande > facture.balance_minor {
            return Err(ErreurApi::conflit(
                "ALLOCATION_EXCEEDS_BALANCE",
                format!(
                    "Le montant affecté dépasse le solde de la facture {numero}. Actualisez les factures."
                ),
            )
            .avec_donnees(json!({
                "invoice_id": facture.id,
                "balance_minor": facture.balance_minor,
                "currency": facture.currency,
            })));
        }
    }
    Ok(factures)
}

/// Parts demandées, dans l'ordre de la saisie.
pub fn demandes_de_repartition(
    saisies: &[SaisieAffectation],
    factures: &[FactureDue],
) -> Result<Vec<Demande>, ErreurApi> {
    let devises: HashMap<Uuid, &str> = factures
        .iter()
        .map(|facture| (facture.id, facture.currency.as_str()))
        .collect();
    saisies
        .iter()
        .map(|saisie| {
            Ok(Demande {
                facture: saisie.invoice_id,
                devise: devise(devises.get(&saisie.invoice_id).copied().unwrap_or_default())?,
                montant: saisie.amount_invoice_minor,
            })
        })
        .collect()
}

pub fn traduire_refus(refus: Refus) -> ErreurApi {
    match refus {
        Refus::TauxRequis => ErreurApi::regle(
            "EXCHANGE_RATE_REQUIRED",
            "Un taux de change validé est nécessaire pour cette opération.",
        ),
        Refus::Depassement { disponible, devise } => ErreurApi::regle(
            "ALLOCATIONS_EXCEED_PAYMENT",
            "Les montants affectés dépassent le montant payé.",
        )
        .avec_details(vec![
            "allocations : réduisez les montants affectés ou augmentez le montant payé.".into(),
        ])
        .avec_donnees(json!({ "available_minor": disponible, "currency": devise })),
        Refus::PartTropFaible { facture } => ErreurApi::regle(
            "ALLOCATION_TOO_SMALL",
            "Un montant affecté vaut moins que la plus petite unité de la devise payée.",
        )
        .avec_donnees(json!({ "invoice_id": facture })),
        Refus::Debordement => ErreurApi::validation(vec![
            "amount_minor : ce montant est trop élevé pour être converti.".into(),
        ]),
    }
}

/// Écrit les affectations en une requête.
pub async fn inserer_affectations(
    op: &mut Operation<'_>,
    paiement: Uuid,
    taux: Option<Uuid>,
    affectations: &[Affectation],
) -> Result<(), ErreurApi> {
    if affectations.is_empty() {
        return Ok(());
    }
    let tenant_id = op.acteur.tenant_id();
    let colonne =
        |lire: fn(&Affectation) -> i64| -> Vec<i64> { affectations.iter().map(lire).collect() };
    let ids: Vec<Uuid> = affectations.iter().map(|_| Uuid::now_v7()).collect();
    let factures: Vec<Uuid> = affectations.iter().map(|a| a.facture).collect();
    sqlx::query(
        "INSERT INTO payment_allocations
             (id, tenant_id, payment_id, invoice_id, amount_payment_minor, amount_invoice_minor,
              amount_base_minor, exchange_rate_id)
         SELECT a.id, $1, $2, a.facture, a.paye, a.regle, a.reference, $3
         FROM unnest($4::uuid[], $5::uuid[], $6::bigint[], $7::bigint[], $8::bigint[])
              AS a (id, facture, paye, regle, reference)",
    )
    .bind(tenant_id)
    .bind(paiement)
    .bind(taux)
    .bind(&ids)
    .bind(&factures)
    .bind(colonne(|a| a.montant_paiement))
    .bind(colonne(|a| a.montant_facture))
    .bind(colonne(|a| a.montant_reference))
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Recalcule les factures (déjà verrouillées) depuis leurs affectations actives.
pub async fn recalculer_factures(
    op: &mut Operation<'_>,
    factures: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut ordre = factures.to_vec();
    ordre.sort_unstable();
    ordre.dedup();
    sqlx::query("SELECT finance_recalculer_facture($1, f) FROM unnest($2::uuid[]) AS f")
        .bind(tenant_id)
        .bind(&ordre)
        .execute(&mut **op)
        .await
        .map_err(|err| {
            ErreurApi::contrainte(
                err,
                &[(
                    "payment_allocations_solde_check",
                    "ALLOCATION_EXCEEDS_BALANCE",
                    "Le montant affecté dépasse le solde de la facture. Actualisez les factures.",
                )],
            )
        })?;
    Ok(())
}

/// Une même référence d'opération bancaire ou mobile pour le même élève est une
/// double saisie. La référence est réservée avant la recherche : deux saisies
/// simultanées se voient, même sans facture commune.
async fn refuser_doublon(
    op: &mut Operation<'_>,
    eleve: Uuid,
    versement: &Versement,
) -> Result<(), ErreurApi> {
    let Some(reference) = versement.reference.as_deref() else {
        return Ok(());
    };
    if versement.mode.especes() {
        return Ok(());
    }
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended(
             concat_ws(':', 'reference', $1::text, $2::text, $3::text, lower($4)), 0))",
    )
    .bind(tenant_id)
    .bind(eleve)
    .bind(versement.mode.id)
    .bind(reference)
    .execute(&mut **op)
    .await?;
    let precedent: Option<String> = sqlx::query_scalar(
        "SELECT number FROM payments
         WHERE tenant_id = $1 AND student_id = $2 AND payment_method_id = $3
           AND status = 'validated' AND lower(reference) = lower($4) LIMIT 1",
    )
    .bind(tenant_id)
    .bind(eleve)
    .bind(versement.mode.id)
    .bind(reference)
    .fetch_optional(&mut **op)
    .await?;
    match precedent {
        Some(numero) => Err(ErreurApi::conflit(
            "REFERENCE_ALREADY_USED",
            format!("Cette référence a déjà été enregistrée pour cet élève ({numero})."),
        )),
        None => Ok(()),
    }
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    cle: CleIdempotence,
    Corps(saisie): Corps<SaisiePaiement>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.create").await?;
    let valide = saisie.verifier()?;
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &saisie).await? {
        return Ok(reponse);
    }
    exiger_eleve(
        &mut op,
        "payment.create",
        saisie.student_id,
        ELEVE_INTROUVABLE,
    )
    .await?;
    let etablissement = Etablissement::lire(&mut op).await?;
    let versement = controler(
        &mut op,
        Sens::Entree,
        saisie.amount_minor,
        valide.devise,
        Moyen {
            mode: saisie.payment_method_id,
            caisse: saisie.cash_register_id,
            reference: saisie.reference.as_deref(),
        },
    )
    .await?;
    let recu_le = jour_de_reception(&saisie, versement.mode.especes(), etablissement.jour)?;
    let payeur = identifier_payeur(&mut op, &saisie, &valide.payeur).await?;
    let factures = reserver_factures(&mut op, saisie.student_id, &saisie.allocations).await?;
    refuser_doublon(&mut op, saisie.student_id, &versement).await?;

    let demandes = demandes_de_repartition(&saisie.allocations, &factures)?;
    let taux = taux_necessaire(
        &mut op,
        &saisie,
        valide.devise,
        &etablissement,
        &demandes,
        recu_le,
    )
    .await?;
    let repartition = repartir(
        saisie.amount_minor,
        valide.devise,
        etablissement.devise,
        taux.as_ref().map(|taux| &taux.taux),
        &demandes,
    )
    .map_err(traduire_refus)?;
    if let Some(annonce) = saisie.expected_credit_minor
        && annonce != repartition.credit
    {
        return Err(ErreurApi::conflit(
            "PAYMENT_PREVIEW_OUTDATED",
            "Le crédit calculé ne correspond plus à celui affiché. Vérifiez le paiement avant de confirmer.",
        )
        .avec_donnees(json!({
            "credit_minor": repartition.credit,
            "currency": valide.devise,
        })));
    }

    let annee = annee_scolaire(
        &mut op,
        factures
            .iter()
            .map(|facture| facture.academic_year_id)
            .max(),
    )
    .await?;
    let paiement = Ecriture {
        id: Uuid::now_v7(),
        annee,
        saisie: &saisie,
        valide: &valide,
        payeur: &payeur,
        recu_le,
        versement: &versement,
        taux: taux.as_ref(),
        repartition: &repartition,
        etablissement: &etablissement,
    };
    let recu = paiement.ecrire(&mut op).await?;

    let corps = crate::paiements::fiche(&mut op, paiement.id, false).await?;
    op.auditer(
        "payment.recorded",
        "payment",
        Some(paiement.id),
        None,
        Some(&paiement.audit(&corps, &recu)),
    )
    .await?;
    prevenir_famille(
        &mut op,
        saisie.student_id,
        "payment.recorded",
        "Paiement enregistré",
        "Un paiement vient d'être enregistré pour",
        paiement.id,
    )
    .await?;
    let reponse = op
        .memoriser(PORTEE, &cle, StatusCode::CREATED, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

/// Taux appliqué, ou `None` si tout est dans la devise de référence. De l'argent
/// reçu un autre jour se convertit au taux de ce jour-là.
async fn taux_necessaire(
    op: &mut Operation<'_>,
    saisie: &SaisiePaiement,
    devise: Devise,
    etablissement: &Etablissement,
    demandes: &[Demande],
    recu_le: Option<NaiveDate>,
) -> Result<Option<TauxEnVigueur>, ErreurApi> {
    let conversion = demandes.iter().any(|demande| demande.devise != devise);
    if !conversion && devise == etablissement.devise {
        return Ok(None);
    }
    if conversion && saisie.exchange_rate_id.is_none() {
        return Err(ErreurApi::regle(
            "EXCHANGE_RATE_REQUIRED",
            "Ce paiement convertit une devise : indiquez le taux affiché à l'utilisateur.",
        )
        .avec_details(vec!["exchange_rate_id : taux de change manquant.".into()]));
    }
    let taux = exiger_taux(op, saisie.exchange_rate_id, recu_le).await?;
    verrouiller_taux(op, taux.id).await?;
    Ok(Some(taux))
}

struct Ecriture<'a> {
    id: Uuid,
    annee: Uuid,
    saisie: &'a SaisiePaiement,
    valide: &'a PaiementValide,
    payeur: &'a Payeur,
    recu_le: Option<NaiveDate>,
    versement: &'a Versement,
    taux: Option<&'a TauxEnVigueur>,
    repartition: &'a Repartition,
    etablissement: &'a Etablissement,
}

impl Ecriture<'_> {
    /// Écrit le paiement et ses suites ; rend le numéro du reçu.
    async fn ecrire(&self, op: &mut Operation<'_>) -> Result<String, ErreurApi> {
        let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
        let caisse = self.versement.caisse.as_ref();
        let numero = op
            .numero("payment", self.etablissement.annee_civile())
            .await?;
        sqlx::query(
            "INSERT INTO payments
                 (id, tenant_id, academic_year_id, number, student_id, payer_name, amount_minor,
                  currency, payment_method_id, cash_register_id, cash_session_id, reference,
                  exchange_rate_id, base_currency, base_amount_minor, cashier_user_id,
                  payer_type, payer_person_id, paid_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                     $18, coalesce(($19::date + time '12:00') AT TIME ZONE $20, now()))",
        )
        .bind(self.id)
        .bind(tenant_id)
        .bind(self.annee)
        .bind(&numero)
        .bind(self.saisie.student_id)
        .bind(&self.payeur.nom)
        .bind(self.saisie.amount_minor)
        .bind(self.valide.devise.code())
        .bind(self.versement.mode.id)
        .bind(caisse.map(|caisse| caisse.id))
        .bind(caisse.map(|caisse| caisse.session))
        .bind(&self.versement.reference)
        .bind(self.taux.map(|taux| taux.id))
        .bind(self.etablissement.devise.code())
        .bind(self.repartition.montant_reference)
        .bind(user_id)
        .bind(&self.payeur.genre)
        .bind(self.payeur.personne)
        .bind(self.recu_le)
        .bind(&self.etablissement.fuseau)
        .execute(&mut **op)
        .await?;
        inserer_affectations(
            op,
            self.id,
            self.taux.map(|taux| taux.id),
            &self.repartition.affectations,
        )
        .await?;
        if self.repartition.credit > 0 {
            sqlx::query(
                "INSERT INTO student_credits
                     (id, tenant_id, student_id, source_payment_id, currency, amount_minor,
                      remaining_minor)
                 VALUES ($1, $2, $3, $4, $5, $6, $6)",
            )
            .bind(Uuid::now_v7())
            .bind(tenant_id)
            .bind(self.saisie.student_id)
            .bind(self.id)
            .bind(self.valide.devise.code())
            .bind(self.repartition.credit)
            .execute(&mut **op)
            .await?;
        }
        let factures: Vec<Uuid> = self
            .repartition
            .affectations
            .iter()
            .map(|affectation| affectation.facture)
            .collect();
        recalculer_factures(op, &factures).await?;
        recus::emettre(op, self.id, self.etablissement).await
    }

    fn audit(&self, fiche: &Value, recu: &str) -> Value {
        json!({
            "number": fiche["number"],
            "receipt_number": recu,
            "student_id": self.saisie.student_id,
            "amount_minor": self.saisie.amount_minor,
            "currency": self.valide.devise,
            "base_amount_minor": self.repartition.montant_reference,
            "base_currency": self.etablissement.devise,
            "exchange_rate": self.taux.map(TauxEnVigueur::json),
            "payment_method": self.versement.mode.name,
            "cash_session_id": self.versement.caisse.as_ref().map(|caisse| caisse.session),
            "reference": self.versement.reference,
            "payer_type": self.payeur.genre,
            "payer_person_id": self.payeur.personne,
            "received_on": self.recu_le,
            "allocations": self.repartition.affectations.iter().map(|a| json!({
                "invoice_id": a.facture,
                "amount_payment_minor": a.montant_paiement,
                "amount_invoice_minor": a.montant_facture,
            })).collect::<Vec<_>>(),
            "credit_minor": self.repartition.credit,
        })
    }
}

/// Prévient l'élève et ses tuteurs vérifiés. Aucun montant dans le message : il
/// se lit dans l'application, après contrôle des droits.
pub async fn prevenir_famille(
    op: &mut Operation<'_>,
    eleve: Uuid,
    evenement: &str,
    titre: &str,
    debut: &str,
    paiement: Uuid,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let comptes = comptes_des_eleves(&mut *op, tenant_id, &[eleve]).await?;
    if comptes.is_empty() {
        return Ok(());
    }
    let nom: String = sqlx::query_scalar(concat!(
        "SELECT ",
        crate::commun::nom_personne!(),
        " FROM students s JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
         WHERE s.tenant_id = $1 AND s.id = $2"
    ))
    .bind(tenant_id)
    .bind(eleve)
    .fetch_one(&mut **op)
    .await?;
    op.notifier(
        &comptes,
        &Notification {
            type_code: evenement,
            titre,
            corps: &format!("{debut} {nom}."),
            lien: Some("/famille"),
            donnees: json!({ "student_id": eleve, "payment_id": paiement }),
        },
    )
    .await?;
    Ok(())
}
