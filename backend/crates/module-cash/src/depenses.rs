//! Dépenses (US-13-03) : brouillon, soumission, décision par une autre personne,
//! paiement. Une dépense soumise ne change plus de montant ; payée, elle ne se
//! corrige que par une contre-écriture motivée. Au-delà du montant choisi par
//! l'école (FR-FIN-015), deux personnes l'approuvent, en plus de son auteur.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use chrono::NaiveDate;
use kernel::Devise;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::notifier::{Notification, comptes_avec_roles};
use socle::{
    Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Pagination, Resultat, page,
};
use uuid::Uuid;

use crate::commun::{
    Controle, Etablissement, annee_close, annee_scolaire, devise, exiger_autre_personne,
    exiger_taux, motif, pour_audit, verrouiller_taux,
};
use crate::paiements::Motif;
use crate::remboursements::{Refus, SaisieVersement};
use crate::versement::{Sens, controler, reserver_retour};

const INTROUVABLE: &str = "Dépense introuvable.";
const PORTEE_PAIEMENT: &str = "finance.expense.pay";
const PORTEE_CREATION: &str = "finance.expense.create";
/// Rôles système qui détiennent `expense.manage`.
const DECIDEURS: &[&str] = &["PROMOTEUR", "COMPTABLE"];
const NON_AUDITES: &[&str] = &[
    "created_by",
    "first_approved_by",
    "decided_by",
    "paid_by",
    "reversed_by",
    "documents",
    "year",
];

/// Paramètres 1 à 8 : établissement, dépense, statut, catégorie, devise, du,
/// au, recherche.
macro_rules! conditions {
    () => {
        "d.tenant_id = $1 AND ($2::uuid IS NULL OR d.id = $2)
         AND ($3::text IS NULL OR d.status = $3) AND ($4::uuid IS NULL OR d.category_id = $4)
         AND ($5::text IS NULL OR d.currency = $5)
         AND ($6::date IS NULL OR d.expense_date >= $6)
         AND ($7::date IS NULL OR d.expense_date <= $7)
         AND ($8::text IS NULL OR d.number ILIKE $8 OR d.vendor ILIKE $8 OR d.description ILIKE $8)"
    };
}

/// Tri de la liste, `$11` ; les montants se rangent dans leur devise.
macro_rules! ordre {
    ($t:literal) => {
        concat!(
            " ORDER BY CASE WHEN $11 IN ('amount_minor', '-amount_minor') THEN ",
            $t,
            ".currency END DESC,
                CASE WHEN $11 = 'amount_minor' THEN ",
            $t,
            ".amount_minor END ASC,
                CASE WHEN $11 = '-amount_minor' THEN ",
            $t,
            ".amount_minor END DESC,
                CASE WHEN $11 = 'number' THEN ",
            $t,
            ".number END ASC,
                CASE WHEN $11 = '-number' THEN ",
            $t,
            ".number END DESC,
                CASE WHEN $11 = 'expense_date' THEN ",
            $t,
            ".expense_date END ASC,
                ",
            $t,
            ".expense_date DESC, ",
            $t,
            ".id DESC"
        )
    };
}

