//! Pièce d'un justificatif d'absence (FR-ATT-005) : l'école joint le certificat
//! qu'on lui remet, un parent celui de sa demande. Le fichier va droit au
//! stockage, puis à l'antivirus, comme tout document. Il est réservé : ne l'ouvrent
//! que les comptes qui traitent les justificatifs de la classe.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use kernel::TenantId;
use kernel::texte::normaliser;
use module_document::Services;
use module_document::analyse::{EVENEMENT_DEMANDE, EVENEMENT_RECU};
use module_document::fichier::{TAILLE_MAX, TypeFichier, assainir_nom, extension_trompeuse};
use module_document::gestion::{SANS_STOCKAGE, stockage_indisponible};
use module_document::stockage::{Apercu, ErreurStockage, VALIDITE_DEPOT};
use serde::Deserialize;
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::justificatifs::{Famille, relire};

/// Envois tentés pour un même justificatif, échecs compris.
const ENVOIS_MAX: i64 = 10;
const TITRE: &str = "Justificatif d'absence";
const PERMISSIONS: [&str; 2] = ["attendance.justify", "attendance.read"];

/// Le module « Documents » fait partie de l'abonnement de l'école.
async fn souscrites(op: &mut Operation<'_>) -> Result<bool, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    Ok(
        sqlx::query_scalar("SELECT saas_module_ouvert($1, 'documents')")
            .bind(tenant)
            .fetch_one(&mut **op)
            .await?,
    )
}

/// `true` si un dépôt aboutirait : l'écran ne propose pas de joindre sinon.
pub async fn admises(op: &mut Operation<'_>, services: &Services) -> Result<bool, ErreurApi> {
    Ok(services.stockage.is_some() && souscrites(op).await?)
}

/// Réserve le justificatif que l'acteur peut compléter ; `true` s'il le fait pour
/// l'école. Un parent ne complète que sa propre demande, tant qu'elle attend.
async fn a_completer(op: &mut Operation<'_>, id: Uuid) -> Result<bool, ErreurApi> {
    let traitement = op.perimetre("attendance.justify").await?;
    let famille = Famille::charger(op).await?;
    let (tenant, moi) = (op.acteur.tenant_id(), op.acteur.user_id());
    let demande: Option<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT e.class_id, e.student_id, j.submitted_by, j.status
         FROM absence_justifications j
         JOIN enrollments e ON e.tenant_id = j.tenant_id AND e.id = j.enrollment_id
         WHERE j.tenant_id = $1 AND j.id = $2
         FOR UPDATE OF j",
    )
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?;
    let (classe, _, _, statut) = demande
        .filter(|(classe, eleve, auteur, _)| {
            traitement.couvre_classe(*classe) || (*auteur == moi && famille.enfants.contains(eleve))
        })
        .ok_or_else(|| ErreurApi::introuvable("Ce justificatif est introuvable."))?;
    let ecole = traitement.couvre_classe(classe);
    if !ecole && statut != "pending" {
        return Err(ErreurApi::conflit(
            "JUSTIFICATION_ALREADY_REVIEWED",
            "Ce justificatif a déjà été traité.",
        ));
    }
    Ok(ecole)
}

/// Pièces reçues pour ce justificatif, sans compter `sauf`, et envois tentés.
async fn compter(
    op: &mut Operation<'_>,
    id: Uuid,
    sauf: Option<Uuid>,
) -> Result<(i64, i64), ErreurApi> {
    let tenant = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT count(*) FILTER (WHERE d.status IN ('uploaded', 'available')
                                   AND d.id IS DISTINCT FROM $3),
                count(*)
         FROM documents d
         WHERE d.tenant_id = $1
           AND (d.owner_type = 'justification' AND d.owner_id = $2
                OR d.id = (SELECT j.document_id FROM absence_justifications j
                            WHERE j.tenant_id = $1 AND j.id = $2))",
    )
    .bind(tenant)
    .bind(id)
    .bind(sauf)
    .fetch_one(&mut **op)
    .await?)
}

fn deja_jointe() -> ErreurApi {
    ErreurApi::conflit(
        "JUSTIFICATION_HAS_DOCUMENT",
        "Ce justificatif a déjà une pièce.",
    )
}

#[derive(Debug, Deserialize)]
pub struct Fichier {
    original_filename: String,
    mime_type: String,
    size_bytes: i64,
}

