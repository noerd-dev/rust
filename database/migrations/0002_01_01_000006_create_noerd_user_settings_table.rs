use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_user_settings", |table| {
            table.id();
            table.foreign_id("user_id").unique().references("noerd_users").cascade_on_delete();
            table.foreign_id("selected_tenant_id").nullable().references("noerd_tenants").null_on_delete();
            table.string("locale").length(5).default("en");
            table.string("format_locale").length(10).nullable();
            table.timestamps();
        })
        .await?;

    // PHP's schema has MySQL `timestamp` columns; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query("ALTER TABLE `noerd_user_settings` MODIFY `created_at` timestamp NULL, MODIFY `updated_at` timestamp NULL")
            .statement()
            .await?;
    }

    Ok(())
}
