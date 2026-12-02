//! The routes and the extractor in actix-web apps, called by actix-web's test service and served on 127.0.0.1, on the
//! stand-in API.

#[macro_use]
mod common;

use std::time::Duration;

use actix_web::{App, test, web};
use actix_web_datacircle::Datacircle;
use common::{Local, StandIn, Visit, check_app, mine};

/// A client of the stand-in with a 2 s timeout: the stand-in's slow answer takes 5.
fn client(stand_in: &StandIn) -> Datacircle {
    Datacircle::builder()
        .base_url(stand_in.base.clone())
        .timeout(Duration::from_secs(2))
        .build()
}

#[actix_web::test]
async fn test_service() {
    let stand_in = StandIn::start().await;
    let app = App::new()
        .app_data(client(&stand_in))
        .service(mine)
        .service(actix_web_datacircle::scope("/datacircle"));
    check_app(&Local(test::init_service(app).await), &stand_in, BODY_OF_HEAD).await;
}

/// actix-web's test service leaves a HEAD's body to the server, which sends none.
const BODY_OF_HEAD: &str = common::APIS;

#[actix_web::test]
async fn served() {
    let stand_in = StandIn::start().await;
    let datacircle = client(&stand_in);
    let app = served!(move || {
        App::new()
            .app_data(datacircle.clone())
            .service(mine)
            .service(actix_web_datacircle::scope("/datacircle"))
    });
    check_app(&app, &stand_in, "").await;
    app.handle.stop(true).await;
}

/// A handler of the app's own that takes the client as `web::Data<Datacircle>`.
async fn data(datacircle: web::Data<Datacircle>) -> Result<String, actix_web_datacircle::Error> {
    Ok(datacircle.list_apis().await?.len().to_string())
}

/// A client given as `web::Data` is the one the routes and the extractor take, and `web::Data<Datacircle>` too.
#[actix_web::test]
async fn web_data() {
    let stand_in = StandIn::start().await;
    let app = App::new()
        .app_data(web::Data::new(client(&stand_in)))
        .service(mine)
        .service(actix_web_datacircle::scope("/datacircle"))
        .route("/data", web::get().to(data));
    let app = Local(test::init_service(app).await);
    check_app(&app, &stand_in, BODY_OF_HEAD).await;
    assert_eq!(app.visit("GET", "/data").await.body, "2");
}

/// A scope's own client comes before the app's.
#[actix_web::test]
async fn a_client_of_the_scope() {
    let stand_in = StandIn::start().await;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let gone = format!("http://{}/v1", listener.local_addr().unwrap());
    drop(listener);
    let app = App::new()
        .app_data(Datacircle::builder().base_url(gone.parse().unwrap()).build())
        .service(mine)
        .service(actix_web_datacircle::scope("/datacircle").app_data(client(&stand_in)));
    let app = Local(test::init_service(app).await);
    let answer = app.visit("GET", "/datacircle/apis/email-finder/best?limit=3").await;
    assert_eq!((answer.status, answer.body.as_str()), (200, common::BEST));
    assert_eq!(stand_in.last(), "/v1/apis/email-finder/best?limit=3");
    let answer = app.visit("GET", "/mine/email-finder").await;
    assert_eq!(answer.status, 502, "{}", answer.body);
    assert_eq!(stand_in.count("/v1/apis/email-finder/best"), 1);
}

/// The routes in a scope of the app's own.
#[actix_web::test]
async fn configure() {
    let stand_in = StandIn::start().await;
    let app = App::new().app_data(client(&stand_in)).service(
        web::scope("/gtm")
            .configure(actix_web_datacircle::configure)
            .route("/hello", web::get().to(|| async { "hello" })),
    );
    let app = Local(test::init_service(app).await);
    let answer = app.visit("GET", "/gtm/providers/bright-data?plans=none").await;
    assert_eq!((answer.status, answer.body.as_str()), (200, common::PROVIDER));
    assert_eq!(stand_in.last(), "/v1/providers/bright-data?plans=none");
    assert_eq!(app.visit("GET", "/gtm/hello").await.body, "hello");
    assert_eq!(app.visit("GET", "/datacircle/apis").await.status, 404);
}

/// With no client given, the extractor's own calls the API's address, with no timeout.
#[actix_web::test]
async fn no_client() {
    let app = App::new().route(
        "/which",
        web::get().to(|datacircle: Datacircle| async move { format!("{datacircle:?}") }),
    );
    let answer = Local(test::init_service(app).await).visit("GET", "/which").await;
    for part in [r#"Domain("api.datacircle.dev")"#, r#"path: "/v1""#, "timeout: None"] {
        assert!(answer.body.contains(part), "{}", answer.body);
    }
}
