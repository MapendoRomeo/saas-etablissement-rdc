//! Métriques HTTP de base exposées au format Prometheus (EN-01-04).
//!
//! Compteurs (débit et erreurs) et histogramme de latence par méthode et
//! route. Aucun label à forte cardinalité : la route provient du motif
//! `MatchedPath` d'Axum, jamais de l'URL brute.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Mutex;
use std::time::Duration;

/// Bornes supérieures de l'histogramme de latence, en millisecondes.
const LATENCY_BUCKETS_MS: [f64; 10] = [
    5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2500.0, 5000.0,
];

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

        output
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

    #[test]
    fn les_libelles_sont_echappes() {
        assert_eq!(escape_label("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }
}
