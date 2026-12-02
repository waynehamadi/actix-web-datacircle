# Datacircle for actix-web

Find the best GTM APIs. We benchmark all the GTM APIs and we put the results on our website.

Our website: <https://datacircle.dev>

This Rust crate calls Datacircle's open API, <https://api.datacircle.dev/v1>, from an [actix-web](https://github.com/actix/actix-web) app. Your handlers take a `Datacircle` client as an extractor. You can add four routes to your app. Each route answers a call at your app's address. You need no key and no account.

| Method | Answer | Call | Route |
| --- | --- | --- | --- |
| `list_apis()` | Every GTM API on Datacircle, with the API's slug, number of plans, number of providers and best plan | `GET /apis` | `/apis` |
| `best_plans(slug, limit)` | One API's plans, sorted by score out of 100, best first. Each plan comes with a rank and a price per 1,000 calls | `GET /apis/{slug}/best` | `/apis/{slug}/best` |
| `search_plans(&search)` | Plans that match a provider or plan name, on all APIs or on one API. You can sort them by score, provider or price | `GET /plans` | `/plans` |
| `provider(slug, plans)` | The APIs a provider sells, and the provider's rank on each API | `GET /providers/{slug}` | `/providers/{slug}` |

## Install

```sh
cargo add actix-web-datacircle --git https://github.com/waynehamadi/actix-web-datacircle --tag v0.1.0
```

The crate needs actix-web 4.9 or later and Rust 1.85 or later.

## Take the client in a handler

Give the client to your app with `app_data`. A handler then takes `Datacircle` as an extractor:

```rust,no_run
use actix_web::{App, HttpServer, get, web};
use actix_web_datacircle::{Datacircle, Error};

#[get("/best/{slug}")]
async fn best(datacircle: Datacircle, slug: web::Path<String>) -> Result<web::Json<Vec<String>>, Error> {
    let best = datacircle.best_plans(&slug, Some(3)).await?;
    Ok(web::Json(best.plans.iter().map(|plan| format!("{} {}", plan.provider, plan.plan)).collect()))
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let datacircle = Datacircle::new();
    HttpServer::new(move || {
        App::new()
            .app_data(datacircle.clone())
            .service(best)
            .service(actix_web_datacircle::scope("/datacircle"))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
```

`GET /best/email-finder` gives the 3 best plans for the email-finder API. You can also give the client as `web::Data::new(datacircle)`. A handler can take `web::Data<Datacircle>` as well as `Datacircle`.

Leave out `app_data` and the extractor makes a client with no timeout.

## The routes

`actix_web_datacircle::scope("/datacircle")` gives a scope with four routes. `actix_web_datacircle::configure` adds the four routes to your own scope. Each route answers `GET` and `HEAD` with the JSON of the API, unchanged:

```sh
curl 'http://127.0.0.1:8080/datacircle/apis/email-finder/best?limit=3'
curl 'http://127.0.0.1:8080/datacircle/plans?api=email-finder&sort=price&limit=5'
curl 'http://127.0.0.1:8080/datacircle/providers/bright-data?plans=best'
```

A route passes on the query parameters of the call and no others. On a refused call, the route answers with the status and error message of the API. A 404 for an unknown API also lists every slug. A 429 keeps the `Retry-After` of the API. On an API error or a lost connection to the API, the route answers 502. After the timeout of the client, the route answers 504.

By default, the routes use the Datacircle client in your app data. `scope("/datacircle").app_data(datacircle)` gives the scope a separate client.

## The calls

```rust,no_run
use actix_web_datacircle::{Datacircle, Error, ProviderPlans, Search, Sort};

#[actix_web::main]
async fn main() -> Result<(), Error> {
    let datacircle = Datacircle::new();

    let apis = datacircle.list_apis().await?;
    let best = datacircle.best_plans("email-finder", Some(3)).await?;
    let search = Search::new().api("email-finder").sort(Sort::Price).limit(5);
    let cheapest = datacircle.search_plans(&search).await?;
    let provider = datacircle.provider("bright-data", ProviderPlans::Best).await?;

    println!("{} APIs, {} plans for {}", apis.len(), cheapest.total, best.api);
    for plan in &best.plans {
        println!("{:?}. {} {}: {:?}/100, ${:?} per 1,000", plan.rank, plan.provider, plan.plan, plan.score, plan.per_thousand);
    }
    println!("{} sells {} APIs", provider.provider, provider.apis.len());
    Ok(())
}
```

Each `Plan` holds these keys: provider, plan, rank, score, price per 1,000, billing and the plan's page on datacircle.dev. `plan.raw` holds every key from the API answer. We explain each key at <https://datacircle.dev/fields>. `datacircle.raw("/apis/email-finder/best", &[("limit", "3")])` gives the raw JSON of any call.

The client asks for gzip. Some answers pass 10 MB. On a 429, the client waits once for the time in the `Retry-After` header.

## Set up the client

```rust,no_run
use std::time::Duration;
use actix_web::App;
use actix_web_datacircle::Datacircle;

let datacircle = Datacircle::builder()
    .timeout(Duration::from_secs(20))
    .build();
let app = App::new()
    .app_data(datacircle)
    .service(actix_web_datacircle::scope("/datacircle"));
```

The timeout covers each call and the wait on a 429. The builder also has `base_url` for a different API address. Pass your own `reqwest::Client` to `http_client`.

## Errors

A failed call gives an `Error`. `status()` gives the API's status code on a refusal, as 404 for an unknown slug. The status is 502 on an API failure. The status is 504 after the request timeout. `message()` gives the API's error message. A handler can return the `Error`. actix-web then replies with the same status code and error message.

## TLS

The calls use rustls. To use the TLS of your system instead, build with `--no-default-features --features native-tls`.

## Links

- Our website: <https://datacircle.dev>
- The API: <https://api.datacircle.dev/v1>
- API spec: <https://api.datacircle.dev/v1/openapi.json>
- License: MIT
