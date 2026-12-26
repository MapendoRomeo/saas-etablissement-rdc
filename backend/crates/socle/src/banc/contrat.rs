//! Les réponses des tests face à la documentation publiée de l'API
//! (`docs/api/openapi.json`).
//!
//! Un champ, un type ou un statut que le fichier ne connaît pas fait échouer le
//! test qui l'a produit. Avec `OPENAPI_RELEVE=<dossier>`, la forme des réponses
//! y est écrite à la place, et `scripts/api/openapi.mjs` en tire les schémas :
//! des noms de champs et des types, jamais une valeur.

use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use axum::body::{Body, to_bytes};
use axum::extract::{MatchedPath, Request};
use axum::http::header;
use axum::middleware::Next;
use axum::response::Response;
use chrono::{DateTime, NaiveDate};
use serde_json::{Value, json};
use uuid::Uuid;

const FICHIER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../docs/api/openapi.json"
);
const JSON: &str = "application/json";

static RELEVE: LazyLock<Option<PathBuf>> =
    LazyLock::new(|| std::env::var_os("OPENAPI_RELEVE").map(PathBuf::from));
/// Lu une fois par processus. Sans le fichier, rien n'est contrôlé.
static PUBLIE: LazyLock<Option<Value>> = LazyLock::new(|| {
    let texte = std::fs::read_to_string(FICHIER).ok()?;
    Some(serde_json::from_str(&texte).expect("docs/api/openapi.json illisible"))
});

/// Couche la plus externe d'une application de test : elle voit chaque réponse
/// telle que le client la reçoit.
pub async fn observer(requete: Request, suite: Next) -> Response {
    let route = requete
        .extensions()
        .get::<MatchedPath>()
        .map(|chemin| (requete.method().to_string(), chemin.as_str().to_string()));
    let reponse = suite.run(requete).await;
    let type_mime = reponse
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|valeur| valeur.to_str().ok())
        .and_then(|valeur| valeur.split(';').next())
        .map(str::to_string);
    // L'API ne rend jamais de texte brut : c'est la doublure d'une route.
    let doublure = type_mime.as_deref() == Some("text/plain");
    let active = !doublure && (RELEVE.is_some() || PUBLIE.is_some());
    let Some((methode, chemin)) = route.filter(|_| active) else {
        return reponse;
    };
    let statut = reponse.status().as_u16();
    let (parties, mut corps) = reponse.into_parts();
    let mut valeur = None;
    if type_mime.as_deref() == Some(JSON) {
        let octets = to_bytes(corps, usize::MAX).await.expect("corps");
        valeur = Some(serde_json::from_slice(&octets).expect("réponse JSON"));
        corps = Body::from(octets);
    }
    let vue = Vue {
        methode: &methode,
        chemin: &chemin,
        statut,
        type_mime: type_mime.as_deref(),
        corps: valeur.as_ref(),
    };
    if let Some(dossier) = &*RELEVE {
        vue.relever(dossier);
    } else if let Some(ecart) = PUBLIE.as_ref().and_then(|document| vue.ecart(document)) {
        panic!(
            "{methode} {chemin} répond {statut} : {ecart}. Cette réponse n'est pas celle de \
             docs/api/openapi.json ; si elle est voulue, docs/api/README.md dit comment le \
             régénérer."
        );
    }
    Response::from_parts(parties, corps)
}

/// Une réponse, avec le motif de sa route.
struct Vue<'a> {
    methode: &'a str,
    chemin: &'a str,
    statut: u16,
    type_mime: Option<&'a str>,
    /// Présent quand la réponse est en JSON.
    corps: Option<&'a Value>,
}

