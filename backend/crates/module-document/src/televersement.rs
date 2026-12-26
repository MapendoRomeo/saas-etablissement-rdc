//! Dépôt d'un document : réservation d'une URL, puis finalisation après envoi
//! du fichier au stockage (US-15-01).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use kernel::TenantId;
use kernel::texte::normaliser;
use serde::Deserialize;
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::Services;
use crate::acces::{DEPOT, Droits};
use crate::analyse::{EVENEMENT_DEMANDE, EVENEMENT_RECU};
use crate::fichier::{TAILLE_MAX, TypeFichier, assainir_nom, extension_trompeuse};
use crate::gestion::{
    CATEGORIES, Capacites, SANS_STOCKAGE, charger, est_sensible, presenter, stockage_indisponible,
};
use crate::stockage::{Apercu, ErreurStockage, VALIDITE_DEPOT};

/// Dépôts ouverts en même temps par un même compte.
const DEPOTS_OUVERTS_MAX: i64 = 30;

#[derive(Debug, Deserialize)]
pub struct Saisie {
    owner_type: String,
    owner_id: Option<Uuid>,
    category: String,
    title: Option<String>,
    original_filename: String,
    mime_type: String,
    size_bytes: i64,
    access_level: Option<String>,
}

struct Demande {
    owner_type: String,
    owner_id: Option<Uuid>,
    categorie: &'static str,
    titre: String,
    nom: String,
    type_fichier: TypeFichier,
    taille: i64,
    niveau: &'static str,
    recherche: String,
}

fn valider(saisie: Saisie) -> Result<Demande, ErreurApi> {
    let mut erreurs = Vec::new();
    let entite_connue = matches!(
        saisie.owner_type.as_str(),
        "school"
            | "student"
            | "employee"
            | "contract"
            | "expense"
            | "justification"
            | "class"
            | "payment"
            | "discount"
    );
    if !entite_connue {
        erreurs.push("owner_type : type d'entité inconnu.".to_string());
    } else if (saisie.owner_type == "school") != saisie.owner_id.is_none() {
        erreurs
            .push("owner_id : obligatoire, sauf pour un document de l'établissement.".to_string());
    }
    let categorie = CATEGORIES.iter().find(|c| c.code == saisie.category);
    match categorie {
        None => erreurs.push("category : catégorie inconnue.".to_string()),
        Some(c)
            if entite_connue
                && !c.entites.is_empty()
                && !c.entites.contains(&saisie.owner_type.as_str()) =>
        {
            erreurs.push(format!(
                "category : « {} » ne s'applique pas à cette entité.",
                c.libelle
            ));
        }
        Some(_) => {}
    }
    let type_fichier = TypeFichier::depuis_mime(saisie.mime_type.trim());
    match type_fichier {
        None => erreurs.push("mime_type : seuls les fichiers PDF, JPEG et PNG sont admis.".into()),
        Some(t) if extension_trompeuse(&saisie.original_filename, t) => {
            erreurs.push(format!(
                "original_filename : l'extension ne correspond pas à un fichier {}.",
                t.libelle()
            ));
        }
        Some(_) => {}
    }
    if saisie.original_filename.chars().count() > 255 {
        erreurs.push("original_filename : 255 caractères au plus.".to_string());
    }
    if saisie.size_bytes < 1 {
        erreurs.push("size_bytes : le fichier est vide.".to_string());
    } else if saisie.size_bytes > TAILLE_MAX {
        erreurs.push("size_bytes : le fichier dépasse 20 Mo.".to_string());
    }
    // Identité, santé et contrats sont toujours réservés : le client n'a pas à le
    // savoir, mais une demande contraire est refusée plutôt que corrigée.
    let sensible = est_sensible(&saisie.owner_type, &saisie.category);
    let niveau = match (saisie.access_level.as_deref(), sensible) {
        (None | Some("restricted"), true) => "restricted",
        (Some(_), true) => {
            erreurs.push(
                "access_level : une pièce d'identité, un document médical, un contrat ou une \
                 preuve de paiement des salaires est toujours réservé."
                    .into(),
            );
            "restricted"
        }
        (None | Some("staff"), false) => "staff",
        (Some("restricted"), false) => "restricted",
        (Some("family"), false) if matches!(saisie.owner_type.as_str(), "student" | "class") => {
            "family"
        }
        (Some("family"), false) => {
            erreurs.push(
                "access_level : seul un document d'un élève ou d'une classe se partage avec les \
                 familles."
                    .into(),
            );
            "staff"
        }
        (Some(_), false) => {
            erreurs.push("access_level : niveau d'accès inconnu.".to_string());
            "staff"
        }
    };
    let (Some(categorie), Some(type_fichier), true) = (categorie, type_fichier, erreurs.is_empty())
    else {
        return Err(ErreurApi::validation(erreurs));
    };
    let nom = assainir_nom(&saisie.original_filename, type_fichier);
    let titre = saisie
        .title
        .as_deref()
        .map(|titre| titre.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|titre| !titre.is_empty())
        .unwrap_or_else(|| {
            nom.rsplit_once('.')
                .map_or(nom.as_str(), |(base, _)| base)
                .to_string()
        });
    if titre.chars().count() > 160 || titre.chars().any(char::is_control) {
        return Err(ErreurApi::validation(vec![
            "title : le titre compte 160 caractères au plus.".to_string(),
        ]));
    }
    Ok(Demande {
        recherche: normaliser(&format!("{titre} {nom} {}", categorie.libelle)),
        owner_type: saisie.owner_type,
        owner_id: saisie.owner_id,
        categorie: categorie.code,
        titre,
        nom,
        type_fichier,
        taille: saisie.size_bytes,
        niveau,
    })
}

