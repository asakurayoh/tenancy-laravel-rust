---
title: Supabase
---

<img class="provider-light" src="../.vitepress/theme/supabase/logo-green-black.svg" width="164" alt="" />
<img class="provider-dark" src="../.vitepress/theme/supabase/logo-green-white.svg" width="164" alt="" />

# Supabase

Start with a **direct connection on port 5432**. If your application only has IPv4 and your project uses IPv6, try the [shared session pooler](#connect-over-ipv4-with-supavisor) on the same port. The two endpoints use different usernames.

## Protect central data first

Supabase's [Data API](https://supabase.com/docs/guides/api/securing-your-api) can reach exposed schemas independently of Laravel's tenant scopes. If you only use PostgreSQL, disable the Data API before migrating. Otherwise, keep tenant schemas out of the exposed list and review existing and default grants on `public` for `anon`, `authenticated` and `service_role`. Protect exposed tables with appropriate policies. Check central tenant records, queues and sessions too.

## Configure a direct connection

Open **Connect** in the dashboard and choose **Direct connection**. Replace the example project reference and credentials. URL-encode special characters in the password. Download the [server root certificate](https://supabase.com/docs/guides/database/psql) from Database settings and set its path on every application and worker host. Keep your existing `APP_KEY`.

```ini
DATABASE_URL=postgresql://postgres:example@db.abcdefghijklmnopqrst.supabase.co:5432/postgres?sslmode=verify-full&sslrootcert=/etc/ssl/supabase.cer
TENANCY_ISOLATION=schema
TENANCY_STRICT=true
TENANCY_SCHEMA_ROLES=true
TENANCY_SCHEMA_USERS=true
TENANCY_MAX_CONNECTIONS=2
TENANCY_MAX_OPEN_TENANTS=10
```

Leave `TENANCY_POSTGRES_USERNAME_SUFFIX` unset. The direct hostname includes the project reference. With the default prefix, the tenant `bluefinch` connects as `tenant_bluefinch`. Direct connections use IPv6 unless you have the IPv4 add-on.

## Connect over IPv4 with Supavisor

Choose **Session pooler** in the dashboard. Keep the schema settings above and replace the connection URL. Use the exact pooler host from your project and the same project reference in both lines.

```ini
DATABASE_URL=postgresql://postgres.abcdefghijklmnopqrst:example@aws-0-us-east-1.pooler.supabase.com:5432/postgres?sslmode=verify-full&sslrootcert=/etc/ssl/supabase.cer
TENANCY_POSTGRES_USERNAME_SUFFIX=.abcdefghijklmnopqrst
```

Supabase documents [custom role usernames](https://supabase.com/docs/guides/database/connecting-to-postgres) in the form `role.project_ref`. The client sends `tenant_bluefinch.abcdefghijklmnopqrst`. PostgreSQL must still report `tenant_bluefinch` as both `session_user` and `current_user`. Remove the suffix when returning to a direct connection and restart workers to rebuild pools.

Avoid **port 6543**. Both transaction poolers can change backends between transactions, breaking session advisory locks and `search_path`. [Supavisor session mode](https://supabase.com/kb/troubleshooting/supavisor-faq-YyP5tI) keeps a backend assigned to each connected client. Its pool size applies per user, database and mode. Each tenant has a separate user, so [budget connections](/guide/isolation-modes#connections) across all tenants, processes and Supabase services.

## Verify roles and cleanup

Supabase's [postgres role](https://supabase.com/docs/guides/database/postgres/roles) can create roles and has limited administrative privileges. Let tenancy create the SQL roles. Keep Supabase Auth users and API roles separate from tenant database logins.

Run the [two-tenant deployment checks](/guide/isolation-modes#check-a-managed-postgresql-deployment) in a disposable project through the endpoint you plan to use. Check role comments, membership, termination of active sessions and role removal. With Supavisor, also confirm that reconnecting after a password change uses the new credentials and that closing a session releases its locks. If you rotate `APP_KEY`, run `laravel tenants:migrate` in the same deployment and restart workers.

This community guide is based on Supabase's documentation and local PostgreSQL 18 and 19 tests. The local router only simulates username translation. We haven't verified Supavisor, hosted TLS or managed permissions on a live project.