impl Vue<'_> {
    /// Ajoute la forme de la réponse au relevé du processus, une seule fois.
    fn relever(&self, dossier: &std::path::Path) {
        static ECRITES: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
        // Le code d'une erreur est un identifiant du programme, pas une donnée.
        let code = self.corps.filter(|_| self.statut >= 400);
        let ligne = json!({
            "route": format!("{} {}", self.methode, self.chemin),
            "statut": self.statut,
            "type": self.type_mime,
            "forme": self.corps.map(forme),
            "code": code.and_then(|corps| corps["code"].as_str()),
        })
        .to_string();
        let mut ecrites = ECRITES.lock().expect("relevé");
        if ecrites.contains(&ligne) {
            return;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dossier.join(format!("{}.jsonl", std::process::id())))
            .and_then(|mut fichier| writeln!(fichier, "{ligne}"))
            .expect("écriture du relevé");
        ecrites.insert(ligne);
    }

    /// Premier écart avec la documentation ; `None` si la réponse la suit.
    fn ecart(&self, document: &Value) -> Option<String> {
        let methode = self.methode.to_ascii_lowercase();
        // Une route absente est l'affaire de `openapi.mjs --verifier` : certains
        // tests ajoutent la leur.
        let reponses = document["paths"].get(self.chemin)?.get(methode)?;
        let reponses = &reponses["responses"];
        let prevue = match reponses.get(self.statut.to_string()) {
            // Toute erreur suit la même enveloppe, prévue ou non.
            None if self.statut >= 400 => &reponses["default"],
            None => return Some("statut inconnu".into()),
            Some(prevue) => prevue,
        };
        let contenu = resoudre(document, prevue)["content"].get(self.type_mime?);
        let Some(contenu) = contenu else {
            return Some(format!("contenu {} inconnu", self.type_mime?));
        };
        let ecart = comparer(document, &contenu["schema"], self.corps?)?;
        Some(ecart.trim_start_matches('.').to_string())
    }
}

/// Même structure, chaque valeur remplacée par son type. Un objet dont les clés
/// ne sont pas des noms de champs (une date, un identifiant) les perd : `*`.
fn forme(valeur: &Value) -> Value {
    fn distinctes<'a>(valeurs: impl Iterator<Item = &'a Value>) -> Value {
        let mut vues = HashSet::new();
        valeurs
            .map(forme)
            .filter(|forme| vues.insert(forme.to_string()))
            .collect()
    }
    let nom_de_champ = |cle: &String| {
        cle.starts_with(|c: char| c.is_ascii_lowercase())
            && cle
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    match valeur {
        Value::Array(elements) => distinctes(elements.iter()),
        Value::Object(champs) if champs.keys().all(nom_de_champ) => champs
            .iter()
            .map(|(cle, valeur)| (cle.clone(), forme(valeur)))
            .collect(),
        Value::Object(champs) => json!({ "*": distinctes(champs.values()) }),
        Value::String(texte) => genre_de_texte(texte).into(),
        simple => genre(simple).into(),
    }
}

fn genre(valeur: &Value) -> &'static str {
    match valeur {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(nombre) if nombre.is_f64() => "number",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn genre_de_texte(texte: &str) -> &'static str {
    let chiffres = |partie: &str| !partie.is_empty() && partie.bytes().all(|b| b.is_ascii_digit());
    let heure = |texte: &str| {
        let parties: Vec<&str> = texte.split(':').collect();
        (2..=3).contains(&parties.len()) && parties.iter().all(|p| p.len() == 2 && chiffres(p))
    };
    let nombre = texte.strip_prefix('-').unwrap_or(texte);
    if texte.len() == 36 && Uuid::parse_str(texte).is_ok() {
        "uuid"
    } else if texte.len() == 10 && NaiveDate::parse_from_str(texte, "%Y-%m-%d").is_ok() {
        "date"
    } else if DateTime::parse_from_rfc3339(texte).is_ok() {
        "date-time"
    } else if heure(texte) {
        "time"
    } else if chiffres(nombre) {
        "digits"
    } else if nombre
        .split_once('.')
        .is_some_and(|(entiers, decimales)| chiffres(entiers) && chiffres(decimales))
    {
        "decimal"
    } else {
        "string"
    }
}

fn resoudre<'a>(document: &'a Value, schema: &'a Value) -> &'a Value {
    match schema["$ref"].as_str() {
        Some(lien) => document.pointer(&lien[1..]).expect("référence connue"),
        None => schema,
    }
}

