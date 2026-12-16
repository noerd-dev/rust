use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_tenant_app", |table| {
            table.id();
            table.foreign_id("tenant_app_id").references("noerd_apps").cascade_on_delete();
            table.foreign_id("tenant_id").references("noerd_tenants").cascade_on_delete();
            table.boolean("is_hidden").default(false);
            table.integer("sort_order").default(0);
            table.timestamps();

            table.unique(["tenant_app_id", "tenant_id"]);
        })
        .await?;

    // PHP's schema has MySQL `timestamp` columns; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query("ALTER TABLE `noerd_tenant_app` MODIFY `created_at` timestamp NULL, MODIFY `updated_at` timestamp NULL")
            .statement()
            .await?;
    }

    Ok(())
}