const LIRE: &str = concat!(
    "WITH x AS (SELECT d.* FROM expenses d WHERE ",
    conditions!(),
    ordre!("d"),
    " LIMIT $9 OFFSET $10),
     auteurs AS (SELECT * FROM libelles_comptes(ARRAY(
        SELECT created_by FROM x UNION SELECT decided_by FROM x WHERE decided_by IS NOT NULL
         UNION SELECT first_approved_by FROM x WHERE first_approved_by IS NOT NULL
         UNION SELECT paid_by FROM x WHERE paid_by IS NOT NULL
         UNION SELECT reversed_by FROM x WHERE reversed_by IS NOT NULL)))
     SELECT jsonb_build_object(
        'id', x.id, 'number', x.number, 'status', x.status, 'version', x.version,
        'category', jsonb_build_object('id', c.id, 'name', c.name),
        'vendor', x.vendor, 'description', x.description,
        'amount_minor', x.amount_minor, 'currency', x.currency,
        'base_amount_minor', x.base_amount_minor,
        'base_currency', (SELECT base_currency FROM tenant_courant()),
        'exchange_rate', (SELECT jsonb_build_object('id', t.id, 'from_currency', t.from_currency,
                'to_currency', t.to_currency, 'rate', t.rate::text, 'effective_at', t.effective_at)
            FROM exchange_rates t WHERE t.tenant_id = x.tenant_id AND t.id = x.exchange_rate_id),
        'expense_date', x.expense_date, 'created_at', x.created_at,
        'year', (SELECT jsonb_build_object('id', y.id, 'name', y.name, 'status', y.status)
            FROM academic_years y WHERE y.tenant_id = x.tenant_id AND y.id = x.academic_year_id),
        'created_by', jsonb_build_object('user_id', x.created_by, 'label', a.label),
        'approvals_required', x.approvals_required,
        'first_approved_by', CASE WHEN x.first_approved_by IS NOT NULL
            THEN jsonb_build_object('user_id', x.first_approved_by, 'label', h.label) END,
        'first_approved_at', x.first_approved_at,
        'decided_by', CASE WHEN x.decided_by IS NOT NULL
            THEN jsonb_build_object('user_id', x.decided_by, 'label', b.label) END,
        'decided_at', x.decided_at, 'decision_note', x.decision_note,
        'paid_by', CASE WHEN x.paid_by IS NOT NULL
            THEN jsonb_build_object('user_id', x.paid_by, 'label', p.label) END,
        'paid_at', x.paid_at,
        'method', CASE WHEN m.id IS NOT NULL
            THEN jsonb_build_object('id', m.id, 'name', m.name, 'kind', m.kind) END,
        'reference', x.payment_reference,
        'cash_register', CASE WHEN g.id IS NOT NULL
            THEN jsonb_build_object('id', g.id, 'name', g.name) END,
        'reversed_by', CASE WHEN x.reversed_by IS NOT NULL
            THEN jsonb_build_object('user_id', x.reversed_by, 'label', r.label) END,
        'reversed_at', x.reversed_at, 'reversal_reason', x.reversal_reason,
        'document_id', x.document_id,
        'documents', (SELECT coalesce(jsonb_agg(jsonb_build_object('id', o.id, 'title', o.title,
                'status', o.status) ORDER BY o.created_at), '[]'::jsonb)
            FROM documents o
           WHERE o.tenant_id = x.tenant_id AND o.status <> 'deleted'
             AND ((o.owner_type = 'expense' AND o.owner_id = x.id) OR o.id = x.document_id)))
     FROM x
     JOIN expense_categories c ON c.tenant_id = x.tenant_id AND c.id = x.category_id
     LEFT JOIN payment_methods m ON m.tenant_id = x.tenant_id AND m.id = x.payment_method_id
     LEFT JOIN cash_sessions k ON k.tenant_id = x.tenant_id AND k.id = x.cash_session_id
     LEFT JOIN cash_registers g ON g.tenant_id = k.tenant_id AND g.id = k.cash_register_id
     LEFT JOIN auteurs a ON a.user_id = x.created_by
     LEFT JOIN auteurs b ON b.user_id = x.decided_by
     LEFT JOIN auteurs p ON p.user_id = x.paid_by
     LEFT JOIN auteurs r ON r.user_id = x.reversed_by
     LEFT JOIN auteurs h ON h.user_id = x.first_approved_by",
    ordre!("x")
);

const TOTAUX: &str = concat!(
    "SELECT d.currency, d.status, count(*), sum(d.amount_minor)::bigint
       FROM expenses d WHERE ",
    conditions!(),
    " GROUP BY d.currency, d.status ORDER BY d.currency, d.status"
);

#[derive(Debug, Default, Deserialize)]
pub struct Filtres {
    q: Option<String>,
    status: Option<String>,
    category_id: Option<Uuid>,
    currency: Option<String>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    sort: Option<String>,
}

