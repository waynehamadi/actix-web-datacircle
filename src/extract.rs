//! actix-web's side: the extractor that takes the client and the error's response.

use std::future::{Ready, ready};

use actix_web::{
    FromRequest, HttpRequest, HttpResponse, ResponseError,
    dev::Payload,
    http::{
        StatusCode,
        header::{ContentType, RETRY_AFTER},
    },
    web,
};

use crate::{Datacircle, Error};

thread_local! {
    /// The client of a worker whose app was given none. Each actix-web worker runs its own runtime, so each has its own.
    static OWN: Datacircle = Datacircle::new();
}

/// Takes the client the app was given, as `app_data(client)` or `app_data(web::Data::new(client))`, a scope's before
/// the app's. With none, a client of the worker's own calling [`BASE_URL`](crate::BASE_URL), with no timeout.
impl FromRequest for Datacircle {
    type Error = actix_web::Error;
    type Future = Ready<Result<Self, Self::Error>>;

    fn from_request(request: &HttpRequest, _: &mut Payload) -> Self::Future {
        let client = request
            .app_data::<Datacircle>()
            .cloned()
            .or_else(|| {
                request
                    .app_data::<web::Data<Datacircle>>()
                    .map(|data| data.get_ref().clone())
            })
            .unwrap_or_else(|| OWN.with(Datacircle::clone));
        ready(Ok(client))
    }
}

/// Answers in the error's status and the API's words, as 404 `{"error": "no API has the slug nope", "slugs": [...]}`,
/// a 429 with its `Retry-After`.
impl ResponseError for Error {
    fn status_code(&self) -> StatusCode {
        StatusCode::from_u16(self.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY)
    }

    fn error_response(&self) -> HttpResponse {
        let mut response = HttpResponse::build(self.status_code());
        response.content_type(ContentType::json());
        if let Some(wait) = self.retry_after() {
            response.insert_header((RETRY_AFTER, wait.to_owned()));
        }
        response.body(self.to_json())
    }
}