/// Premier écart entre une valeur et son schéma, avec le chemin du champ. Ne
/// connaît que le vocabulaire qu'écrit `scripts/api/openapi.mjs`.
fn comparer(document: &Value, schema: &Value, valeur: &Value) -> Option<String> {
    let schema = resoudre(document, schema);
    if let Some(choix) = schema["anyOf"].as_array() {
        // Une forme partagée ou nul : l'écart avec la forme est le plus parlant.
        return choix
            .iter()
            .map(|un| comparer(document, un, valeur))
            .reduce(|forme, autre| autre.and(forme))?;
    }
    let parties: Vec<&Value> = match schema["allOf"].as_array() {
        Some(parties) => parties.iter().map(|un| resoudre(document, un)).collect(),
        None => vec![schema],
    };
    let types: Vec<&Value> = match &parties[0]["type"] {
        // Liste toujours vide, champ toujours nul.
        Value::Null if schema["x-non-observe"] == true => {
            return (!valeur.is_null()).then(|| " : contenu jamais observé".into());
        }
        // Contenu libre.
        Value::Null => return None,
        Value::Array(types) => types.iter().collect(),
        un => vec![un],
    };
    let genre = genre(valeur);
    if !types
        .iter()
        .any(|prevu| *prevu == genre || (*prevu == "number" && genre == "integer"))
    {
        return Some(format!(" : type {genre} inconnu"));
    }
    match valeur {
        Value::Object(champs) => comparer_objet(document, &parties, champs),
        Value::Array(elements) => elements
            .iter()
            .find_map(|element| comparer(document, &schema["items"], element))
            .map(|suite| format!("[]{suite}")),
        Value::String(texte) => {
            let vu = genre_de_texte(texte);
            // Le seul motif publié est celui d'une heure.
            let prevu = match schema.get("pattern") {
                Some(_) => "time",
                None => schema["format"].as_str()?,
            };
            (vu != prevu && (vu, prevu) != ("digits", "decimal"))
                .then(|| format!(" : texte {vu}, et non {prevu}"))
        }
        _ => None,
    }
}

