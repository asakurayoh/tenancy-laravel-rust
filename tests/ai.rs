//! Applications that enable Laravel's optional AI feature.

mod common;

use laravel::ai::{self, Agent};
use laravel::db;
use laravel::http::client;
use laravel::time::ToSpan;
use tenancy::testing::prelude::*;

laravel::db::migrations!(fn conversations = "tests/database/ai");

#[ai::agent(instructions = "Answer a question about the user's projects.")]
struct Assistant;

#[laravel::test]
async fn a_user_cannot_resume_or_prune_another_tenants_conversation() -> laravel::Result<()> {
    let provider = common::bare_provider().migrations(conversations());
    let app = common::create_from(common::configure_providing(provider));
    app.scope(async || {
        app.command("migrate --force").await.assert_successful();
        let acme = common::tenant("acme").await?;
        let globex = common::tenant("globex").await?;
        let _fake = Assistant::fake()
            .reply("Rocket")
            .reply("Reactor")
            .reply("Reactor")
            .prevent_stray_prompts();

        let start = async || {
            let turn = Assistant
                .for_user(("users", 1))
                .prompt("My project?")
                .await?;
            Ok::<_, laravel::Error>(turn.conversation_id.expect("a saved conversation"))
        };
        let first = acme.run(start()).await?;
        let second = globex.run(start()).await?;
        let resume = async |id: &str| {
            Assistant
                .for_user(("users", 1))
                .resume(id)
                .prompt("Which one?")
                .await
        };
        let refused = globex
            .run(resume(&first))
            .await
            .expect_err("same user ID at a different tenant");
        assert_eq!(refused.status().as_u16(), 404);

        let counts = async || {
            Ok::<_, laravel::Error>((
                db::table("agent_conversations").count().await?,
                db::table("agent_conversation_messages").count().await?,
            ))
        };
        assert_eq!(acme.run(counts()).await?, (1, 2));
        assert_eq!(globex.run(counts()).await?, (1, 2));
        app.travel(31.days());
        assert_eq!(acme.run(ai::prune_conversations(30.days())).await?, 1);
        assert_eq!(acme.run(counts()).await?, (0, 0));
        assert_eq!(globex.run(counts()).await?, (1, 2));
        assert_eq!(globex.run(resume(&second)).await?.output, "Reactor");
        assert_eq!(globex.run(counts()).await?, (1, 4));
        Ok(())
    })
    .await
}

#[laravel::test]
async fn identical_embedding_requests_hit_only_the_callers_tenant_cache() -> laravel::Result<()> {
    let app = common::configure_with([
        ("CACHE_STORE", "memory"),
        ("AI_EMBEDDINGS_CACHE_STORE", "tenant-database"),
        ("AI_EMBEDDINGS_PROVIDER", "openai"),
        ("OPENAI_API_KEY", "test"),
        ("OPENAI_BASE_URL", "https://embeddings.test/v1"),
    ]);
    app.scope(async || {
        app.command("migrate --force").await.assert_successful();
        let acme = common::tenant("acme").await?;
        let globex = common::tenant("globex").await?;
        // Fake only HTTP. The framework's embeddings fake supplies a cache of its own.
        let calls = client::fake()
            .with(
                "embeddings.test/v1/embeddings",
                serde_json::json!({
                    "data": [{"index": 0, "embedding": [0.2, 0.8]}],
                    "usage": {"prompt_tokens": 1, "total_tokens": 1}
                }),
            )
            .prevent_stray_requests();
        let cached = async || {
            Ok::<_, laravel::Error>(ai::embed("Project").dimensions(2).cache().await?.cached)
        };
        assert!(!acme.run(cached()).await?);
        assert!(!globex.run(cached()).await?);
        assert!(acme.run(cached()).await?);
        assert!(globex.run(cached()).await?);
        calls.assert_sent_count(2);
        Ok(())
    })
    .await
}

#[laravel::test]
async fn resuming_a_conversation_reads_only_that_tenants_attachment() -> laravel::Result<()> {
    let provider = common::bare_provider().migrations(conversations());
    let app = common::create_from(
        common::configure_providing(provider)
            .with_env("AI_PROVIDER", "openai")
            .with_env("OPENAI_API_KEY", "test")
            .with_env("OPENAI_BASE_URL", "https://assistant.test/v1"),
    );
    app.scope(async || {
        let _disk = laravel::storage::manager().fake("local")?;
        let calls = client::fake()
            .with(
                "assistant.test/v1/responses",
                serde_json::json!({
                    "output": [{"type": "message", "role": "assistant",
                        "content": [{"type": "output_text", "text": "Received"}]}]
                }),
            )
            .prevent_stray_requests();
        app.command("migrate --force").await.assert_successful();
        let acme = common::tenant("acme").await?;
        let globex = common::tenant("globex").await?;
        let start = async || {
            let path = tenancy::storage::path("invoice.pdf");
            laravel::storage::put(&path, "Draft").await?;
            let turn = Assistant
                .for_user(("users", 1))
                .prompt("Read this invoice")
                .attach(ai::Attachment::from_storage(path))
                .await?;
            Ok::<_, laravel::Error>(turn.conversation_id.expect("a saved conversation"))
        };
        let first = acme.run(start()).await?;
        let second = globex.run(start()).await?;
        // Replace both drafts before either resume so a saved copy or shared path fails.
        for (tenant, issuer) in [(&acme, "Acme"), (&globex, "Globex")] {
            tenant
                .run(async {
                    laravel::storage::put(&tenancy::storage::path("invoice.pdf"), issuer).await
                })
                .await?;
        }
        for (tenant, id) in [(&acme, first), (&globex, second)] {
            tenant
                .run(async {
                    Assistant
                        .for_user(("users", 1))
                        .resume(&id)
                        .prompt("Who issued it?")
                        .await
                })
                .await?;
        }
        calls.assert_sent_count(4);
        // The HTTP provider receives the file contents as base64 on each turn.
        let sent = calls.sent();
        for (request, own, other) in [
            (&sent[2], "QWNtZQ==", "R2xvYmV4"),
            (&sent[3], "R2xvYmV4", "QWNtZQ=="),
        ] {
            let body = request.data().to_string();
            assert!(body.contains(own));
            assert!(!body.contains(other));
        }
        Ok(())
    })
    .await
}
