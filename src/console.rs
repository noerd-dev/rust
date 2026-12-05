//! noerd's console commands.

use laravel::console::{Console, command};
use laravel::db;

use crate::models::Tenant;

/// Install the setup app and give it to every tenant.
#[command("noerd:install")]
pub async fn install(console: &mut Console) -> laravel::Result<()> {
    let setup = crate::setup::install().await?;
    let tenant_ids: Vec<i64> = db::table("tenants").pluck("id").await?;
    for tenant_id in tenant_ids {
        if let Some(tenant) = Tenant::find(tenant_id).await? {
            tenant.assign_app(&setup).await?;
            crate::setup::ensure_tenant_defaults(tenant.id).await?;
        }
    }
    console.line("The setup app is installed.");
    Ok(())
}
