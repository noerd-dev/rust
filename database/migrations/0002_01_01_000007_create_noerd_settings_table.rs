use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_settings", |table| {
            table.id();
            table.foreign_id("tenant_id").unique().references("noerd_tenants").cascade_on_delete();
            table.string("currency").length(3).default("EUR");
            table.string("locale").length(10).nullable();
            table.string("default_language").length(10).nullable();
            table.timestamps();
        })
        .await?;

    // PHP's schema has MySQL `timestamp` columns; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query("ALTER TABLE `noerd_settings` MODIFY `created_at` timestamp NULL, MODIFY `updated_at` timestamp NULL")
            .statement()
            .await?;
    }

    Ok(())
}
