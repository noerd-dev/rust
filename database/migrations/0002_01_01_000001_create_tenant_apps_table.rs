use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenant_apps", |table| {
            table.id();
            table.string("title");
            table.string("name").unique();
            table.string("icon");
            table.string("route");
            table.boolean("is_active").default(true);
            table.timestamps();
        })
        .await
}
