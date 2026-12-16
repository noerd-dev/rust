use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_languages", |table| {
            table.id();
            table.foreign_id("tenant_id").references("noerd_tenants").cascade_on_delete();
            table.string("code").length(5);
            table.string("name");
            table.boolean("is_active").default(true);
            table.boolean("is_default").default(false);
            table.integer("sort_order").default(0);
            table.timestamps();

            table.unique(["tenant_id", "code"]);
        })
        .await?;

    // PHP's schema has MySQL `timestamp` columns; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query("ALTER TABLE `noerd_languages` MODIFY `created_at` timestamp NULL, MODIFY `updated_at` timestamp NULL")
            .statement()
            .await?;
    }

    Ok(())
}