fn lire(fichier: &Fichier) -> Result<(TypeFichier, String), ErreurApi> {
    let mut erreurs = Vec::new();
    let type_fichier = TypeFichier::depuis_mime(fichier.mime_type.trim());
    match type_fichier {
        None => erreurs.push("mime_type : seuls les fichiers PDF, JPEG et PNG sont admis.".into()),
        Some(t) if extension_trompeuse(&fichier.original_filename, t) => erreurs.push(format!(
            "original_filename : l'extension ne correspond pas à un fichier {}.",
            t.libelle()
        )),
        Some(_) => {}
    }
    if fichier.original_filename.chars().count() > 255 {
        erreurs.push("original_filename : 255 caractères au plus.".to_string());
    }
    if fichier.size_bytes < 1 {
        erreurs.push("size_bytes : le fichier est vide.".to_string());
    } else if fichier.size_bytes > TAILLE_MAX {
        erreurs.push("size_bytes : le fichier dépasse 20 Mo.".to_string());
    }
    match type_fichier {
        Some(t) if erreurs.is_empty() => Ok((t, assainir_nom(&fichier.original_filename, t))),
        _ => Err(ErreurApi::validation(erreurs)),
    }
}

/// `POST /attendance/justifications/{id}/document` : réserve l'adresse où envoyer
/// le fichier. Une seule pièce par justificatif, jamais remplacée : c'est une
/// preuve.
pub async fn demander(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Path(id): Path<Uuid>,
    Corps(fichier): Corps<Fichier>,
) -> Resultat {
    let (tenant, auteur) = (acteur.tenant_id(), acteur.user_id());
    let mut op = acteur.ouvrir_avec_une(&etat, &PERMISSIONS).await?;
    a_completer(&mut op, id).await?;
    let (type_fichier, nom) = lire(&fichier)?;
    if !souscrites(&mut op).await? {
        return Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "MODULE_NOT_SUBSCRIBED",
            "Le module « Documents » n'est pas inclus dans l'abonnement de votre établissement.",
        ));
    }
    let stockage = services
        .stockage
        .as_ref()
        .ok_or_else(|| stockage_indisponible(SANS_STOCKAGE))?;
    let (jointes, envois) = compter(&mut op, id, None).await?;
    if jointes > 0 {
        return Err(deja_jointe());
    }
    if envois >= ENVOIS_MAX {
        return Err(ErreurApi::nouvelle(
            StatusCode::TOO_MANY_REQUESTS,
            "TOO_MANY_UPLOADS",
            "Trop d'envois ont été tentés pour ce justificatif. Remettez la pièce à l'école.",
        ));
    }

    let document = Uuid::now_v7();
    // Clé choisie par le serveur : ni le nom, ni le chemin du client.
    let chemin = format!("depot/{document}");
    sqlx::query(
        "INSERT INTO documents
             (id, tenant_id, owner_type, owner_id, category, title, original_filename, mime_type,
              size_bytes, storage_path, access_level, uploaded_by, search_text)
         VALUES ($1, $2, 'justification', $3, 'absence', $4, $5, $6, $7, $8, 'restricted', $9, $10)",
    )
    .bind(document)
    .bind(tenant)
    .bind(id)
    .bind(TITRE)
    .bind(&nom)
    .bind(type_fichier.mime())
    .bind(fichier.size_bytes)
    .bind(&chemin)
    .bind(auteur)
    .bind(normaliser(&format!("{TITRE} {nom}")))
    .execute(&mut *op)
    .await?;
    // Le worker oubliera ce dépôt s'il n'est jamais finalisé.
    sqlx::query("SELECT outbox_publier($1, $2)")
        .bind(EVENEMENT_DEMANDE)
        .bind(json!({ "document_id": document }))
        .execute(&mut *op)
        .await?;
    op.auditer(
        "document.upload_requested",
        "document",
        Some(document),
        None,
        Some(&json!({
            "title": TITRE, "category": "absence", "access_level": "restricted",
            "mime_type": type_fichier.mime(), "size_bytes": fichier.size_bytes,
            "owner_type": "justification", "owner_id": id,
        })),
    )
    .await?;
    let url = stockage
        .url_depot(TenantId::from_uuid(tenant), &chemin)
        .map_err(|erreur| ErreurApi::interne(&erreur))?;
    op.valider().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "document": { "id": document, "original_filename": nom },
            "upload": {
                "method": "PUT",
                "url": url,
                "headers": { "Content-Type": type_fichier.mime() },
                "expires_in": VALIDITE_DEPOT,
            },
        })),
    )
        .into_response())
}