macro_rules! lier {
    ($requete:expr, $tenant:expr, $id:expr, $filtres:expr) => {
        $requete
            .bind($tenant)
            .bind($id)
            .bind(&$filtres.status)
            .bind($filtres.category_id)
            .bind(&$filtres.currency)
            .bind($filtres.from)
            .bind($filtres.to)
            .bind(
                $filtres
                    .q
                    .as_deref()
                    .map(str::trim)
                    .filter(|q| !q.is_empty())
                    .map(motif),
            )
    };
}

async fn charger(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
    filtres: &Filtres,
    limite: i64,
    decalage: i64,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(lier!(sqlx::query_scalar(LIRE), tenant_id, id, filtres)
        .bind(limite)
        .bind(decalage)
        .bind(filtres.sort.as_deref().unwrap_or_default())
        .fetch_all(&mut **op)
        .await?)
}

async fn fiche(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    charger(op, Some(id), &Filtres::default(), 1, 0)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable(INTROUVABLE))
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.read").await?;
    let totaux: Vec<(String, String, i64, i64)> = lier!(
        sqlx::query_as(TOTAUX),
        acteur.tenant_id(),
        None::<Uuid>,
        filtres
    )
    .fetch_all(&mut *op)
    .await?;
    let items = charger(
        &mut op,
        None,
        &filtres,
        pagination.limite(),
        pagination.decalage(),
    )
    .await?;
    op.valider().await?;
    let total = totaux.iter().map(|ligne| ligne.2).sum();
    let mut corps = page(items, total, &pagination);
    corps["totals"] = totaux
        .iter()
        .map(|(currency, status, count, montant)| {
            json!({ "currency": currency, "status": status, "count": count, "amount_minor": montant })
        })
        .collect();
    Ok(Json(corps).into_response())
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.read").await?;
    let corps = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Saisie {
    category_id: Uuid,
    vendor: Option<String>,
    description: String,
    amount_minor: i64,
    currency: String,
    expense_date: NaiveDate,
    exchange_rate_id: Option<Uuid>,
    document_id: Option<Uuid>,
    /// Création : soumet aussitôt la dépense à approbation.
    #[serde(default)]
    submit: bool,
    /// Modification : version lue.
    version: Option<i64>,
}

struct Valide {
    fournisseur: Option<String>,
    description: String,
    devise: Devise,
    taux: Option<Uuid>,
    reference: i64,
}

