use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("setup_collections", |table| {
            table.id();
            table.foreign_id("tenant_id").references("tenants").cascade_on_delete();
            table.string("collection_key");
            table.string("name").nullable();
            table.integer("sort").default(0);
            table.timestamps();
            table.unique(["tenant_id", "collection_key"]);
        })
        .await
}
