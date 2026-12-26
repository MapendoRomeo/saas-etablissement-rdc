//! Photo d'un élève (FR-STD-001), facultative : `GET|PUT|DELETE /students/{id}/photo`.
//!
//! Une seule par élève, carrée et légère : l'écran la recadre, le serveur refuse le
//! reste et en retire le lieu et l'appareil de la prise de vue. Elle se lit comme la
//! fiche, ni plus ni moins. Remplacée ou retirée, l'ancienne disparaît vraiment : le
//! journal d'audit en garde l'empreinte, jamais l'image.

use std::ops::RangeInclusive;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Controle, Identifiant, exiger_id};
use crate::eleves::{exiger_non_archive, exiger_visible};

const OCTETS_MAX: usize = 256 * 1024;
const COTES: RangeInclusive<u32> = 96..=1024;

/// JPEG carré sans ses métadonnées, et son côté en pixels.
fn lire_photo(base64: &str) -> Result<(Vec<u8>, u32), String> {
    const ILLISIBLE: &str = "Cette photo est abîmée ou n'est pas un JPEG. Choisissez-en une autre.";
    let octets = STANDARD.decode(base64).map_err(|_| ILLISIBLE)?;
    if octets.len() > OCTETS_MAX {
        return Err(format!(
            "Cette photo pèse {} Ko : 256 Ko au plus.",
            octets.len().div_ceil(1024)
        ));
    }
    let mut cotes = None;
    let propre = kernel::jpeg::reecrire(&octets, |marque, segment, garde| {
        // Trame d'image sur 8 bits : hauteur, puis largeur.
        if let (0xC0..=0xC2, Some(&[8, h1, h2, l1, l2])) = (marque, segment.get(4..9)) {
            cotes = Some((
                u32::from(u16::from_be_bytes([l1, l2])),
                u32::from(u16::from_be_bytes([h1, h2])),
            ));
        }
        // Exif, XMP, commentaire, et ce que chaque fabricant range à sa façon : une
        // GoPro met sa position dans APP6. Restent JFIF, les couleurs et Adobe, utiles
        // à l'affichage.
        if !matches!(marque, 0xE1 | 0xE3..=0xED | 0xEF | 0xFE) {
            garde.extend_from_slice(segment);
        }
    })
    .ok_or(ILLISIBLE)?;
    match cotes.ok_or(ILLISIBLE)? {
        (largeur, hauteur) if largeur != hauteur => {
            Err("Cette photo n'est pas carrée. Recadrez-la.".into())
        }
        (cote, _) if !COTES.contains(&cote) => Err(format!(
            "Cette photo mesure {cote} pixels de côté : entre {} et {}.",
            COTES.start(),
            COTES.end()
        )),
        (cote, _) => Ok((propre, cote)),
    }
}

/// Empreinte et côté de la photo en place, tels qu'ils s'écrivent dans l'audit.
async fn en_place(op: &mut Operation<'_>, eleve: Uuid) -> Result<Option<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let photo: Option<(String, i32)> = sqlx::query_as(
        "SELECT sha256, side FROM student_photos WHERE tenant_id = $1 AND student_id = $2",
    )
    .bind(tenant_id)
    .bind(eleve)
    .fetch_optional(&mut **op)
    .await?;
    Ok(photo.map(|(empreinte, cote)| json!({ "photo_sha256": empreinte, "photo_side": cote })))
}

