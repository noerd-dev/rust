use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_saved_filters", |table| {
            table.id();
            table.foreign_id("tenant_id").references("noerd_tenants").cascade_on_delete();
            table.foreign_id("user_id").references("noerd_users").cascade_on_delete();
            table.string("list");
            table.string("name").length(100);
            table.json("query");
            table.timestamps();

            table.unique(["tenant_id", "user_id", "list", "name"]);
        })
        .await?;

    // PHP's schema has MySQL `timestamp` columns; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query("ALTER TABLE `noerd_saved_filters` MODIFY `created_at` timestamp NULL, MODIFY `updated_at` timestamp NULL")
            .statement()
            .await?;
    }

    Ok(())
}