/// Résultat enregistré, code et message du refus d'un fichier reçu.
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

/// `POST /attendance/justifications/{id}/document/{document}/complete` : contrôle ce
/// qui est réellement arrivé, puis le confie à l'antivirus. Rejouer une
/// finalisation aboutie renvoie l'état courant.
pub async fn finaliser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Path((id, document)): Path<(Uuid, Uuid)>,
) -> Resultat {
    let (tenant, auteur) = (acteur.tenant_id(), acteur.user_id());
    let mut op = acteur.ouvrir_avec_une(&etat, &PERMISSIONS).await?;
    let ecole = a_completer(&mut op, id).await?;
    let recu: Option<(String, String, String, i64)> = sqlx::query_as(
        "SELECT status, storage_path, mime_type, size_bytes FROM documents
         WHERE tenant_id = $1 AND id = $2 AND owner_type = 'justification' AND owner_id = $3
           AND uploaded_by = $4",
    )
    .bind(tenant)
    .bind(document)
    .bind(id)
    .bind(auteur)
    .fetch_optional(&mut *op)
    .await?;
    let (statut, chemin, mime, taille) =
        recu.ok_or_else(|| ErreurApi::introuvable("Cette pièce est introuvable."))?;
    if statut != "pending" {
        let corps = relire(&mut op, id, ecole).await?;
        op.valider().await?;
        return Ok(Json(corps).into_response());
    }
    let stockage = services
        .stockage
        .clone()
        .ok_or_else(|| stockage_indisponible(SANS_STOCKAGE))?;
    // Aucun appel réseau dans une transaction ouverte (architecture § 5.6).
    op.valider().await?;

    let etablissement = TenantId::from_uuid(tenant);
    let verdict = match stockage.apercu(etablissement, &chemin).await {
        Ok(apercu) => controler(&apercu, taille, &mime),
        Err(ErreurStockage::Absent) => {
            return Err(ErreurApi::conflit(
                "UPLOAD_MISSING",
                "Le fichier n'est pas arrivé au stockage. Reprenez l'envoi.",
            ));
        }
        Err(erreur) => {
            tracing::warn!(document_id = %document, %erreur, "justificatif_stockage_indisponible");
            return Err(stockage_indisponible(
                "Le stockage des documents ne répond pas. Réessayez dans un instant.",
            ));
        }
    };

    // Le lien de famille, la décision ou une autre pièce ont pu changer entre-temps.
    let mut op = acteur.ouvrir_avec_une(&etat, &PERMISSIONS).await?;
    let ecole = a_completer(&mut op, id).await?;
    if compter(&mut op, id, Some(document)).await?.0 > 0 {
        return Err(deja_jointe());
    }
    let (statut, resultat) = match &verdict {
        Ok(()) => ("uploaded", None),
        Err((resultat, _, _)) => ("quarantined", Some(*resultat)),
    };
    let modifie = sqlx::query(
        "UPDATE documents SET status = $3, scan_result = $4, updated_at = now()
          WHERE tenant_id = $1 AND id = $2 AND status = 'pending'",
    )
    .bind(tenant)
    .bind(document)
    .bind(statut)
    .bind(resultat)
    .execute(&mut *op)
    .await?
    .rows_affected()
        == 1;
    if modifie {
        if verdict.is_ok() {
            sqlx::query("SELECT outbox_publier($1, $2)")
                .bind(EVENEMENT_RECU)
                .bind(json!({ "document_id": document }))
                .execute(&mut *op)
                .await?;
        }
        let (action, detail) = match resultat {
            None => (
                "document.uploaded",
                json!({ "mime_type": mime, "size_bytes": taille }),
            ),
            Some(resultat) => (
                "document.scanned",
                json!({ "status": "quarantined", "result": resultat }),
            ),
        };
        op.auditer(action, "document", Some(document), None, Some(&detail))
            .await?;
    }
    let corps = relire(&mut op, id, ecole).await?;
    op.valider().await?;
    let Err((_, code, message)) = verdict else {
        return Ok(Json(corps).into_response());
    };
    if let Err(erreur) = stockage.vider(etablissement, &chemin).await {
        tracing::warn!(document_id = %document, %erreur, "justificatif_refuse_non_efface");
    }
    Err(ErreurApi::regle(code, message))
}