fn comparer_objet(
    document: &Value,
    parties: &[&Value],
    champs: &serde_json::Map<String, Value>,
) -> Option<String> {
    for (cle, valeur) in champs {
        // Une précision vient après l'enveloppe commune : elle l'emporte.
        let prevu = parties
            .iter()
            .rev()
            .find_map(|partie| partie["properties"].get(cle))
            .or_else(|| parties[0].get("additionalProperties"));
        let ecart = match prevu {
            Some(prevu) => comparer(document, prevu, valeur),
            None => Some(" : champ inconnu".into()),
        };
        if let Some(suite) = ecart {
            return Some(format!(".{cle}{suite}"));
        }
    }
    parties
        .iter()
        .filter_map(|partie| partie["required"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .find(|requis| !champs.contains_key(*requis))
        .map(|requis| format!(".{requis} : champ obligatoire absent"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_releve_ne_garde_que_des_noms_de_champs_et_des_types() {
        let reponse = json!({
            "items": [
                { "id": "0190b0a0-0000-7000-8000-000000000001", "name": "Kabila", "born": "2010-01-31" },
                { "id": "0190b0a0-0000-7000-8000-000000000002", "name": "Mbuyi", "born": null },
                { "id": "0190b0a0-0000-7000-8000-000000000003", "name": "Ilunga", "born": null },
            ],
            "total": 3, "rate": 1.5, "score": "16.50", "rank": "16", "active": true, "at": "08:30",
            "read_at": "2026-10-05T08:00:00Z",
            "by_day": { "2026-10-05": 3, "2026-10-06": 4 },
        });
        assert_eq!(
            forme(&reponse),
            json!({
                "items": [
                    { "id": "uuid", "name": "string", "born": "date" },
                    { "id": "uuid", "name": "string", "born": "null" },
                ],
                "total": "integer", "rate": "number", "score": "decimal", "rank": "digits",
                "active": "boolean", "at": "time", "read_at": "date-time",
                "by_day": { "*": ["integer"] },
            })
        );
    }

    /// Écrite en texte : la macro `json!` n'aime pas une telle profondeur.
    const DOCUMENTATION: &str = r##"{
      "paths": { "/eleves/{id}": { "get": { "responses": {
        "200": { "content": { "application/json": { "schema": { "allOf": [
          { "$ref": "#/components/schemas/Page" },
          { "type": "object", "required": ["items"], "properties": {
            "alerts": { "type": "array", "items": { "x-non-observe": true } },
            "items": { "type": "array", "items": {
              "type": "object",
              "required": ["id"],
              "properties": {
                "id": { "type": "string", "format": "uuid" },
                "score": { "type": ["string", "null"], "format": "decimal" },
                "class": { "anyOf": [{ "$ref": "#/components/schemas/ClassRef" }, { "type": "null" }] },
                "note": { "x-non-observe": true },
                "data": {}
              }
            } }
          } }
        ] } } } },
        "204": { "description": "Fait" },
        "default": { "$ref": "#/components/responses/AutreErreur" }
      } } } },
      "components": {
        "responses": {
          "AutreErreur": { "content": { "application/json": { "schema": {
            "type": "object", "required": ["code"], "properties": { "code": { "type": "string" } }
          } } } }
        },
        "schemas": {
          "Page": { "type": "object", "required": ["total"], "properties": { "total": { "type": "integer" } } },
          "ClassRef": { "type": "object", "required": ["name"], "properties": { "name": { "type": "string" } } }
        }
      }
    }"##;

    fn ecart(statut: u16, corps: &Value) -> Option<String> {
        let vue = Vue {
            methode: "GET",
            chemin: "/eleves/{id}",
            statut,
            type_mime: Some(JSON),
            corps: Some(corps),
        };
        vue.ecart(&serde_json::from_str(DOCUMENTATION).expect("documentation"))
    }

    #[test]
    fn une_reponse_conforme_a_la_documentation_passe() {
        let id = Uuid::nil();
        for score in [json!(null), json!("16.50"), json!("16")] {
            let corps = json!({ "total": 1, "alerts": [], "items": [
                { "id": id, "score": score, "class": { "name": "1re A" }, "data": { "x": [1] } },
                { "id": id, "class": null, "note": null },
            ] });
            assert_eq!(ecart(200, &corps), None, "{corps}");
        }
        assert_eq!(ecart(503, &json!({ "code": "STORAGE_UNAVAILABLE" })), None);
    }

    #[test]
    fn un_ecart_avec_la_documentation_nomme_le_champ() {
        let id = Uuid::nil();
        for (statut, corps, attendu) in [
            (
                200,
                json!({ "total": 0, "items": [], "page": 1 }),
                "page : champ inconnu",
            ),
            (
                200,
                json!({ "items": [] }),
                "total : champ obligatoire absent",
            ),
            (
                200,
                json!({ "total": null, "items": [] }),
                "total : type null inconnu",
            ),
            (
                200,
                json!({ "total": 1, "items": [{ "id": "12" }] }),
                "items[].id : texte digits, et non uuid",
            ),
            (
                200,
                json!({ "total": 1, "items": [{ "id": id, "class": { "name": "A", "level": 1 } }] }),
                "items[].class.level : champ inconnu",
            ),
            (
                200,
                json!({ "total": 0, "items": [], "alerts": [1] }),
                "alerts[] : contenu jamais observé",
            ),
            (
                200,
                json!({ "total": 1, "items": [{ "id": id, "note": "Vu" }] }),
                "items[].note : contenu jamais observé",
            ),
            (202, json!({ "total": 0, "items": [] }), "statut inconnu"),
            (422, json!({ "message": "Non" }), "message : champ inconnu"),
        ] {
            assert_eq!(ecart(statut, &corps).as_deref(), Some(attendu), "{corps}");
        }
    }
}
