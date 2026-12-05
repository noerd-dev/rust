use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("setup_collection_entries", |table| {
            table.id();
            table.foreign_id("tenant_id").references("tenants").cascade_on_delete();
            table.foreign_id("setup_collection_id").references("setup_collections").cascade_on_delete();
            table.json("data").nullable();
            table.integer("sort").default(0);
            table.timestamps();
        })
        .await
}
