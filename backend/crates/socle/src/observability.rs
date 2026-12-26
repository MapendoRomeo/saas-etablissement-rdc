//! Observabilité transversale des requêtes HTTP (EN-01-04, architecture § 14).
//!
//! Chaque requête reçoit un `request_id` (`req_<uuidv7>`) et un `trace_id`
//! (W3C `traceparent` propagé ou généré). Les deux identifiants sont :
//! - stockés dans `RequestContext` (extensions de requête) pour les handlers ;
//! - renvoyés dans les en-têtes `x-request-id`, `x-trace-id` et `traceparent` ;
//! - journalisés dans un événement JSON sans en-tête, corps, query string ni
//!   donnée personnelle.

use std::net::SocketAddr;
use std::time::Instant;

use axum::extract::{ConnectInfo, MatchedPath, Request, State};
use axum::http::{HeaderName, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::Response;
use iam::{extraire_ip_client, libelle_appareil};
use uuid::Uuid;

use crate::state::AppState;

pub const HEADER_REQUEST_ID: &str = "x-request-id";
pub const HEADER_TRACE_ID: &str = "x-trace-id";
pub const HEADER_TRACEPARENT: &str = "traceparent";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestContext {
    pub request_id: String,
    pub trace_id: String,
    /// Adresse du visiteur, la seule retenue pour les limites de débit, les
    /// appareils et le journal d'audit (US-18-01). Jamais écrite dans les logs
    /// techniques.
    pub ip: Option<String>,
    /// Libellé d'appareil dérivé de l'agent utilisateur (ex. « Chrome ·
    /// Windows »). Utilisé uniquement pour le journal d'audit (US-18-01).
    pub appareil: Option<String>,
}

/// Génère un identifiant de requête opaque (`req_<uuidv7>`).
pub fn generate_request_id() -> String {
    format!("req_{}", Uuid::now_v7().simple())
}

/// Conserve un `x-request-id` entrant s'il est sûr, sinon en génère un.
pub fn resolve_request_id(inbound: Option<&str>) -> String {
    let Some(value) = inbound.map(str::trim) else {
        return generate_request_id();
    };
    let safe = !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'));
    if safe {
        value.to_string()
    } else {
        generate_request_id()
    }
}

fn is_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_zero_hex(value: &str) -> bool {
    value.bytes().all(|byte| byte == b'0')
}

/// Extrait le `trace_id` d'un en-tête W3C `traceparent` version 00 valide.
pub fn parse_traceparent(header: &str) -> Option<String> {
    let parts: Vec<&str> = header.trim().split('-').collect();
    if parts.len() != 4 || parts[0] != "00" {
        return None;
    }
    let (trace_id, span_id, flags) = (parts[1], parts[2], parts[3]);
    if !is_hex(trace_id, 32)
        || !is_hex(span_id, 16)
        || !is_hex(flags, 2)
        || is_zero_hex(trace_id)
        || is_zero_hex(span_id)
    {
        return None;
    }
    Some(trace_id.to_ascii_lowercase())
}

fn generate_trace_id() -> String {
    Uuid::new_v4().simple().to_string()
}

fn generate_span_id() -> String {
    let raw = Uuid::new_v4().simple().to_string();
    raw[..16].to_string()
}

/// Résout le `trace_id` (propagation W3C ou génération) et construit le
/// `traceparent` de réponse avec un nouvel identifiant de span.
pub fn resolve_trace(inbound: Option<&str>) -> (String, String) {
    let trace_id = inbound
        .and_then(parse_traceparent)
        .unwrap_or_else(generate_trace_id);
    let traceparent = format!("00-{trace_id}-{}-01", generate_span_id());
    (trace_id, traceparent)
}

/// Libellé de route à faible cardinalité : motif Axum si disponible, sinon
/// route statique connue, sinon `other`.
pub fn route_label(matched: Option<&MatchedPath>, path: &str) -> String {
    if let Some(matched) = matched {
        return matched.as_str().to_string();
    }
    match path {
        "/health/live" => "/health/live".to_string(),
        "/health/live/db" => "/health/live/db".to_string(),
        "/health/ready" => "/health/ready".to_string(),
        "/version" => "/version".to_string(),
        "/metrics" => "/metrics".to_string(),
        _ => "other".to_string(),
    }
}

/// Méthode à faible cardinalité, comme la route : un visiteur peut en inventer, et
/// chacune créerait de nouvelles séries.
fn method_label(method: &Method) -> &'static str {
    match *method {
        Method::GET => "GET",
        Method::HEAD => "HEAD",
        Method::POST => "POST",
        Method::PUT => "PUT",
        Method::PATCH => "PATCH",
        Method::DELETE => "DELETE",
        Method::OPTIONS => "OPTIONS",
        _ => "OTHER",
    }
}

