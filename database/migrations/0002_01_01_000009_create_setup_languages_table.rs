use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("setup_languages", |table| {
            table.id();
            table.foreign_id("tenant_id").references("tenants").cascade_on_delete();
            table.string("code").length(5);
            table.string("name");
            table.boolean("is_active").default(true);
            table.boolean("is_default").default(false);
            table.integer("sort_order").default(0);
            table.timestamps();
            table.unique(["tenant_id", "code"]);
        })
        .await
}