/// L'entité existe et l'acteur pourrait lire le document qu'il dépose : hors
/// périmètre, `404` ; niveau de confidentialité trop élevé, `403`. Lire un
/// paiement ou une remise ne suffit pas pour y joindre une pièce : il faut le
/// droit d'agir dessus, celui qui ouvre leurs pièces restreintes.
async fn verifier_entite(
    op: &mut Operation<'_>,
    droits: &Droits,
    demande: &Demande,
) -> Result<(), ErreurApi> {
    if demande.owner_type == "school" && !droits.vaut_partout(DEPOT) {
        return Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            "Votre rôle est limité à certaines classes : il ne permet pas de déposer un document \
             pour toute l'école.",
        ));
    }
    let tenant_id = op.acteur.tenant_id();
    let existe: bool = sqlx::query_scalar(
        "SELECT CASE $2
             WHEN 'school' THEN true
             WHEN 'student' THEN EXISTS (SELECT 1 FROM students
                  WHERE tenant_id = $1 AND id = $3)
             WHEN 'employee' THEN EXISTS (SELECT 1 FROM employees
                  WHERE tenant_id = $1 AND id = $3)
             WHEN 'contract' THEN EXISTS (SELECT 1 FROM contracts
                  WHERE tenant_id = $1 AND id = $3)
             WHEN 'expense' THEN EXISTS (SELECT 1 FROM expenses
                  WHERE tenant_id = $1 AND id = $3)
             WHEN 'class' THEN EXISTS (SELECT 1 FROM classes
                  WHERE tenant_id = $1 AND id = $3)
             WHEN 'justification' THEN EXISTS (SELECT 1 FROM absence_justifications
                  WHERE tenant_id = $1 AND id = $3)
             WHEN 'payment' THEN EXISTS (SELECT 1 FROM payments
                  WHERE tenant_id = $1 AND id = $3)
             WHEN 'discount' THEN EXISTS (SELECT 1 FROM discounts
                  WHERE tenant_id = $1 AND id = $3)
             ELSE false END",
    )
    .bind(tenant_id)
    .bind(&demande.owner_type)
    .bind(demande.owner_id)
    .fetch_one(&mut **op)
    .await?;
    let introuvable =
        || ErreurApi::introuvable("L'élément auquel rattacher ce document est introuvable.");
    if !existe {
        return Err(introuvable());
    }
    let agir = matches!(demande.owner_type.as_str(), "payment" | "discount");
    let exige = if agir { "restricted" } else { demande.niveau };
    for (niveau, categorie) in [("staff", "other"), (exige, demande.categorie)] {
        let accessible: bool = sqlx::query_scalar(concat!(
            "SELECT ",
            crate::condition_acces!(),
            " FROM (SELECT $1::uuid AS tenant_id, $6::text AS owner_type, $7::uuid AS owner_id,
                           $8::text AS access_level, $9::text AS category,
                           'pending'::text AS status) d"
        ))
        .bind(tenant_id)
        .bind(&droits.eleves)
        .bind(&droits.classes)
        .bind(droits.complet)
        .bind(&droits.permissions)
        .bind(&demande.owner_type)
        .bind(demande.owner_id)
        .bind(niveau)
        .bind(categorie)
        .fetch_one(&mut **op)
        .await?;
        if !accessible {
            return Err(if niveau == "staff" && categorie == "other" {
                introuvable()
            } else {
                ErreurApi::nouvelle(
                    StatusCode::FORBIDDEN,
                    "FORBIDDEN",
                    if agir {
                        "Votre rôle permet de consulter cet élément, pas d'y joindre une pièce."
                    } else {
                        "Votre rôle ne permet pas de déposer un document de ce niveau de \
                         confidentialité."
                    },
                )
            });
        }
    }
    Ok(())
}

