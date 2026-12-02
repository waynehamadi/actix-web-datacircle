//! The API's four calls as routes of the app.

use actix_web::{HttpRequest, HttpResponse, Route, Scope, guard, http::header::ContentType, web};
use bytes::Bytes;

use crate::{Datacircle, Error};

/// A scope at `path` with the four routes of [`configure`]:
///
/// ```
/// use actix_web::App;
///
/// let app = App::new().service(actix_web_datacircle::scope("/datacircle"));
/// ```
///
/// Its routes take the client of the scope or the app: `scope("/datacircle").app_data(client)` gives it one of its own.
pub fn scope(path: &str) -> Scope {
    web::scope(path).configure(configure)
}

/// Four routes, each answering one call of the API from the app's own address with its JSON as it came: `GET` (and
/// `HEAD`) `/apis`, `/apis/{slug}/best`, `/plans` and `/providers/{slug}`. Only the call's own query parameters are
/// passed on. A call that fails answers in the API's status and words, an API down 502, past the client's timeout
/// 504. They take the client the app was given, as the [`Datacircle`] extractor does. Put them in a scope of yours,
/// `web::scope("/gtm").configure(actix_web_datacircle::configure)`, or use [`scope`].
pub fn configure(config: &mut web::ServiceConfig) {
    config
        .service(web::resource("/apis").route(read().to(list_apis)))
        .service(web::resource("/apis/{slug}/best").route(read().to(best_plans)))
        .service(web::resource("/plans").route(read().to(search_plans)))
        .service(web::resource("/providers/{slug}").route(read().to(provider)));
}

/// A route for `GET` and `HEAD`.
fn read() -> Route {
    web::route().guard(guard::Any(guard::Get()).or(guard::Head()))
}

async fn list_apis(client: Datacircle) -> Result<HttpResponse, Error> {
    client.call(&["apis"], &query(&[], "")).await.map(json)
}

async fn best_plans(client: Datacircle, slug: web::Path<String>, request: HttpRequest) -> Result<HttpResponse, Error> {
    client
        .call(
            &["apis", slug.as_str(), "best"],
            &query(&["limit"], request.query_string()),
        )
        .await
        .map(json)
}

async fn search_plans(client: Datacircle, request: HttpRequest) -> Result<HttpResponse, Error> {
    let keys = ["api", "query", "sort", "limit", "offset"];
    client
        .call(&["plans"], &query(&keys, request.query_string()))
        .await
        .map(json)
}

async fn provider(client: Datacircle, slug: web::Path<String>, request: HttpRequest) -> Result<HttpResponse, Error> {
    client
        .call(
            &["providers", slug.as_str()],
            &query(&["plans"], request.query_string()),
        )
        .await
        .map(json)
}

/// The call's own parameters from the visitor's query: the first value of each, the empty ones dropped.
fn query(keys: &[&'static str], raw: &str) -> Vec<(&'static str, String)> {
    let pairs: Vec<_> = form_urlencoded::parse(raw.as_bytes()).collect();
    keys.iter()
        .filter_map(|key| {
            let (_, value) = pairs.iter().find(|(name, _)| name == key)?;
            (!value.is_empty()).then(|| (*key, value.to_string()))
        })
        .collect()
}

/// The API's JSON as it came.
fn json(body: Bytes) -> HttpResponse {
    HttpResponse::Ok().content_type(ContentType::json()).body(body)
}
