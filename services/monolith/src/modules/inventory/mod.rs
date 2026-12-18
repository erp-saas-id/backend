pub mod product;
pub mod stock;
pub mod warehouse;

use crate::state::AppState;
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(product::routes::router())
        .merge(warehouse::routes::router())
        .merge(stock::routes::router())
}
