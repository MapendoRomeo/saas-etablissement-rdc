//! Métriques HTTP de base exposées au format Prometheus (EN-01-04).
//!
//! Compteurs (débit et erreurs) et histogramme de latence par méthode et
//! route. Aucun label à forte cardinalité : la route provient du motif
//! `MatchedPath` d'Axum, jamais de l'URL brute.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::exploitation::Releve;
use crate::mail::{ErreurTransportEmail, MessageEmail, TransportEmail};

/// Bornes supérieures de l'histogramme de latence, en millisecondes. 300 et 800
/// sont les budgets de NFR-001 : entre deux bornes, un p95 est deviné.
const LATENCY_BUCKETS_MS: [f64; 12] = [
    5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 300.0, 500.0, 800.0, 1000.0, 2500.0, 5000.0,
];

// Ces séries existent à zéro dès le démarrage : une alerte sur une hausse ne voit
// pas le premier pas d'une série qui vient de naître.
const RATE_LIMIT_CLASSES: [&str; 3] = ["auth", "export", "api"];
const SYNC_TYPES: [&str; 3] = ["attendance.record", "mark.record", "other"];
const SYNC_RESULTS: [&str; 4] = ["applied", "duplicate", "conflict", "rejected"];
const EMAIL_RESULTS: [&str; 2] = ["sent", "failed"];

#[derive(Debug)]
struct RouteHistogram {
    /// Compteurs cumulatifs alignés sur `LATENCY_BUCKETS_MS`.
    buckets: Vec<u64>,
    count: u64,
    sum_seconds: f64,
}

impl Default for RouteHistogram {
    fn default() -> Self {
        Self {
            buckets: vec![0; LATENCY_BUCKETS_MS.len()],
            count: 0,
            sum_seconds: 0.0,
        }
    }
}

type RequestKey = (String, String, u16);
type RouteKey = (String, String);

#[derive(Debug, Default)]
pub struct Metrics {
    requests: Mutex<HashMap<RequestKey, u64>>,
    errors: Mutex<HashMap<RequestKey, u64>>,
    latency: Mutex<HashMap<RouteKey, RouteHistogram>>,
    /// Refus de limitation de débit par route et dimension (`ip`, `user`, `tenant`).
    rate_limits_exceeded: Mutex<HashMap<(String, String), u64>>,
    /// Indisponibilités du backend de limitation de débit par classe de route.
    rate_limits_unavailable: Mutex<HashMap<String, u64>>,
    /// Délais de traitement dépassés par route (`504`).
    request_timeouts: Mutex<HashMap<String, u64>>,
    /// Saisies hors ligne reçues, par `SYNC_TYPES` et `SYNC_RESULTS`.
    sync_mutations: [[AtomicU64; SYNC_RESULTS.len()]; SYNC_TYPES.len()],
    /// E-mails de compte, par `EMAIL_RESULTS`.
    account_emails: [AtomicU64; EMAIL_RESULTS.len()],
    /// Dernier relevé de la base et de la file du worker.
    pub(crate) releve: Mutex<Option<Releve>>,
}

impl Metrics {
    /// Enregistre une requête HTTP traitée.
    pub fn record(&self, method: &str, route: &str, status: u16, elapsed: Duration) {
        let method = method.to_ascii_uppercase();
        {
            let mut guard = self.requests.lock().unwrap_or_else(|p| p.into_inner());
            *guard
                .entry((method.clone(), route.to_string(), status))
                .or_insert(0) += 1;
        }

        if status >= 400 {
            let mut guard = self.errors.lock().unwrap_or_else(|p| p.into_inner());
            *guard
                .entry((method.clone(), route.to_string(), status))
                .or_insert(0) += 1;
        }

        let seconds = elapsed.as_secs_f64();
        let millis = seconds * 1000.0;
        let mut guard = self.latency.lock().unwrap_or_else(|p| p.into_inner());
        let histogram = guard.entry((method, route.to_string())).or_default();
        histogram.count += 1;
        histogram.sum_seconds += seconds;
        for (index, bound) in LATENCY_BUCKETS_MS.iter().enumerate() {
            if millis <= *bound {
                histogram.buckets[index] += 1;
            }
        }
    }