pub async fn demander(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, DEPOT).await?;
    let demande = valider(saisie)?;
    let droits = Droits::charger(&mut op, DEPOT).await?;
    verifier_entite(&mut op, &droits, &demande).await?;
    let stockage = services
        .stockage
        .as_ref()
        .ok_or_else(|| stockage_indisponible(SANS_STOCKAGE))?;
    // Des demandes simultanées se suivent : chacune compte celles d'avant.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("documents/depots/{}", acteur.user_id()))
        .execute(&mut *op)
        .await?;
    let ouverts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM documents
          WHERE tenant_id = $1 AND uploaded_by = $2 AND status = 'pending'
            AND created_at > now() - make_interval(secs => $3)",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(f64::from(VALIDITE_DEPOT))
    .fetch_one(&mut *op)
    .await?;
    if ouverts >= DEPOTS_OUVERTS_MAX {
        return Err(ErreurApi::conflit(
            "TOO_MANY_UPLOADS",
            "Trop d'envois sont en cours. Terminez-les avant d'en commencer d'autres.",
        ));
    }

    let id = Uuid::now_v7();
    // Clé choisie par le serveur : ni le nom, ni le chemin du client.
    let chemin = format!("depot/{id}");
    sqlx::query(
        "INSERT INTO documents
             (id, tenant_id, owner_type, owner_id, category, title, original_filename, mime_type,
              size_bytes, storage_path, access_level, uploaded_by, search_text)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(&demande.owner_type)
    .bind(demande.owner_id)
    .bind(demande.categorie)
    .bind(&demande.titre)
    .bind(&demande.nom)
    .bind(demande.type_fichier.mime())
    .bind(demande.taille)
    .bind(&chemin)
    .bind(demande.niveau)
    .bind(acteur.user_id())
    .bind(&demande.recherche)
    .execute(&mut *op)
    .await?;
    // Le worker oubliera ce dépôt s'il n'est jamais finalisé.
    sqlx::query("SELECT outbox_publier($1, $2)")
        .bind(EVENEMENT_DEMANDE)
        .bind(json!({ "document_id": id }))
        .execute(&mut *op)
        .await?;
    op.auditer(
        "document.upload_requested",
        "document",
        Some(id),
        None,
        Some(&json!({
            "title": demande.titre,
            "category": demande.categorie,
            "access_level": demande.niveau,
            "mime_type": demande.type_fichier.mime(),
            "size_bytes": demande.taille,
            "owner_type": demande.owner_type,
            "owner_id": demande.owner_id,
        })),
    )
    .await?;
    let url = stockage
        .url_depot(TenantId::from_uuid(acteur.tenant_id()), &chemin)
        .map_err(|erreur| ErreurApi::interne(&erreur))?;
    let document = charger(&mut op, &droits, id).await?;
    let capacites = Capacites::de(&op, &droits);
    let vue = presenter(&mut op, vec![document], &capacites, &services)
        .await?
        .pop();
    op.valider().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "document": vue,
            "upload": {
                "method": "PUT",
                "url": url,
                "headers": { "Content-Type": demande.type_fichier.mime() },
                "expires_in": VALIDITE_DEPOT,
            },
        })),
    )
        .into_response())
}

