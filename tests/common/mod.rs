//! A stand-in for Datacircle's API on 127.0.0.1: its answers, packed when gzip is asked, and each call it got. And the
//! apps to visit: as actix-web's test service calls them, and served on 127.0.0.1.

#![allow(dead_code)]

use std::{
    io::Write,
    sync::{Arc, Mutex},
    time::Duration,
};

use actix_web::{
    body::BoxBody,
    dev::{Service, ServiceResponse},
    test::TestRequest,
    web,
};
use actix_web_datacircle::{Datacircle, Url};
use axum::{
    Router,
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use flate2::{Compression, write::GzEncoder};

pub const APIS: &str = r#"[{"api": "Employee email", "slug": "email-finder", "plans": 5483, "providers": 120, "sheetPage": "https://datacircle.dev/email-finder-api-pricing", "bestPage": "https://datacircle.dev/best-email-finder-api", "best": {"provider": "GetProspect", "plan": "Growth 50k", "score": 84.1, "perThousand": 0.98}}, {"api": "Kick clip", "slug": "kick-clip", "plans": 3, "providers": 2, "sheetPage": "https://datacircle.dev/kick-clip-api-pricing", "bestPage": null, "best": null}]"#;

pub const BEST: &str = r#"{"api": "Employee email", "slug": "email-finder", "sheetPage": "https://datacircle.dev/email-finder-api-pricing", "bestPage": "https://datacircle.dev/best-email-finder-api", "total": 5483, "plans": [{"provider": "GetProspect", "api": "Employee email", "plan": "Growth 50k", "rank": 1, "score": 84.1, "perThousand": 0.98, "notFoundPerThousand": 0, "billing": "monthly", "pay": 49, "currency": "USD", "website": "https://getprospect.com", "pricingPage": "https://getprospect.com/pricing", "page": "https://datacircle.dev/getprospect-growth-50k-email-finder-api", "limits": "10 calls a second", "aggregators": []}, {"provider": "WizLeads", "api": "Employee email", "plan": "Pro", "rank": 2, "score": 80, "perThousand": null, "notFoundPerThousand": null, "billing": "contact", "pay": null, "currency": "USD", "website": "https://wizleads.io", "pricingPage": "https://wizleads.io/pricing", "page": "https://datacircle.dev/wizleads-pro-email-finder-api"}]}"#;

pub const PLANS: &str = r#"{"total": 159522, "offset": 2, "plans": [{"provider": "Bright Data", "api": "Employee profile", "plan": "Pay as you go", "rank": null, "score": null, "perThousand": 1.5, "notFoundPerThousand": 0, "billing": "free", "pay": 0, "currency": "USD", "website": "https://brightdata.com", "pricingPage": "https://brightdata.com/pricing", "page": "https://datacircle.dev/bright-data-pay-as-you-go-linkedin-profile-api"}]}"#;

pub const PROVIDER: &str = r#"{"provider": "Bright Data", "slug": "bright-data", "website": "https://brightdata.com", "apis": [{"api": "Employee profile", "slug": "linkedin-profile", "rank": 88, "sheetPage": "https://datacircle.dev/linkedin-profile-api-pricing", "bestPage": "https://datacircle.dev/best-linkedin-profile-api", "planCount": 4}, {"api": "Kick clip", "slug": "kick-clip", "rank": null, "sheetPage": "https://datacircle.dev/kick-clip-api-pricing", "bestPage": null, "planCount": 1}]}"#;

pub const NOPE: &str = r#"{"error": "no API has the slug nope", "slugs": ["email-finder", "kick-clip"]}"#;

pub const LIMIT: &str = r#"{"error": "limit must be 1 or more and 50 or less"}"#;

/// A call the stand-in got.
#[derive(Clone, Debug)]
pub struct Seen {
    /// Its path and query, as sent.
    pub target: String,
    pub accept_encoding: Option<String>,
    pub user_agent: Option<String>,
    /// Whether its answer went packed.
    pub gzipped: bool,
}

#[derive(Clone)]
pub struct StandIn {
    /// Its address, as `http://127.0.0.1:<port>/v1`.
    pub base: Url,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl StandIn {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let stand_in = Self {
            base: format!("http://{address}/v1").parse().unwrap(),
            seen: Arc::default(),
        };
        let app = Router::new().fallback(answer).with_state(stand_in.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        stand_in
    }

    /// A client of the stand-in.
    pub fn client(&self) -> Datacircle {
        Datacircle::builder().base_url(self.base.clone()).build()
    }

    /// The calls it got.
    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    /// The path and query of the last call it got.
    pub fn last(&self) -> String {
        self.seen().last().map(|seen| seen.target.clone()).unwrap_or_default()
    }

    /// How many calls it got for this path.
    pub fn count(&self, path: &str) -> usize {
        self.seen()
            .iter()
            .filter(|seen| seen.target.split('?').next() == Some(path))
            .count()
    }
}

async fn answer(State(stand_in): State<StandIn>, request: Request) -> Response {
    let target = request
        .uri()
        .path_and_query()
        .map(|target| target.to_string())
        .unwrap_or_default();
    let headers = request.headers().clone();
    let path = request.uri().path().to_owned();
    let query = request.uri().query().unwrap_or_default().to_owned();
    let earlier = stand_in.count(&path);
    let gzip = header_of(&headers, header::ACCEPT_ENCODING).is_some_and(|accepted| accepted.contains("gzip"));
    let (status, body, retry_after): (StatusCode, &str, Option<&str>) = match path.as_str() {
        "/v1/apis" => (StatusCode::OK, APIS, None),
        "/v1/apis/email-finder/best" => (StatusCode::OK, BEST, None),
        "/v1/apis/nope/best" => (StatusCode::NOT_FOUND, NOPE, None),
        "/v1/plans" if query.contains("limit=99") => (StatusCode::BAD_REQUEST, LIMIT, None),
        "/v1/plans" => (StatusCode::OK, PLANS, None),
        "/v1/providers/bright-data" => (StatusCode::OK, PROVIDER, None),
        "/v1/providers/busy" if earlier == 0 => (StatusCode::TOO_MANY_REQUESTS, r#"{"error": "slow down"}"#, Some("1")),
        "/v1/providers/busy" => (StatusCode::OK, PROVIDER, None),
        "/v1/providers/full" => (StatusCode::TOO_MANY_REQUESTS, r#"{"error": "slow down"}"#, Some("1")),
        "/v1/providers/broken" => (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error", None),
        "/v1/providers/garbage" => (StatusCode::OK, "<html>a proxy's page</html>", None),
        "/v1/providers/slow" => {
            tokio::time::sleep(Duration::from_secs(5)).await;
            (StatusCode::OK, PROVIDER, None)
        }
        _ => (StatusCode::NOT_FOUND, r#"{"error": "no such endpoint"}"#, None),
    };
    stand_in.seen.lock().unwrap().push(Seen {
        target,
        accept_encoding: header_of(&headers, header::ACCEPT_ENCODING),
        user_agent: header_of(&headers, header::USER_AGENT),
        gzipped: gzip,
    });
    let mut response = if gzip {
        let mut packer = GzEncoder::new(Vec::new(), Compression::default());
        packer.write_all(body.as_bytes()).unwrap();
        (
            status,
            [(header::CONTENT_ENCODING, "gzip")],
            Body::from(packer.finish().unwrap()),
        )
            .into_response()
    } else {
        (status, Body::from(body)).into_response()
    };
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    if let Some(wait) = retry_after {
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, wait.parse().unwrap());
    }
    response
}

fn header_of(headers: &HeaderMap, name: header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

/// What an app answered.
pub struct Answer {
    pub status: u16,
    pub content_type: Option<String>,
    pub retry_after: Option<String>,
    pub body: String,
}

/// An app to visit, as a visitor's GET or HEAD of its path.
pub trait Visit {
    #[allow(async_fn_in_trait)]
    async fn visit(&self, method: &str, path: &str) -> Answer;
}

/// An app as actix-web's test service calls it, from `actix_web::test::init_service`.
pub struct Local<S>(pub S);

impl<S> Visit for Local<S>
where
    S: Service<actix_http::Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
{
    async fn visit(&self, method: &str, path: &str) -> Answer {
        let request = TestRequest::default()
            .method(method.parse().unwrap())
            .uri(path)
            .to_request();
        let response = match self.0.call(request).await {
            Ok(response) => response.into_parts().1,
            Err(error) => error.error_response(),
        };
        let header = |name: header::HeaderName| {
            response
                .headers()
                .get(name.as_str())
                .map(|value| value.to_str().unwrap().to_owned())
        };
        let (status, content_type, retry_after) = (
            response.status().as_u16(),
            header(header::CONTENT_TYPE),
            header(header::RETRY_AFTER),
        );
        let body = actix_web::body::to_bytes(response.into_body()).await.unwrap();
        Answer {
            status,
            content_type,
            retry_after,
            body: String::from_utf8(body.to_vec()).unwrap(),
        }
    }
}

/// An app served on a free port of 127.0.0.1 by actix-web's HTTP server.
pub struct Served {
    pub address: String,
    pub handle: actix_web::dev::ServerHandle,
}

/// Serves the app of this factory, as `HttpServer::new` takes it, on a free port of 127.0.0.1, with two workers.
#[allow(unused_macros)]
macro_rules! served {
    ($factory:expr) => {{
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let server = actix_web::HttpServer::new($factory)
            .workers(2)
            .disable_signals()
            .listen(listener)
            .unwrap()
            .run();
        let handle = server.handle();
        actix_web::rt::spawn(server);
        $crate::common::Served { address, handle }
    }};
}

impl Visit for Served {
    async fn visit(&self, method: &str, path: &str) -> Answer {
        let url = format!("{}{path}", self.address);
        let response = reqwest::Client::new()
            .request(method.parse().unwrap(), &url)
            .send()
            .await
            .unwrap_or_else(|error| panic!("{url}: {error}"));
        let status = response.status().as_u16();
        let get = |name: header::HeaderName| response.headers().get(name).map(|v| v.to_str().unwrap().to_owned());
        let content_type = get(header::CONTENT_TYPE);
        let retry_after = get(header::RETRY_AFTER);
        let body = response.text().await.unwrap();
        Answer {
            status,
            content_type,
            retry_after,
            body,
        }
    }
}

/// A handler of the app's own that takes the client as an extractor: the two best plans of the API, one a line.
#[actix_web::get("/mine/{slug}")]
pub async fn mine(datacircle: Datacircle, slug: web::Path<String>) -> Result<String, actix_web_datacircle::Error> {
    let best = datacircle.best_plans(&slug, Some(2)).await?;
    Ok(best
        .plans
        .iter()
        .map(|plan| format!("{}. {} {}", plan.rank.unwrap_or_default(), plan.provider, plan.plan))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// The app's answers for each route, in a scope at `/datacircle`, and of [`mine`] at `/`. `head_body` is what a HEAD
/// answers with: none from a server, the GET's own from actix-web's test service, which leaves that to the server.
pub async fn check_app(app: &impl Visit, stand_in: &StandIn, head_body: &str) {
    let json = Some("application/json".to_owned());

    let answer = app.visit("GET", "/datacircle/apis").await;
    assert_eq!(
        (answer.status, answer.content_type.clone(), answer.body.as_str()),
        (200, json.clone(), APIS)
    );
    assert_eq!(stand_in.last(), "/v1/apis");

    let answer = app
        .visit("GET", "/datacircle/apis/email-finder/best?limit=3&limit=7&key=x")
        .await;
    assert_eq!((answer.status, answer.body.as_str()), (200, BEST));
    assert_eq!(stand_in.last(), "/v1/apis/email-finder/best?limit=3");

    let answer = app
        .visit(
            "GET",
            "/datacircle/plans?api=email-finder&query=&sort=price&limit=5&offset=2&x=1",
        )
        .await;
    assert_eq!((answer.status, answer.body.as_str()), (200, PLANS));
    assert_eq!(
        stand_in.last(),
        "/v1/plans?api=email-finder&sort=price&limit=5&offset=2"
    );

    let answer = app
        .visit("GET", "/datacircle/plans?query=bright%20data&api=Employee+profile")
        .await;
    assert_eq!(answer.status, 200);
    assert_eq!(stand_in.last(), "/v1/plans?api=Employee+profile&query=bright+data");

    let answer = app.visit("GET", "/datacircle/providers/bright-data?plans=best").await;
    assert_eq!((answer.status, answer.body.as_str()), (200, PROVIDER));
    assert_eq!(stand_in.last(), "/v1/providers/bright-data?plans=best");

    let answer = app.visit("HEAD", "/datacircle/apis").await;
    assert_eq!(
        (answer.status, answer.content_type.clone(), answer.body.as_str()),
        (200, json.clone(), head_body)
    );
    let answer = app.visit("POST", "/datacircle/apis").await;
    assert_eq!(answer.status, 405);

    // The API's refusals, in its status and words.
    let answer = app.visit("GET", "/datacircle/apis/nope/best").await;
    assert_eq!(
        (answer.status, answer.content_type.clone(), answer.body.as_str()),
        (404, json.clone(), NOPE)
    );
    let answer = app.visit("GET", "/datacircle/plans?limit=99").await;
    assert_eq!((answer.status, answer.body.as_str()), (400, LIMIT));
    let answer = app.visit("GET", "/datacircle/providers/full").await;
    assert_eq!((answer.status, answer.retry_after.as_deref()), (429, Some("1")));
    assert_eq!(stand_in.count("/v1/providers/full"), 2, "a 429 is waited for once");

    // A slug is one segment of the API's path, whatever it holds.
    app.visit("GET", "/datacircle/apis/a%2Fb%20c/best").await;
    assert_eq!(stand_in.last(), "/v1/apis/a%2Fb%20c/best");

    // The API down, or past the client's timeout.
    let answer = app.visit("GET", "/datacircle/providers/broken").await;
    assert_eq!(answer.status, 502);
    assert_eq!(
        answer.body,
        r#"{"error":"datacircle: the API answered 500 Internal Server Error"}"#
    );
    let answer = app.visit("GET", "/datacircle/providers/garbage").await;
    assert_eq!(answer.status, 502);
    let answer = app.visit("GET", "/datacircle/providers/slow").await;
    assert_eq!((answer.status, answer.content_type), (504, json));

    // The client taken as an extractor, its typed answers, its errors as responses.
    let answer = app.visit("GET", "/mine/email-finder").await;
    assert_eq!(
        (answer.status, answer.body.as_str()),
        (200, "1. GetProspect Growth 50k\n2. WizLeads Pro")
    );
    assert_eq!(stand_in.last(), "/v1/apis/email-finder/best?limit=2");
    let answer = app.visit("GET", "/mine/nope").await;
    assert_eq!((answer.status, answer.body.as_str()), (404, NOPE));

    for seen in stand_in.seen() {
        assert!(seen.gzipped, "{seen:?} asked no gzip");
        assert_eq!(
            seen.user_agent.as_deref(),
            Some(concat!("actix-web-datacircle/", env!("CARGO_PKG_VERSION")))
        );
    }
}
