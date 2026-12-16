use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_collection_entries", |table| {
            table.id();
            table.foreign_id("tenant_id").references("noerd_tenants").cascade_on_delete();
            table.foreign_id("setup_collection_id").references("noerd_collections").cascade_on_delete();
            table.json("data").nullable();
            table.integer("sort").default(0);
            table.timestamps();
        })
        .await?;

    // PHP's schema has MySQL `timestamp` columns; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query("ALTER TABLE `noerd_collection_entries` MODIFY `created_at` timestamp NULL, MODIFY `updated_at` timestamp NULL")
            .statement()
            .await?;
    }

    Ok(())
}
