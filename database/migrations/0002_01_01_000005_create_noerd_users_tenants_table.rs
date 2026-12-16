use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_users_tenants", |table| {
            table.foreign_id("user_id").references("noerd_users").cascade_on_delete();
            table.foreign_id("tenant_id").references("noerd_tenants").cascade_on_delete();
            table.string("profile_key").length(32).nullable();
            // The SHA-256 hash of a membership's REST token: it names the person and the tenant.
            table.string("api_token").length(64).nullable().unique();
            table.timestamps();

            table.primary(["user_id", "tenant_id"]);
        })
        .await?;

    // PHP's schema has MySQL `timestamp` columns; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query("ALTER TABLE `noerd_users_tenants` MODIFY `created_at` timestamp NULL, MODIFY `updated_at` timestamp NULL")
            .statement()
            .await?;
    }

    Ok(())
}
