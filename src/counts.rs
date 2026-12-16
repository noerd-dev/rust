//! The numbers of navigation entries and dashboard cards (PHP `CountResolverService`, `DashboardCardValue`).

use serde_json::Value;

use crate::ctx::Ctx;

/// The number a navigation entry shows; `null` without one.
pub async fn of_shell(_ctx: &Ctx, _count: &Value) -> laravel::Result<Value> {
    // Counts read lookups and resources: they come with the resource engine.
    Ok(Value::Null)
}
