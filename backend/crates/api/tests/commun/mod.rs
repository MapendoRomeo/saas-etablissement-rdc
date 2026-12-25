//! L'application assemblée, telle qu'elle est servie.

use axum::Router;
use socle::banc::Banc;

pub async fn banc() -> Banc {
    let mut banc = Banc::nouveau(Router::new()).await;
    banc.app = api::application(banc.etat.clone());
    banc
}
