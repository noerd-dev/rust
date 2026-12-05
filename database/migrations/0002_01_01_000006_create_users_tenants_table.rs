use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users_tenants", |table| {
            table.foreign_id("user_id").references("noerd_users").cascade_on_delete();
            table.foreign_id("tenant_id").references("tenants").cascade_on_delete();
            table.string("profile_key").length(32).nullable();
            table.timestamps();
            table.primary(["user_id", "tenant_id"]);
        })
        .await
}
