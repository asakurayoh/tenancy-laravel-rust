# The central application

Your central application is everything that does not belong to a single tenant: your marketing site, sign-up flow, admin panel, and the `tenants` table itself. This page explains where central code runs and how to prevent unscoped code from accidentally hitting your central database.

## Where central code runs

Every incoming host falls into one of three buckets:

| Host | Request runs as |
| --- | --- |
| One of your [central domains](/guide/identification#how-a-request-is-identified) | Central application |
| A tenant's subdomain or custom domain | That tenant |
| Anything else | Rejected with `404` |

The service provider enforces this in global middleware, so it covers every route: `web`, `api`, package routes, and ungrouped routes. Routes cannot opt out. On `acme.example.com`, every route runs as `acme`. On an unknown host (such as a nonexistent subdomain or a deleted tenant's domain), every route returns `404`.

If your central app is reachable under more than one hostname (such as `www.example.com`, or `127.0.0.1` in local development), list them all in `TENANCY_CENTRAL_DOMAINS`. Laravel's built-in health check (`routing.health("/up")`) responds on any host.

Console commands, scheduled tasks, and jobs dispatched outside a tenant run in the central context by default. Inside tenant code, use [`tenancy::central`](/guide/running-as-a-tenant#reaching-the-central-database) when you need to query the central database.

## Choosing your application structure

You choose where your central admin lives. It can share your marketing site's host or have a subdomain of its own. Either way, your tenants can keep the same URLs.

| Marketing home | Central admin | Tenant home |
| --- | --- | --- |
| `www.example.com` | `www.example.com/admin` | `acme.example.com` |
| `www.example.com` | `www.example.com/app` | `acme.example.com` |
| `www.example.com` | `admin.example.com` | `acme.example.com` |
| `www.example.com` | `app.example.com` | `acme.example.com` |

In any of these layouts, you can [give tenants custom domains](/guide/identification#mixing-subdomains-and-custom-domains) and keep their subdomains working.

### Put the admin at a path on your marketing site

For `www.example.com/admin`, you only need the apex domain and `www` as central hosts. Set [the tenant subdomain root](/guide/identification#choosing-tenant-subdomains) to `example.com` so tenants get `acme.example.com` instead of `acme.www.example.com`.

```ini
APP_URL=https://example.com
TENANCY_CENTRAL_DOMAINS=example.com,www.example.com
TENANCY_SUBDOMAIN_ROOTS=example.com
```

```rust
use tenancy::http::{RequireCentral, RequireTenant};

route.domain("www.example.com").middleware(RequireCentral).group(|route| {
    route.get("/", marketing::home);
    route.get("/admin", admin::dashboard);
});

route.get("/", workspace::home).middleware(RequireTenant);
```

For `www.example.com/app`, change `"/admin"` to `"/app"`. The configuration stays the same. These are ordinary web routes. You only need `IdentifyTenantByPath` when a path segment names a tenant.

### Give the admin its own subdomain

For `admin.example.com`, add that host to your central domains and give it its own route group.

```ini
APP_URL=https://example.com
TENANCY_CENTRAL_DOMAINS=example.com,www.example.com,admin.example.com
TENANCY_SUBDOMAIN_ROOTS=example.com
```

```rust
use tenancy::http::{RequireCentral, RequireTenant};

route.domain("www.example.com").middleware(RequireCentral).group(|route| {
    route.get("/", marketing::home);
});

route.domain("admin.example.com").middleware(RequireCentral).group(|route| {
    route.get("/", admin::dashboard);
});

route.get("/", workspace::home).middleware(RequireTenant);
```

For `app.example.com`, replace `admin.example.com` in both the central domains list and the route group. Both `admin` and `app` are [reserved tenant keys](/guide/identification#reserved-keys) by default. Reserving a key alone leaves that subdomain at `404`. Listing the host as central lets it serve your application.

### Keep the routes separate

Laravel matches the host-specific routes first. On `acme.example.com`, the remaining `/` route serves the tenant home. On the bare `example.com`, `RequireTenant` rejects it with `404`. You can redirect the bare domain to `www.example.com` if you want it to serve the marketing site too.

`RequireCentral` allows any central host. Use `domain(...)` to limit a route to one of them. In both examples, `acme.example.com/admin` returns `404`. Add your usual authentication and admin authorization checks to the dashboard and every other admin route.

## Strict mode

Turn strict mode on in every new application: the [installation guide](/guide/installation#turn-on-strict-mode) does, and `tenants:check` warns while it's off. By default, code with no tenant context runs against your central database. That requires the least setup, but it has a downside: if code *accidentally* loses its tenant context (for example, a job that forgot [`TenantAware`](/guide/queues)), it silently queries your central database instead. If the central database happens to have a table with the same name (such as `users`), those queries succeed against the wrong data.

Strict mode makes unscoped work fail instead:

```ini
TENANCY_STRICT=true
```

With strict mode enabled, every piece of code runs in one of three explicit states:

| State | What runs here | Database & helper behavior |
| --- | --- | --- |
| Tenant | Tenant requests, `tenant.run(..)`, and `TenantAware` jobs dispatched by a tenant | Queries hit the tenant's database; helpers prefix with the tenant key |
| Central | Requests to a central domain, `tenancy::central(..)`, and `TenantAware` jobs dispatched centrally | Queries hit the central database; helpers return unprefixed names |
| Unscoped | Everything else (plain commands, scheduled tasks, jobs without `TenantAware`, workflow steps without `tenancy::queue::as_tenant`) | Queries fail with an error telling you to run as a tenant or wrap in `tenancy::central(..)`. `tenancy::cache::key`, `tenancy::redis::key`, `tenancy::storage::path`, `tenancy::broadcast::channel`, `tenancy::broadcast::prefix`, and `tenancy::workflow::token` panic instead of returning shared names, and a [tenant cache store](/guide/cache#tenant-stores) returns an error |

You do not need an extra database connection. Your central connection stays your default `DB_CONNECTION` with a single pool, and your central models stay pinned to it by name.

What changes when you turn on strict mode:

- Run central migrations and seeders with an explicit connection name: `laravel migrate --database central` (using your central connection's name).
- Wrap central queries in console commands and scheduled tasks inside `tenancy::central(..)`, since commands start unscoped. The built-in `tenants:*` commands already do this.
- Add `TenantAware` to every job, including central ones. A `TenantAware` job dispatched with no tenant runs in the central context, while a job without `TenantAware` fails. That guarantees a tenant job that forgets `TenantAware` fails loudly instead of touching central tables.
- Wrap workflow steps in `tenancy::queue::as_tenant`. A workflow's `handle` and its unwrapped steps start unscoped and fail. See [Queues](/guide/queues#workflows).
- The scheduler takes the overlap locks of `without_overlapping` and `on_one_runner` unscoped, so they fail on a store on the default connection, such as Laravel's `database` store as it comes, and on a [tenant store](/guide/cache#tenant-stores), and those tasks don't run. That includes the provider's own scheduled `tenants:prune` and `provisioning:dispatch`. Give the scheduler a `database` store on the central connection by name, or Laravel's `redis` store, as [The scheduler](/guide/cache#the-scheduler) shows.
- With a tenant store as your default cache, Laravel's queue worker can't release a central unique job's lock, `queue:restart`, `queue:pause` and `queue:continue` fail, and `max_errors` counts nothing. See [Strict mode](/guide/cache#strict-mode) in the cache guide.

Strict mode works with Laravel's `refresh_database` in tests, so your tests enforce the exact same rules as production.

## Central in a schema of its own

When using [a schema for each tenant](/guide/isolation-modes#a-schema-for-each-tenant) on PostgreSQL, you can move your central tables into their own schema so `public` stays free for extensions:

```ini
TENANCY_CENTRAL_SCHEMA=central
TENANCY_SEARCH_PATH=public
```

The provider creates the `central` schema and sets your central connection's search path to `central`, followed by `TENANCY_SEARCH_PATH`. Your central migrations then create their tables in `central` on both new and existing databases.

With central tables out of `public`, `schema` tenants can safely include `public` on their search path, so extensions installed in `public` (like `pg_trgm`) work for every tenant without being relocated. In `schema` mode, tenants are still blocked from using the central schema or adding it to their search path.

With [shared tables](/guide/isolation-modes#shared-tables) (`TENANCY_ISOLATION=rows`), the shared tables live in the central schema, so tenant connections use it as their search path too.

When using `TENANCY_CENTRAL_SCHEMA`, do not replace the central connection in your app configuration; modify the one the package gives you.

## Rate limits

Laravel's built-in `Throttle` middleware tracks request counts by user ID or client IP in your default cache store. With a [tenant store](/guide/cache#tenant-stores) as your default, each tenant's counts are its own. With the database cache driver in `database` or `schema` isolation, each tenant gets its own cache table automatically. On a shared cache store like Redis, user `1` at one tenant and user `1` at another tenant would share the same counter.

Use the package's `Throttle` middleware instead. It accepts the same limits (including `per_second`, `per_minute`, `per_hour`, `per_day`, and `per(max, span)` with Laravel's spans) and isolates counters per tenant on every cache store:

```rust
use laravel::time::ToSpan;
use tenancy::http::Throttle;

route.post("/messages", messages::store).middleware(Throttle::per_minute(60));
route.post("/exports", exports::store).middleware(Throttle::per(5, 10.minutes()));
```

If you call `laravel::rate_limit` directly, prefix the key with `tenancy::cache::key`:

```rust
let key = tenancy::cache::key(&format!("login:{}", user.id));
```

### Login attempts

To verify credentials without signing anyone in (for example, on an API route or before checking extra account rules), call `auth.validate(&email, &password).await?` after the tenant is identified. When your `User` model uses the tenant connection, `auth.validate` checks only the identified tenant's users; identification is not authorization, so verify the caller's access to the tenant separately.

Laravel's `auth.attempt(..)` and `auth.validate(..)` throttle to five attempts per minute by default under `login:{max}:{millis}:{email}|{network}` (an IPv4 address or an IPv6 `/64` network), and `TwoFactor` throttles under `two_factor:{purpose}:{type}:{id}`, both with no tenant in the key. With a [tenant store](/guide/cache#tenant-stores) as your default, the store puts the tenant in the key, so it's fine. With the database cache store in `database` or `schema` isolation, those counts are kept in the tenant's own database, so it's fine too. On a store every tenant shares, such as Redis or Laravel's `database` store with `rows` isolation, two tenants with a user `ada@example.com` (or matching user IDs for two-factor codes) share one count. A successful login at one tenant then clears the count at the other: someone who can sign in to their own tenant with that email can keep guessing the password at yours.

The simplest fix is a tenant store. If you must keep a shared store, also count login attempts yourself with the tenant in the key and `ip_network()` for IPv6 `/64` grouping. This is Laravel's [clearing attempts](https://github.com/laravel/rust-framework/blob/0.x/docs/rate-limiting.md#clearing-attempts) example, with `tenancy::cache::key` added:

```rust
let key = tenancy::cache::key(&format!(
    "login:{}|{}",
    login.email.ascii().to_lowercase(),
    login.request().ip_network()
));

rate_limit::attempt(&key, Limit::per_minute(5)).await??;
auth.attempt(&login.email, &login.password).await?;
rate_limit::clear(&key).await?;
```

Your own count stops the guessing, because another tenant can't clear it. It doesn't turn Laravel's count off, so failed logins at one tenant can still briefly lock out the same email from the same network at another. Two-factor codes need a count of their own in the same way. Only a tenant store keeps Laravel's own counts apart.

## Constructing work centrally

Use `tenancy::central(tenancy::defer(|| db::transaction(async |tx| save(tx).await))).await?` when constructing the transaction selects its connection.