    /// Enregistre un refus `429` de la limitation de débit (US-04-05).
    pub fn record_rate_limit_exceeded(&self, route: &str, dimension: &str) {
        let mut guard = self
            .rate_limits_exceeded
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        *guard
            .entry((route.to_string(), dimension.to_string()))
            .or_insert(0) += 1;
    }

    /// Enregistre l'indisponibilité du backend de limitation de débit (échec
    /// ouvert).
    pub fn record_rate_limit_unavailable(&self, classe: &str) {
        let mut guard = self
            .rate_limits_unavailable
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        *guard.entry(classe.to_string()).or_insert(0) += 1;
    }

    /// Enregistre un délai maximal de traitement dépassé (`504`).
    pub fn record_request_timeout(&self, route: &str) {
        let mut guard = self
            .request_timeouts
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        *guard.entry(route.to_string()).or_insert(0) += 1;
    }

    /// Enregistre l'issue d'une saisie hors ligne. Un type inconnu compte sous
    /// `other` : une étiquette ne vient jamais d'un téléphone.
    pub fn record_sync_mutation(&self, type_mutation: &str, result: &str) {
        let type_connu = SYNC_TYPES.iter().position(|connu| *connu == type_mutation);
        if let Some(issue) = SYNC_RESULTS.iter().position(|connu| *connu == result) {
            self.sync_mutations[type_connu.unwrap_or(SYNC_TYPES.len() - 1)][issue]
                .fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Produit l'exposition texte Prometheus (`text/plain; version=0.0.4`).
    pub fn render_prometheus(&self) -> String {
        let mut output = String::new();
        output.push_str("# HELP http_requests_total Total des requêtes HTTP traitées.\n");
        output.push_str("# TYPE http_requests_total counter\n");
        {
            let guard = self.requests.lock().unwrap_or_else(|p| p.into_inner());
            let mut entries: Vec<_> = guard.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for ((method, route, status), value) in entries {
                let _ = writeln!(
                    output,
                    "http_requests_total{{method=\"{}\",route=\"{}\",status=\"{}\"}} {}",
                    escape_label(method),
                    escape_label(route),
                    status,
                    value
                );
            }
        }

        output.push_str("# HELP http_errors_total Réponses HTTP d'erreur (statut >= 400).\n");
        output.push_str("# TYPE http_errors_total counter\n");
        {
            let guard = self.errors.lock().unwrap_or_else(|p| p.into_inner());
            let mut entries: Vec<_> = guard.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for ((method, route, status), value) in entries {
                let _ = writeln!(
                    output,
                    "http_errors_total{{method=\"{}\",route=\"{}\",status=\"{}\"}} {}",
                    escape_label(method),
                    escape_label(route),
                    status,
                    value
                );
            }
        }

        output.push_str(
            "# HELP http_request_duration_seconds Durée des requêtes HTTP en secondes.\n",
        );
        output.push_str("# TYPE http_request_duration_seconds histogram\n");
        {
            let guard = self.latency.lock().unwrap_or_else(|p| p.into_inner());
            let mut entries: Vec<_> = guard.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for ((method, route), histogram) in entries {
                let method = escape_label(method);
                let route = escape_label(route);
                for (index, bound) in LATENCY_BUCKETS_MS.iter().enumerate() {
                    let _ = writeln!(
                        output,
                        "http_request_duration_seconds_bucket{{method=\"{}\",route=\"{}\",le=\"{}\"}} {}",
                        method,
                        route,
                        bound / 1000.0,
                        histogram.buckets[index]
                    );
                }
                let _ = writeln!(
                    output,
                    "http_request_duration_seconds_bucket{{method=\"{}\",route=\"{}\",le=\"+Inf\"}} {}",
                    method, route, histogram.count
                );
                let _ = writeln!(
                    output,
                    "http_request_duration_seconds_sum{{method=\"{}\",route=\"{}\"}} {}",
                    method, route, histogram.sum_seconds
                );
                let _ = writeln!(
                    output,
                    "http_request_duration_seconds_count{{method=\"{}\",route=\"{}\"}} {}",
                    method, route, histogram.count
                );
            }
        }

        output.push_str(
            "# HELP rate_limit_exceeded_total Requêtes refusées par la limitation de débit (429).\n",
        );
        output.push_str("# TYPE rate_limit_exceeded_total counter\n");
        {
            let guard = self
                .rate_limits_exceeded
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut entries: Vec<_> = guard.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for ((route, dimension), value) in entries {
                let _ = writeln!(
                    output,
                    "rate_limit_exceeded_total{{dimension=\"{}\",route=\"{}\"}} {}",
                    escape_label(dimension),
                    escape_label(route),
                    value
                );
            }
        }

        output.push_str(
            "# HELP rate_limit_unavailable_total Indisponibilités du backend de limitation de débit (échec ouvert).\n",
        );
        output.push_str("# TYPE rate_limit_unavailable_total counter\n");
        {
            let guard = self
                .rate_limits_unavailable
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            for classe in RATE_LIMIT_CLASSES {
                let _ = writeln!(
                    output,
                    "rate_limit_unavailable_total{{classe=\"{classe}\"}} {}",
                    guard.get(classe).unwrap_or(&0)
                );
            }
        }

        output.push_str(
            "# HELP request_timeouts_total Requêtes interrompues par le délai maximal de traitement (504).\n",
        );
        output.push_str("# TYPE request_timeouts_total counter\n");
        {
            let guard = self
                .request_timeouts
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut entries: Vec<_> = guard.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for (route, value) in entries {
                let _ = writeln!(
                    output,
                    "request_timeouts_total{{route=\"{}\"}} {}",
                    escape_label(route),
                    value
                );
            }
        }

        output.push_str("# HELP sync_mutations_total Saisies hors ligne reçues, par issue.\n");
        output.push_str("# TYPE sync_mutations_total counter\n");
        for (type_mutation, issues) in SYNC_TYPES.iter().zip(&self.sync_mutations) {
            for (result, value) in SYNC_RESULTS.iter().zip(issues) {
                let _ = writeln!(
                    output,
                    "sync_mutations_total{{type=\"{type_mutation}\",result=\"{result}\"}} {}",
                    value.load(Ordering::Relaxed)
                );
            }
        }

        output.push_str(
            "# HELP account_emails_total E-mails de compte (invitation, mot de passe, vérification) remis ou non au serveur de messagerie.\n",
        );
        output.push_str("# TYPE account_emails_total counter\n");
        for (result, value) in EMAIL_RESULTS.iter().zip(&self.account_emails) {
            let _ = writeln!(
                output,
                "account_emails_total{{result=\"{result}\"}} {}",
                value.load(Ordering::Relaxed)
            );
        }

        output
    }
}

/// Compte ce que devient chaque e-mail de compte. Ils ne passent pas par la file :
/// sans ce compte, un serveur de messagerie qui refuse tout ne se verrait qu'au
/// téléphone du support.
pub struct TransportCompte {
    transport: Arc<dyn TransportEmail>,
    metrics: Arc<Metrics>,
}

impl TransportCompte {
    pub fn nouveau(transport: Arc<dyn TransportEmail>, metrics: Arc<Metrics>) -> Self {
        Self { transport, metrics }
    }
}

impl TransportEmail for TransportCompte {
    fn envoyer(&self, message: &MessageEmail) -> Result<(), ErreurTransportEmail> {
        let envoi = self.transport.envoyer(message);
        self.metrics.account_emails[usize::from(envoi.is_err())].fetch_add(1, Ordering::Relaxed);
        envoi
    }
}

fn escape_label(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_compteurs_et_l_histogramme_sont_exposes() {
        let metrics = Metrics::default();
        metrics.record("get", "/health/live", 200, Duration::from_millis(3));
        metrics.record("GET", "/health/live", 200, Duration::from_millis(20));
        metrics.record("GET", "/inconnu", 404, Duration::from_millis(1));

        let rendered = metrics.render_prometheus();
        assert!(rendered.contains(
            "http_requests_total{method=\"GET\",route=\"/health/live\",status=\"200\"} 2"
        ));
        assert!(
            rendered.contains(
                "http_requests_total{method=\"GET\",route=\"/inconnu\",status=\"404\"} 1"
            )
        );
        assert!(
            rendered
                .contains("http_errors_total{method=\"GET\",route=\"/inconnu\",status=\"404\"} 1")
        );
        assert!(!rendered.contains("http_errors_total{method=\"GET\",route=\"/health/live\""));
        assert!(rendered.contains(
            "http_request_duration_seconds_bucket{method=\"GET\",route=\"/health/live\",le=\"0.005\"} 1"
        ));
        assert!(rendered.contains(
            "http_request_duration_seconds_bucket{method=\"GET\",route=\"/health/live\",le=\"0.025\"} 2"
        ));
        assert!(rendered.contains(
            "http_request_duration_seconds_bucket{method=\"GET\",route=\"/health/live\",le=\"+Inf\"} 2"
        ));
        assert!(rendered.contains(
            "http_request_duration_seconds_count{method=\"GET\",route=\"/health/live\"} 2"
        ));
    }

    /// Une alerte dit si 95 % des lectures tiennent en 300 ms, et des écritures en
    /// 800 : sans ces bornes, elle devinerait.
    #[test]
    fn les_budgets_de_latence_sont_des_bornes_exactes() {
        let metrics = Metrics::default();
        for millis in [290, 310, 790, 810] {
            metrics.record("GET", "/lente", 200, Duration::from_millis(millis));
        }
        let rendered = metrics.render_prometheus();
        for (borne, sous) in [("0.25", 0), ("0.3", 1), ("0.5", 2), ("0.8", 3), ("1", 4)] {
            let serie = format!("route=\"/lente\",le=\"{borne}\"}} {sous}\n");
            assert!(rendered.contains(&serie), "{serie}");
        }
    }

    /// `increase()` ne voit pas le premier pas d'une série qui naît avec lui.
    #[test]
    fn les_series_des_alertes_existent_avant_leur_premier_evenement() {
        let rendered = Metrics::default().render_prometheus();
        for serie in [
            "rate_limit_unavailable_total{classe=\"auth\"} 0",
            "rate_limit_unavailable_total{classe=\"export\"} 0",
            "rate_limit_unavailable_total{classe=\"api\"} 0",
            "sync_mutations_total{type=\"mark.record\",result=\"rejected\"} 0",
            "sync_mutations_total{type=\"other\",result=\"applied\"} 0",
            "account_emails_total{result=\"failed\"} 0",
        ] {
            assert!(rendered.contains(serie), "{serie}");
        }
    }

    #[test]
    fn une_saisie_hors_ligne_se_compte_par_type_connu_et_par_issue() {
        let metrics = Metrics::default();
        metrics.record_sync_mutation("mark.record", "conflict");
        metrics.record_sync_mutation("mark.record", "conflict");
        metrics.record_sync_mutation("parent@example.rdc", "rejected");
        let rendered = metrics.render_prometheus();
        for serie in [
            "sync_mutations_total{type=\"mark.record\",result=\"conflict\"} 2",
            "sync_mutations_total{type=\"mark.record\",result=\"applied\"} 0",
            "sync_mutations_total{type=\"other\",result=\"rejected\"} 1",
        ] {
            assert!(rendered.contains(serie), "{serie}");
        }
        assert!(!rendered.contains("example.rdc"));
    }

    #[test]
    fn les_libelles_sont_echappes() {
        assert_eq!(escape_label("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }

    #[test]
    fn les_garde_fous_sont_exposes_dans_les_metriques() {
        let metrics = Metrics::default();
        metrics.record_rate_limit_exceeded("/api/v1/auth/login", "ip");
        metrics.record_rate_limit_exceeded("/api/v1/auth/login", "ip");
        metrics.record_rate_limit_unavailable("auth");
        metrics.record_request_timeout("/api/v1/audit/events/export");

        let rendered = metrics.render_prometheus();
        assert!(rendered.contains(
            "rate_limit_exceeded_total{dimension=\"ip\",route=\"/api/v1/auth/login\"} 2"
        ));
        assert!(rendered.contains("rate_limit_unavailable_total{classe=\"auth\"} 1"));
        assert!(
            rendered.contains("request_timeouts_total{route=\"/api/v1/audit/events/export\"} 1")
        );
        assert!(!rendered.contains("rate_limit_exceeded_total{dimension=\"user\""));
    }
}
