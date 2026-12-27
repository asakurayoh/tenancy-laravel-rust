---
title: Neon
---

<img class="provider-light" src="../.vitepress/theme/neon/logo-light.svg" width="126" alt="" />
<img class="provider-dark" src="../.vitepress/theme/neon/logo-dark.svg" width="126" alt="" />

# Neon

Use the **direct, read-write endpoint** for your Neon branch. The hostname identifies the endpoint, so leave `TENANCY_POSTGRES_USERNAME_SUFFIX` unset. A tenant named `bluefinch` signs in as `tenant_bluefinch` with the default prefix.

## Configure schema isolation

In Neon's **Connect** dialog, select the branch, database and provisioning role. Turn off connection pooling. Replace the example credentials, hostname and database below. URL-encode special characters in the password and keep your application's existing `APP_KEY`.

```ini
DATABASE_URL=postgresql://neondb_owner:example@ep-example.us-east-2.aws.neon.tech:5432/neondb?sslmode=verify-full&sslrootcert=system
TENANCY_ISOLATION=schema
TENANCY_STRICT=true
TENANCY_SCHEMA_ROLES=true
TENANCY_SCHEMA_USERS=true
TENANCY_MAX_CONNECTIONS=2
TENANCY_MAX_OPEN_TENANTS=10
```

Keep the full hostname for TLS and routing. [Neon recommends certificate and hostname verification](https://neon.com/docs/connect/connect-securely). Laravel Rust 0.7 accepts the TLS options above and ignores `channel_binding`. If your deployment requires channel binding, this configuration cannot enforce it.

## Plan for one role per tenant

Neon limits each branch to [500 roles](https://neon.com/docs/manage/roles). Count existing application and administrative roles before estimating how many tenants fit. Closing an idle pool leaves its role in place.

Let tenancy create the tenant roles through SQL. Roles created through the Neon Console or API receive powerful `neon_superuser` membership by default. Tenant logins must never have that membership.

Use a provisioning login with `CREATEROLE`, database `CREATE`, and access to the central schema. On PostgreSQL 16 and later, the creator gets the `ADMIN` option on roles it creates. The package grants membership back to the provisioning login so it can assign schema ownership and write the identity marker. Keep inheritance enabled. Review [public schema and function privileges](https://neon.com/docs/manage/database-access) before storing central data.

## Keep sessions on one backend

Avoid hostnames containing `-pooler` for requests, jobs, migrations and cleanup. [Neon's PgBouncer](https://neon.com/docs/connect/connection-pooling) uses transaction pooling. It cannot preserve session advisory locks or a tenant's `search_path` across transactions.

The example targets ten warm pools per process with two connections each. [Budget for bursts](/guide/isolation-modes#connections), the central pool and every worker against your compute's connection limit.

## Verify your branch

Run the [two-tenant deployment checks](/guide/isolation-modes#check-a-managed-postgresql-deployment) on a disposable branch. Include deletion while a worker holds a connection. Neon documents permission for `neon_superuser` members to terminate ordinary tenant sessions. Confirm your provisioning login can do so.

This community guide is based on Neon's documentation and local PostgreSQL 18 and 19 tests. We haven't tested a live Neon endpoint or its managed permissions.
