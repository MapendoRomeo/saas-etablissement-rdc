//! Réponse JSON validable par `ETag` : sur une connexion lente, un client qui
//! présente l'empreinte de sa copie (`If-None-Match`) reçoit `304` sans corps.

use axum::http::header::{CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use serde_json::Value;
use sha2::{Digest, Sha256};
use socle::{ErreurApi, Resultat};

pub fn json_validable(entetes: &HeaderMap, corps: &Value) -> Resultat {
    let octets = serde_json::to_vec(corps).map_err(|err| ErreurApi::interne(&err))?;
    let empreinte = format!("\"{}\"", hex::encode(&Sha256::digest(&octets)[..16]));
    if deja_connue(entetes, &empreinte) {
        return Ok((StatusCode::NOT_MODIFIED, [(ETAG, empreinte)]).into_response());
    }
    Ok((
        [
            (CONTENT_TYPE, "application/json".to_string()),
            (ETAG, empreinte),
        ],
        octets,
    )
        .into_response())
}

fn deja_connue(entetes: &HeaderMap, empreinte: &str) -> bool {
    entetes
        .get_all(IF_NONE_MATCH)
        .iter()
        .filter_map(|valeur| valeur.to_str().ok())
        .flat_map(|valeur| valeur.split(','))
        .any(|candidate| candidate.trim().trim_start_matches("W/") == empreinte)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use serde_json::json;

    fn entetes(valeur: &str) -> HeaderMap {
        let mut entetes = HeaderMap::new();
        entetes.insert(
            IF_NONE_MATCH,
            HeaderValue::from_str(valeur).expect("en-tête"),
        );
        entetes
    }

    #[test]
    fn une_copie_a_jour_recoit_304_sans_corps() {
        let corps = json!({ "items": [1, 2] });
        let premiere = json_validable(&HeaderMap::new(), &corps).expect("réponse");
        assert_eq!(premiere.status(), StatusCode::OK);
        let etag = premiere.headers()[ETAG].to_str().expect("ETag").to_string();

        for connue in [
            etag.clone(),
            format!("W/{etag}"),
            format!("\"autre\", {etag}"),
        ] {
            let reponse = json_validable(&entetes(&connue), &corps).expect("réponse");
            assert_eq!(reponse.status(), StatusCode::NOT_MODIFIED);
            assert!(reponse.headers().get(CONTENT_TYPE).is_none());
        }
        let changee = json_validable(&entetes(&etag), &json!({ "items": [] })).expect("réponse");
        assert_eq!(changee.status(), StatusCode::OK);
    }
}
