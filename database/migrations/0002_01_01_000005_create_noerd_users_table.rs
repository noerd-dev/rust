use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_users", |table| {
            table.id();
            table.string("name");
            table.string("email").nullable().unique();
            table.string("username").length(64).nullable().unique();
            table.timestamp("email_verified_at").nullable();
            table.string("password");
            table.boolean("super_admin").default(false);
            table.remember_token();
            table.string("api_token").length(80).nullable().unique();
            table.timestamps();
        })
        .await
}
