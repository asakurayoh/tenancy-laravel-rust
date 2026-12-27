---
title: PlanetScale PostgreSQL
---

<img class="provider-light" src="../.vitepress/theme/planetscale/full-black.svg" width="174" alt="" />
<img class="provider-dark" src="../.vitepress/theme/planetscale/full-white.svg" width="174" alt="" />

# PlanetScale PostgreSQL

PlanetScale uses the branch ID in the connection username to route each login. Give each tenant its own PostgreSQL role and schema, then add the branch ID only when connecting.

## Configure your branch

Copy the [direct primary connection](https://planetscale.com/docs/postgres/connecting) from PlanetScale. Replace the example host, database, username and password with your own. Copy the branch ID from the username into `TENANCY_POSTGRES_USERNAME_SUFFIX`, including the leading dot. Keep your existing `APP_KEY`.

```ini
DATABASE_URL=postgresql://postgres.abc123xyz:example@example.com:5432/app?sslmode=verify-full&sslrootcert=system
TENANCY_ISOLATION=schema
TENANCY_STRICT=true
TENANCY_SCHEMA_ROLES=true
TENANCY_SCHEMA_USERS=true
TENANCY_POSTGRES_USERNAME_SUFFIX=.abc123xyz
TENANCY_MAX_CONNECTIONS=2
TENANCY_MAX_OPEN_TENANTS=10
```

Name the database explicitly in every URL, including read and write URLs. Keep certificate verification enabled. Laravel Rust 0.7 supports `sslmode=verify-full&sslrootcert=system` and ignores the optional `sslnegotiation=direct` parameter.

## Check the tenant identity

With the default prefix and a tenant key of `bluefinch`, you should see these names.

| Where | Value |
| --- | --- |
| Central connection username | `postgres.abc123xyz` |
| Tenant connection username | `tenant_bluefinch.abc123xyz` |
| PostgreSQL role and schema | `tenant_bluefinch` |

The package keeps your central credentials intact. It builds each tenant username from the SQL role and adds the suffix once. Role ownership, grants, password derivation and cleanup use the original tenant identity.

On a disposable branch, provision two tenants through your application. Run this query inside each [tenant scope](/guide/running-as-a-tenant).

```sql
SELECT session_user, current_user, current_schema();
```

For `bluefinch`, all three values should be `tenant_bluefinch`. Switch back to the first tenant after querying the second to check pool reuse. Each tenant should see only its own data. If either user includes the branch ID, check the endpoint and routing configuration. Keep strict identity checks enabled.

## Use direct connections

Use **port 5432** for requests, workers, migrations and teardown. [PlanetScale PgBouncer](https://planetscale.com/docs/postgres/connecting/pgbouncer) on port 6432 uses transaction pooling. A later transaction may run on a different backend, which breaks the session assumptions behind `search_path`, identity checks and advisory locks.

The example targets ten warm tenant pools per process with up to two connections each. Active tenants can exceed the warm pool target. [Budget connections](/guide/isolation-modes#connections) across all processes and leave room for the central pool, workers and administrative sessions.

## Check permissions before deployment

PlanetScale supports [roles created through SQL](https://planetscale.com/docs/postgres/connecting/roles). These roles do not appear in the dashboard. Test the full lifecycle with the provisioning login you plan to deploy.

- **Provisioning** requires permission to create and administer roles, comment on them, grant membership and create schemas owned by those roles. The application needs access through membership to write the identity marker and must be able to acquire advisory locks.
- **Migrations** run with the tenant's own login. Check that each tenant can create tables in its schema.
- **Teardown** requires permission to disable logins, end tenant sessions with `pg_terminate_backend` and drop the schema and role. Delete a test tenant and confirm the other still works.

Keep administrative privileges off tenant roles. If a permission check fails, review the provisioning login's membership and ownership with your provider.

## Changing branches or credentials

If a dotted central username and the configured suffix disagree, the package refuses the route. Update both together and recycle application and worker pools. Changing the suffix leaves tenant passwords alone. If you rotate `APP_KEY`, run `laravel tenants:migrate` in the same deployment and recycle pools.

For ordinary PostgreSQL, omit the setting. The package never infers a route from a dotted username. See [PostgreSQL connection usernames](/guide/isolation-modes#postgresql-connection-usernames) for other providers and database-per-tenant logins.

## Compatibility

This community guide is maintained by the tenancy package authors. Routing tests used PostgreSQL 18 and 19 behind a local proxy. They did not exercise PlanetScale's live routing, TLS or managed permissions. Check [PlanetScale's supported versions](https://planetscale.com/docs/postgres/cluster-configuration/versions) before choosing a production branch.
