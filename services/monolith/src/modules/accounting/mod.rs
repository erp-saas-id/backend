pub mod account;
pub mod invoice;
pub mod journal;

use crate::state::AppState;
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(account::routes::router())
        .merge(journal::routes::router())
        .merge(invoice::routes::router())
}
