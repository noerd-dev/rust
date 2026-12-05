use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenant_app", |table| {
            table.id();
            table.foreign_id("tenant_app_id").references("tenant_apps").cascade_on_delete();
            table.foreign_id("tenant_id").references("tenants").cascade_on_delete();
            table.boolean("is_hidden").default(false);
            table.integer("sort_order").default(0);
            table.timestamps();
            table.unique(["tenant_app_id", "tenant_id"]);
        })
        .await
}