/// Exige le droit de modifier la fiche, et la verrouille : deux envois simultanés
/// s'enchaînent, et l'audit garde le bon « avant ».
async fn verrouiller(op: &mut Operation<'_>, eleve: Uuid) -> Result<(), ErreurApi> {
    exiger_visible(op, "student.update", eleve).await?;
    let tenant_id = op.acteur.tenant_id();
    let statut: String = sqlx::query_scalar(
        "SELECT status FROM students WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(eleve)
    .fetch_one(&mut **op)
    .await?;
    exiger_non_archive(&statut)
}

/// La photo, `204` sans elle : ne pas en avoir n'est pas une erreur.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    entetes: HeaderMap,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.read").await?;
    exiger_visible(&mut op, "student.read", id).await?;
    let connues = entetes
        .get(header::IF_NONE_MATCH)
        .and_then(|valeur| valeur.to_str().ok())
        .unwrap_or_default();
    let photo: Option<(String, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT sha256, CASE WHEN strpos($3, sha256) = 0 THEN content END
         FROM student_photos WHERE tenant_id = $1 AND student_id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(connues)
    .fetch_optional(&mut *op)
    .await?;
    op.valider().await?;
    let Some((empreinte, contenu)) = photo else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let communs = [
        (header::ETAG, format!("\"{empreinte}\"")),
        // Revérifiée à chaque lecture : une photo retirée ne doit plus se voir.
        (header::CACHE_CONTROL, "private, no-cache".to_string()),
    ];
    Ok(match contenu {
        Some(contenu) => (communs, [(header::CONTENT_TYPE, "image/jpeg")], contenu).into_response(),
        None => (StatusCode::NOT_MODIFIED, communs).into_response(),
    })
}

#[derive(Debug, Deserialize)]
pub struct FiltreClasse {
    class_id: Option<String>,
}

/// `GET /students/photos?class_id=…` : quels élèves d'une classe ont une photo, pour
/// la montrer à côté du nom sur une liste d'appel. Les images se lisent ensuite une
/// à une, avec le droit de voir chaque fiche.
pub async fn de_la_classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<FiltreClasse>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.read").await?;
    let mut controle = Controle::default();
    let classe = exiger_id(
        &mut controle,
        "class_id",
        filtre.class_id.as_deref(),
        "Choisissez une classe.",
    );
    controle.terminer()?;
    if !op.perimetre("student.read").await?.couvre_classe(classe) {
        return Err(ErreurApi::introuvable("Classe introuvable."));
    }
    let photos: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT f.student_id, left(f.sha256, 16) FROM student_photos f
          WHERE f.tenant_id = $1 AND EXISTS (
                SELECT 1 FROM enrollments e
                 WHERE e.tenant_id = f.tenant_id AND e.student_id = f.student_id
                   AND e.class_id = $2 AND e.status = 'active')",
    )
    .bind(acteur.tenant_id())
    .bind(classe)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = photos
        .iter()
        .map(|(eleve, version)| json!({ "student_id": eleve, "photo_version": version }))
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisiePhoto {
    content_base64: String,
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisiePhoto>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    verrouiller(&mut op, id).await?;
    let (contenu, cote) = lire_photo(&saisie.content_base64)
        .map_err(|motif| ErreurApi::validation(vec![format!("content_base64 : {motif}")]))?;
    let avant = en_place(&mut op, id).await?;
    let version: String = sqlx::query_scalar(
        "INSERT INTO student_photos
             (tenant_id, student_id, content, sha256, side, uploaded_by, id)
         VALUES ($1, $2, $3, encode(sha256($3), 'hex'), $4, $5, $6)
         ON CONFLICT (tenant_id, student_id) DO UPDATE
            SET content = excluded.content, sha256 = excluded.sha256, side = excluded.side,
                uploaded_by = excluded.uploaded_by, uploaded_at = now()
         RETURNING left(sha256, 16)",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(contenu)
    .bind(i64::from(cote))
    .bind(acteur.user_id())
    .bind(Uuid::now_v7())
    .fetch_one(&mut *op)
    .await?;
    let apres = en_place(&mut op, id).await?;
    if avant != apres {
        op.auditer(
            "student.photo_updated",
            "student",
            Some(id),
            avant.as_ref(),
            apres.as_ref(),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "photo_version": version })).into_response())
}

/// Retire la photo ; `204` même s'il n'y en avait pas.
pub async fn retirer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    verrouiller(&mut op, id).await?;
    if let Some(avant) = en_place(&mut op, id).await? {
        sqlx::query("DELETE FROM student_photos WHERE tenant_id = $1 AND student_id = $2")
            .bind(acteur.tenant_id())
            .bind(id)
            .execute(&mut *op)
            .await?;
        op.auditer(
            "student.photo_updated",
            "student",
            Some(id),
            Some(&avant),
            None,
        )
        .await?;
    }
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Squelette d'un JPEG : lieu de la prise de vue (dans Exif, et où une GoPro le
    /// range), trame, pixels et fin.
    pub fn jpeg(largeur: u16, hauteur: u16) -> Vec<u8> {
        let mut octets = vec![0xFF, 0xD8];
        octets.extend(*b"\xFF\xE1\x00\x0BExif\0GPS!");
        octets.extend(*b"\xFF\xE6\x00\x0BGoProGPS!");
        octets.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        octets.extend(hauteur.to_be_bytes());
        octets.extend(largeur.to_be_bytes());
        octets.extend([0x01, 0x01, 0x11, 0x00]);
        octets.extend([0xFF, 0xDA, 0x00, 0x02, 0x2A, 0xFF, 0xD9]);
        octets
    }

    #[test]
    fn une_photo_carree_est_admise_sans_le_lieu_de_la_prise_de_vue() {
        let (propre, cote) = lire_photo(&STANDARD.encode(jpeg(480, 480))).expect("photo");
        assert_eq!(cote, 480);
        assert!(!propre.windows(4).any(|f| f == b"GPS!"));
    }

    #[test]
    fn une_photo_mal_cadree_trop_petite_ou_abimee_dit_pourquoi() {
        let refus = |octets: &[u8]| lire_photo(&STANDARD.encode(octets)).expect_err("refus");
        assert!(refus(&jpeg(480, 640)).contains("pas carrée"));
        assert!(refus(&jpeg(64, 64)).contains("64 pixels"));
        assert!(refus(&jpeg(1025, 1025)).contains("1025 pixels"));
        assert!(refus(b"<svg/>").contains("n'est pas un JPEG"));
        assert!(refus(b"").contains("n'est pas un JPEG"));
        assert!(refus(&vec![0; OCTETS_MAX + 1]).contains("257 Ko"));
        assert!(lire_photo("pas du base64 !").is_err());
        let entiere = jpeg(480, 480);
        for taille in 0..entiere.len() {
            assert!(lire_photo(&STANDARD.encode(&entiere[..taille])).is_err());
        }
    }
}