/// Refus d'un fichier reçu : `(résultat enregistré, code, message)`.
type Refus = (&'static str, &'static str, &'static str);

fn controler(apercu: &Apercu, taille_annoncee: i64, mime: &str) -> Result<(), Refus> {
    if i64::try_from(apercu.taille).ok() != Some(taille_annoncee) {
        return Err((
            "size_mismatch",
            "FILE_SIZE_MISMATCH",
            "La taille du fichier reçu diffère de celle annoncée. Recommencez l'envoi.",
        ));
    }
    let reel = TypeFichier::detecter(&apercu.debut);
    if reel.is_none() || reel != TypeFichier::depuis_mime(mime) {
        return Err((
            "type_mismatch",
            "FILE_TYPE_MISMATCH",
            "Le contenu du fichier ne correspond pas à un PDF, un JPEG ou un PNG du type annoncé.",
        ));
    }
    Ok(())
}

/// Vérifie le fichier réellement reçu, puis le confie à l'analyse antivirus.
/// Rejouer une finalisation aboutie renvoie l'état courant.
pub async fn finaliser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, DEPOT).await?;
    let droits = Droits::charger(&mut op, DEPOT).await?;
    let document = charger(&mut op, &droits, id).await?;
    if document.uploaded_by != acteur.user_id() {
        return Err(ErreurApi::introuvable("Ce document est introuvable."));
    }
    if document.status != "pending" {
        let capacites = Capacites::de(&op, &droits);
        let vue = presenter(&mut op, vec![document], &capacites, &services)
            .await?
            .pop();
        op.valider().await?;
        return Ok(Json(vue).into_response());
    }
    let stockage = services
        .stockage
        .clone()
        .ok_or_else(|| stockage_indisponible(SANS_STOCKAGE))?;
    // Aucun appel réseau dans une transaction ouverte (architecture § 5.6).
    op.valider().await?;

    let tenant = TenantId::from_uuid(acteur.tenant_id());
    let verdict = match stockage.apercu(tenant, &document.storage_path).await {
        Ok(apercu) => controler(&apercu, document.size_bytes, &document.mime_type),
        Err(ErreurStockage::Absent) => {
            return Err(ErreurApi::conflit(
                "UPLOAD_MISSING",
                "Le fichier n'est pas arrivé au stockage. Reprenez l'envoi.",
            ));
        }
        Err(erreur) => {
            tracing::warn!(document_id = %id, %erreur, "document_stockage_indisponible");
            return Err(stockage_indisponible(
                "Le stockage des documents ne répond pas. Réessayez dans un instant.",
            ));
        }
    };

    let mut op = acteur.ouvrir(&etat, DEPOT).await?;
    let (statut, resultat) = match &verdict {
        Ok(()) => ("uploaded", None),
        Err((resultat, _, _)) => ("quarantined", Some(*resultat)),
    };
    let modifie = sqlx::query(
        "UPDATE documents SET status = $3, scan_result = $4, updated_at = now()
          WHERE tenant_id = $1 AND id = $2 AND status = 'pending'",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(statut)
    .bind(resultat)
    .execute(&mut *op)
    .await?
    .rows_affected()
        == 1;
    if modifie {
        match &verdict {
            Ok(()) => {
                sqlx::query("SELECT outbox_publier($1, $2)")
                    .bind(EVENEMENT_RECU)
                    .bind(json!({ "document_id": id }))
                    .execute(&mut *op)
                    .await?;
                op.auditer(
                    "document.uploaded",
                    "document",
                    Some(id),
                    None,
                    Some(&json!({
                        "mime_type": document.mime_type,
                        "size_bytes": document.size_bytes,
                    })),
                )
                .await?;
            }
            Err((resultat, _, _)) => {
                op.auditer(
                    "document.scanned",
                    "document",
                    Some(id),
                    None,
                    Some(&json!({ "status": "quarantined", "result": resultat })),
                )
                .await?;
            }
        }
    }
    let document = charger(&mut op, &droits, id).await?;
    let chemin = document.storage_path.clone();
    let capacites = Capacites::de(&op, &droits);
    let vue = presenter(&mut op, vec![document], &capacites, &services)
        .await?
        .pop();
    op.valider().await?;
    match verdict {
        Ok(()) => Ok(Json(vue).into_response()),
        Err((_, code, message)) => {
            if let Err(erreur) = stockage.vider(tenant, &chemin).await {
                tracing::warn!(document_id = %id, %erreur, "document_refuse_non_efface");
            }
            Err(ErreurApi::regle(code, message))
        }
    }
}