impl Saisie {
    async fn verifier(&self, op: &mut Operation<'_>) -> Result<Valide, ErreurApi> {
        let etablissement = Etablissement::lire(op).await?;
        let mut controle = Controle::default();
        let fournisseur = controle.facultatif("vendor", self.vendor.as_deref(), 150);
        let description = controle.texte("description", &self.description, 3, 500);
        controle.montant("amount_minor", self.amount_minor, 1);
        let devise = controle.devise("currency", &self.currency);
        if self.expense_date > etablissement.jour {
            controle.refuser("expense_date", "la date ne peut pas être future.");
        }
        controle.conclure()?;
        let tenant_id = op.acteur.tenant_id();
        let categorie: Option<bool> = sqlx::query_scalar(
            "SELECT active FROM expense_categories WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(self.category_id)
        .fetch_optional(&mut **op)
        .await?;
        match categorie {
            None => return Err(ErreurApi::introuvable("Catégorie introuvable.")),
            Some(false) => {
                return Err(ErreurApi::validation(vec![
                    "category_id : cette catégorie est désactivée.".into(),
                ]));
            }
            Some(true) => {}
        }
        if let Some(document) = self.document_id
            && !module_document::acces::est_lisible(op, document).await?
        {
            return Err(ErreurApi::introuvable("Document introuvable."));
        }
        let (taux, reference) = if devise == etablissement.devise {
            (None, self.amount_minor)
        } else {
            let taux = exiger_taux(op, self.exchange_rate_id, None).await?;
            let reference = taux
                .taux
                .convertir(self.amount_minor, devise)
                .ok_or_else(|| {
                    ErreurApi::validation(vec![
                        "amount_minor : ce montant est trop élevé pour être converti.".into(),
                    ])
                })?;
            (Some(taux.id), reference)
        };
        Ok(Valide {
            fournisseur,
            description,
            devise,
            taux,
            reference,
        })
    }
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    // La clé est facultative pour un brouillon, qui n'engage aucun paiement.
    let cle = entetes
        .get("idempotency-key")
        .and_then(|valeur| valeur.to_str().ok())
        .map(str::trim)
        .filter(|cle| (8..=128).contains(&cle.len()))
        .map(|cle| CleIdempotence(cle.to_string()));
    if let Some(cle) = &cle
        && let Some(reponse) = op.reprendre(PORTEE_CREATION, cle, &saisie).await?
    {
        return Ok(reponse);
    }
    let valide = saisie.verifier(&mut op).await?;
    let annee = annee_scolaire(&mut op, None).await?;
    let etablissement = Etablissement::lire(&mut op).await?;
    let numero = op.numero("expense", etablissement.annee_civile()).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO expenses
             (id, tenant_id, academic_year_id, number, category_id, vendor, description,
              amount_minor, currency, exchange_rate_id, base_amount_minor, expense_date,
              document_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(annee)
    .bind(&numero)
    .bind(saisie.category_id)
    .bind(&valide.fournisseur)
    .bind(&valide.description)
    .bind(saisie.amount_minor)
    .bind(valide.devise.code())
    .bind(valide.taux)
    .bind(valide.reference)
    .bind(saisie.expense_date)
    .bind(saisie.document_id)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    let mut corps = fiche(&mut op, id).await?;
    op.auditer(
        "expense.created",
        "expense",
        Some(id),
        None,
        Some(&pour_audit(&corps, NON_AUDITES)),
    )
    .await?;
    if saisie.submit {
        corps = passer_soumise(&mut op, id, &numero).await?;
    }
    let reponse = match &cle {
        Some(cle) => {
            op.memoriser(PORTEE_CREATION, cle, StatusCode::CREATED, corps)
                .await?
        }
        None => (StatusCode::CREATED, Json(corps)).into_response(),
    };
    op.valider().await?;
    Ok(reponse)
}

#[derive(Debug, sqlx::FromRow)]
struct EnCours {
    number: String,
    academic_year_id: Uuid,
    amount_minor: i64,
    currency: String,
    exchange_rate_id: Option<Uuid>,
    status: String,
    created_by: Uuid,
    approvals_required: i16,
    first_approved_by: Option<Uuid>,
    cash_session_id: Option<Uuid>,
    version: i64,
}

impl EnCours {
    /// Seul l'auteur modifie et soumet : sinon un collègue pourrait changer une
    /// dépense puis approuver sa propre modification.
    fn exiger_auteur(&self, acteur: &Acteur) -> Result<(), ErreurApi> {
        if self.created_by == acteur.user_id() {
            return Ok(());
        }
        Err(ErreurApi::regle(
            "EXPENSE_AUTHOR_ONLY",
            "Seul l'auteur de cette dépense peut la modifier ou la soumettre.",
        ))
    }

    fn exiger_statut(&self, attendus: &[&str], message: &'static str) -> Result<(), ErreurApi> {
        if attendus.contains(&self.status.as_str()) {
            return Ok(());
        }
        Err(ErreurApi::conflit("EXPENSE_STATUS_CONFLICT", message)
            .avec_donnees(json!({ "status": self.status })))
    }
}

async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<EnCours, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(
        "SELECT number, academic_year_id, amount_minor, currency, exchange_rate_id, status,
                created_by, approvals_required, first_approved_by, cash_session_id, version
         FROM expenses WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable(INTROUVABLE))
}

/// Une année clôturée garde ses totaux (BR-FIN-11) : une dépense ne s'y engage ni
/// ne s'y corrige plus. Déjà approuvée, elle se paie encore, car l'école la doit.
async fn exiger_annee_ouverte(op: &mut Operation<'_>, depense: &EnCours) -> Result<(), ErreurApi> {
    if annee_close(op, depense.academic_year_id).await? {
        return Err(ErreurApi::conflit(
            "YEAR_CLOSED",
            "L'année scolaire de cette dépense est clôturée : elle ne change plus.",
        ));
    }
    Ok(())
}

/// Corrige un brouillon, ou une dépense refusée qui redevient un brouillon.
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    let depense = verrouiller(&mut op, id).await?;
    depense.exiger_auteur(&acteur)?;
    depense.exiger_statut(
        &["draft", "rejected"],
        "Une dépense soumise ne se modifie plus.",
    )?;
    exiger_annee_ouverte(&mut op, &depense).await?;
    if saisie.version != Some(depense.version) {
        return Err(ErreurApi::version_perimee());
    }
    let valide = saisie.verifier(&mut op).await?;
    let avant = fiche(&mut op, id).await?;
    sqlx::query(
        "UPDATE expenses
            SET category_id = $3, vendor = $4, description = $5, amount_minor = $6, currency = $7,
                exchange_rate_id = $8, base_amount_minor = $9, expense_date = $10,
                document_id = $11, status = 'draft', approvals_required = 1,
                first_approved_by = NULL, first_approved_at = NULL, decided_by = NULL,
                decided_at = NULL, decision_note = NULL, updated_at = now(), version = version + 1
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(saisie.category_id)
    .bind(&valide.fournisseur)
    .bind(&valide.description)
    .bind(saisie.amount_minor)
    .bind(valide.devise.code())
    .bind(valide.taux)
    .bind(valide.reference)
    .bind(saisie.expense_date)
    .bind(saisie.document_id)
    .execute(&mut *op)
    .await?;
    let mut apres = fiche(&mut op, id).await?;
    op.auditer(
        "expense.updated",
        "expense",
        Some(id),
        Some(&pour_audit(&avant, NON_AUDITES)),
        Some(&pour_audit(&apres, NON_AUDITES)),
    )
    .await?;
    if saisie.submit {
        apres = passer_soumise(&mut op, id, &depense.number).await?;
    }
    op.valider().await?;
    Ok(Json(apres).into_response())
}

pub async fn soumettre(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    let depense = verrouiller(&mut op, id).await?;
    depense.exiger_auteur(&acteur)?;
    depense.exiger_statut(&["draft"], "Seul un brouillon peut être soumis.")?;
    exiger_annee_ouverte(&mut op, &depense).await?;
    let corps = passer_soumise(&mut op, id, &depense.number).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

async fn passer_soumise(
    op: &mut Operation<'_>,
    id: Uuid,
    numero: &str,
) -> Result<Value, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    // Le nombre d'approbations se fixe ici : une règle changée ensuite ne vaut que
    // pour les dépenses suivantes.
    let approbations: i16 = sqlx::query_scalar(
        "UPDATE expenses d
            SET status = 'submitted', updated_at = now(), version = version + 1,
                approvals_required = CASE WHEN EXISTS (
                    SELECT 1 FROM finance_settings r
                     WHERE r.tenant_id = d.tenant_id
                       AND d.base_amount_minor > r.expense_threshold_minor) THEN 2 ELSE 1 END
          WHERE d.tenant_id = $1 AND d.id = $2 RETURNING d.approvals_required",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut **op)
    .await?;
    op.auditer(
        "expense.submitted",
        "expense",
        Some(id),
        Some(&json!({ "status": "draft" })),
        Some(&json!({ "status": "submitted", "approvals_required": approbations })),
    )
    .await?;
    prevenir_les_decideurs(op, id, numero, &[user_id]).await?;
    fiche(op, id).await
}

/// `sauf` : les personnes qui ne peuvent pas décider, l'auteur et, pour le second
/// accord, celle qui a donné le premier.
async fn prevenir_les_decideurs(
    op: &mut Operation<'_>,
    id: Uuid,
    numero: &str,
    sauf: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut decideurs = comptes_avec_roles(&mut *op, tenant_id, DECIDEURS).await?;
    decideurs.retain(|compte| !sauf.contains(compte));
    op.notifier(
        &decideurs,
        &Notification {
            type_code: "expense.submitted",
            titre: "Dépense à approuver",
            corps: &format!("La dépense {numero} attend votre décision."),
            lien: Some("/finances/depenses?status=submitted"),
            donnees: json!({ "expense_id": id }),
        },
    )
    .await?;
    Ok(())
}

pub async fn approuver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    let depense = verrouiller(&mut op, id).await?;
    depense.exiger_statut(
        &["submitted"],
        "Seule une dépense soumise peut être approuvée.",
    )?;
    exiger_annee_ouverte(&mut op, &depense).await?;
    exiger_autre_personne(depense.created_by, acteur.user_id())?;
    if depense.approvals_required == 2 {
        match depense.first_approved_by {
            None => {
                let corps = premier_accord(&mut op, id, &depense).await?;
                op.valider().await?;
                return Ok(Json(corps).into_response());
            }
            Some(premiere) if premiere == acteur.user_id() => {
                return Err(ErreurApi::conflit(
                    "SEPARATION_OF_DUTIES",
                    "Vous avez déjà approuvé cette dépense : une autre personne doit donner le second accord.",
                ));
            }
            Some(_) => {}
        }
    }
    // À partir d'ici, montant, taux et équivalent sont définitifs (modèle § 9.3).
    if let Some(taux) = depense.exchange_rate_id {
        verrouiller_taux(&mut op, taux).await?;
    }
    let corps = decider(&mut op, id, &depense, "approved", None).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Premier de deux accords : la dépense reste à approuver par une autre personne.
async fn premier_accord(
    op: &mut Operation<'_>,
    id: Uuid,
    depense: &EnCours,
) -> Result<Value, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    sqlx::query(
        "UPDATE expenses SET first_approved_by = $3, first_approved_at = now(),
                updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(user_id)
    .execute(&mut **op)
    .await?;
    op.auditer(
        "expense.first_approved",
        "expense",
        Some(id),
        None,
        Some(&json!({
            "number": depense.number, "amount_minor": depense.amount_minor,
            "currency": depense.currency, "approvals": 1,
            "approvals_required": depense.approvals_required,
        })),
    )
    .await?;
    prevenir_les_decideurs(op, id, &depense.number, &[depense.created_by, user_id]).await?;
    fiche(op, id).await
}

pub async fn refuser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Refus>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    let mut controle = Controle::default();
    let note = controle.texte("note", &saisie.note, 5, 500);
    controle.conclure()?;
    let depense = verrouiller(&mut op, id).await?;
    depense.exiger_statut(
        &["submitted", "approved"],
        "Cette dépense ne peut plus être refusée.",
    )?;
    exiger_autre_personne(depense.created_by, acteur.user_id())?;
    let corps = decider(&mut op, id, &depense, "rejected", Some(&note)).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

async fn decider(
    op: &mut Operation<'_>,
    id: Uuid,
    depense: &EnCours,
    statut: &str,
    note: Option<&str>,
) -> Result<Value, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    sqlx::query(
        "UPDATE expenses SET status = $3, decided_by = $4, decided_at = now(), decision_note = $5,
                updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(statut)
    .bind(user_id)
    .bind(note)
    .execute(&mut **op)
    .await?;
    let (action, decision) = if statut == "approved" {
        ("expense.approved", "approuvée")
    } else {
        ("expense.rejected", "refusée")
    };
    op.auditer(
        action,
        "expense",
        Some(id),
        Some(&json!({ "status": depense.status })),
        Some(&json!({
            "status": statut,
            "number": depense.number,
            "amount_minor": depense.amount_minor,
            "currency": depense.currency,
            "note": note,
        })),
    )
    .await?;
    op.notifier(
        &[depense.created_by],
        &Notification {
            type_code: "expense.decided",
            titre: "Décision sur une dépense",
            corps: &format!("La dépense {} a été {decision}.", depense.number),
            lien: Some("/finances/depenses"),
            donnees: json!({ "expense_id": id, "status": statut }),
        },
    )
    .await?;
    fiche(op, id).await
}

pub async fn payer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    cle: CleIdempotence,
    Corps(saisie): Corps<SaisieVersement>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    if let Some(reponse) = op.reprendre(PORTEE_PAIEMENT, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let depense = verrouiller(&mut op, id).await?;
    depense.exiger_statut(
        &["approved"],
        "Seule une dépense approuvée et non payée peut être payée.",
    )?;
    let versement = controler(
        &mut op,
        Sens::Sortie,
        depense.amount_minor,
        devise(&depense.currency)?,
        saisie.moyen(),
    )
    .await?;
    sqlx::query(
        "UPDATE expenses
            SET status = 'paid', paid_by = $3, paid_at = now(), payment_method_id = $4,
                payment_reference = $5, cash_session_id = $6, updated_at = now(),
                version = version + 1
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .bind(versement.mode.id)
    .bind(&versement.reference)
    .bind(versement.caisse.as_ref().map(|caisse| caisse.session))
    .execute(&mut *op)
    .await?;
    op.auditer(
        "expense.paid",
        "expense",
        Some(id),
        Some(&json!({ "status": "approved" })),
        Some(&json!({
            "status": "paid",
            "number": depense.number,
            "amount_minor": depense.amount_minor,
            "currency": depense.currency,
            "payment_method": versement.mode.name,
            "reference": versement.reference,
            "cash_session_id": versement.caisse.as_ref().map(|caisse| caisse.session),
        })),
    )
    .await?;
    let corps = fiche(&mut op, id).await?;
    let reponse = op
        .memoriser(PORTEE_PAIEMENT, &cle, StatusCode::OK, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

#[derive(Debug, Deserialize)]
pub struct ContreEcriture {
    #[serde(flatten)]
    motif: Motif,
    /// Caisse qui reçoit les espèces rendues, si la dépense en était sortie.
    cash_register_id: Option<Uuid>,
}

/// Contre-passe une dépense payée : elle reste au journal, ne compte plus dans
/// les dépenses, et les espèces rendues entrent dans une caisse ouverte.
pub async fn contre_passer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    entetes: HeaderMap,
    Corps(saisie): Corps<ContreEcriture>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    let motif = saisie.motif.verifier()?;
    let depense = verrouiller(&mut op, id).await?;
    depense.exiger_statut(
        &["paid"],
        "Seule une dépense payée se corrige par une contre-écriture.",
    )?;
    exiger_annee_ouverte(&mut op, &depense).await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    let retour = match (depense.cash_session_id, saisie.cash_register_id) {
        (None, None) => None,
        (None, Some(_)) => {
            return Err(ErreurApi::validation(vec![
                "cash_register_id : cette dépense n'a pas été payée en espèces.".into(),
            ]));
        }
        (Some(_), None) => {
            return Err(ErreurApi::validation(vec![
                "cash_register_id : choisissez la caisse qui reçoit les espèces rendues.".into(),
            ]));
        }
        (Some(_), Some(caisse)) => Some(
            reserver_retour(
                &mut op,
                depense.amount_minor,
                devise(&depense.currency)?,
                caisse,
            )
            .await?,
        ),
    };
    sqlx::query(
        "UPDATE expenses
            SET status = 'reversed', reversed_at = now(), reversed_by = $3, reversal_reason = $4,
                reversal_session_id = $5, updated_at = now(), version = version + 1
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .bind(&motif)
    .bind(retour)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "expense.reversed",
        "expense",
        Some(id),
        Some(&json!({
            "status": "paid",
            "number": depense.number,
            "amount_minor": depense.amount_minor,
            "currency": depense.currency,
        })),
        Some(&json!({ "status": "reversed", "reason": motif, "cash_session_id": retour })),
    )
    .await?;
    let corps = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