/// Adresse écrite par le dernier mandataire de confiance, à défaut celle du pair
/// TCP.
fn adresse_du_visiteur(request: &Request, mandataires: usize) -> Option<String> {
    // Plusieurs lignes d'en-tête forment une seule chaîne. Une ligne illisible y
    // garde sa place : les rangs se comptent depuis la droite.
    let chaine = request
        .headers()
        .get_all("x-forwarded-for")
        .iter()
        .map(|ligne| String::from_utf8_lossy(ligne.as_bytes()))
        .collect::<Vec<_>>()
        .join(",");
    extraire_ip_client(&chaine, mandataires)
        .or_else(|| {
            let pair = request.extensions().get::<ConnectInfo<SocketAddr>>()?;
            Some(pair.0.ip())
        })
        .map(|adresse| adresse.to_canonical().to_string())
}

/// Middleware unique : identifiants de corrélation, métriques et journal JSON.
pub async fn observe(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = request.method().clone();
    let path = request.uri().path().to_string();

    let inbound_request_id = request
        .headers()
        .get(HEADER_REQUEST_ID)
        .and_then(|value| value.to_str().ok());
    let request_id = resolve_request_id(inbound_request_id);

    let inbound_traceparent = request
        .headers()
        .get(HEADER_TRACEPARENT)
        .and_then(|value| value.to_str().ok());
    let (trace_id, traceparent) = resolve_trace(inbound_traceparent);

    let route = route_label(request.extensions().get::<MatchedPath>(), &path);

    // Adresse et appareil du visiteur, jamais journalisés dans les logs
    // techniques.
    let ip = adresse_du_visiteur(&request, state.garde_fous.config.mandataires_de_confiance);
    let agent = crate::session::agent_depuis_entetes(request.headers());
    let appareil = Some(libelle_appareil(agent.as_deref()));

    let context = RequestContext {
        request_id: request_id.clone(),
        trace_id: trace_id.clone(),
        ip,
        appareil,
    };

    let mut request = request;
    request.extensions_mut().insert(context.clone());

    let mut response = crate::requete::avec_contexte(context, next.run(request)).await;
    let elapsed = started.elapsed();
    let status = response.status();

    if route != "/metrics" {
        state
            .metrics
            .record(method_label(&method), &route, status.as_u16(), elapsed);
    }

    let duration_ms = elapsed.as_secs_f64() * 1000.0;
    if status.is_server_error() {
        tracing::error!(
            request_id = %request_id,
            trace_id = %trace_id,
            method = %method,
            route = %route,
            status = status.as_u16(),
            duration_ms,
            "http_request"
        );
    } else {
        tracing::info!(
            request_id = %request_id,
            trace_id = %trace_id,
            method = %method,
            route = %route,
            status = status.as_u16(),
            duration_ms,
            "http_request"
        );
    }

    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        headers.insert(HeaderName::from_static(HEADER_REQUEST_ID), value);
    }
    if let Ok(value) = HeaderValue::from_str(&trace_id) {
        headers.insert(HeaderName::from_static(HEADER_TRACE_ID), value);
    }
    if let Ok(value) = HeaderValue::from_str(&traceparent) {
        headers.insert(HeaderName::from_static(HEADER_TRACEPARENT), value);
    }

    response
}

/// Enveloppe d'erreur interne corrélée (architecture § 9.2), partagée par les
/// handlers métier.
pub fn internal_error_body(context: &RequestContext) -> serde_json::Value {
    tracing::error!(
        request_id = %context.request_id,
        trace_id = %context.trace_id,
        code = "INTERNAL_ERROR",
        "server_error"
    );
    serde_json::json!({
        "code": "INTERNAL_ERROR",
        "message": "Une erreur interne est survenue.",
        "details": [],
        "request_id": context.request_id,
        "trace_id": context.trace_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_traceparent_valide_est_propage() {
        let header = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        assert_eq!(
            parse_traceparent(header).as_deref(),
            Some("4bf92f3577b34da6a3ce929d0e0e4736")
        );
        let (trace_id, traceparent) = resolve_trace(Some(header));
        assert_eq!(trace_id, "4bf92f3577b34da6a3ce929d0e0e4736");
        assert!(traceparent.starts_with("00-4bf92f3577b34da6a3ce929d0e0e4736-"));
        assert!(traceparent.ends_with("-01"));
    }

    #[test]
    fn un_traceparent_invalide_est_ignore() {
        for invalid in [
            "",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7",
            "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
            "00-zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz-00f067aa0ba902b7-01",
        ] {
            assert!(parse_traceparent(invalid).is_none(), "cas : {invalid}");
        }
        let (trace_id, _) = resolve_trace(None);
        assert_eq!(trace_id.len(), 32);
        assert!(trace_id.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn une_methode_inventee_ne_cree_pas_de_serie() {
        assert_eq!(method_label(&Method::PATCH), "PATCH");
        for inventee in ["MUKENDI", "PROPFIND", "get"] {
            let methode = Method::from_bytes(inventee.as_bytes()).expect("méthode");
            assert_eq!(method_label(&methode), "OTHER", "{inventee}");
        }
    }

    #[test]
    fn un_request_id_entrant_sur_est_conserve() {
        assert_eq!(resolve_request_id(Some("req_01J9Z6K4M2")), "req_01J9Z6K4M2");
        let generated = resolve_request_id(Some("req_ avec espace"));
        assert!(generated.starts_with("req_"));
        assert_ne!(generated, "req_ avec espace");
        assert_ne!(resolve_request_id(Some("")), "");
    }
}
