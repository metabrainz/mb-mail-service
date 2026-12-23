use axum::{
    extract::{Path, Query},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use mrml::prelude::parser::noop_loader::NoopIncludeLoader;
use serde::Deserialize;
use serde_json::Value;
use std::borrow::Cow;
use utoipa::IntoParams;

use crate::{
    locale_from_optional_code,
    templates::{self, TemplateError},
};

#[derive(Debug, thiserror::Error)]
pub(crate) enum EngineError {
    #[error("Unsupported or invalid language: {0}")]
    BadLanguageCode(Cow<'static, str>),
    #[error("Failed to render template: {0}")]
    Template(#[from] TemplateError),
    #[error("Failed to render MJML: {0}")]
    Render(#[from] mrml::prelude::render::Error),
    #[error("Error rendering template: {0}")]
    Parse(#[from] mrml::prelude::parser::Error),
    #[error("Failed to parse MJML: {0}")]
    TemplateNotFound(String),
    #[error("Failed to convert HTML to text: {0}")]
    FailedTextConversion(#[from] html2text::Error),
}

impl IntoResponse for EngineError {
    fn into_response(self) -> axum::response::Response {
        tracing::error!("{self}: {self:?}");
        match self {
            EngineError::TemplateNotFound(_) => (StatusCode::NOT_FOUND, format!("{self}")),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, format!("{self}")),
        }
        .into_response()
    }
}

/// Todo search query
#[derive(Deserialize, IntoParams)]
pub(crate) struct RenderQuery {
    /// Language to render the template with
    lang: Option<String>,
}

pub async fn render_template(
    template_id: String,
    params: Value,
    lang: crate::Locale,
) -> Result<(String, Option<String>), EngineError> {
    let template =
        templates::get(&template_id).ok_or(EngineError::TemplateNotFound(template_id))?;
    let root = template(params, lang)?;
    let opts = mrml::prelude::render::RenderOptions::default();
    let content = root.render(&opts)?;
    Ok((content, root.get_title()))
}

pub async fn render_mjml(mjml_text: String) -> Result<(String, Option<String>), EngineError> {
    let opts = mrml::prelude::render::RenderOptions::default();

    let resolver = Box::<NoopIncludeLoader>::default();
    let parser_options = mrml::prelude::parser::ParserOptions {
        include_loader: resolver,
    };
    let root = mrml::parse_with_options(mjml_text, &parser_options)?;
    let content = root.render(&opts)?;
    Ok((content, root.get_title()))
}

#[utoipa::path(
    get,
    path = "/templates/{template_id}/html",
    responses(
        (status = 200, description = "Template rendered successfully"),
        (status = NOT_FOUND, description = "Template was not found")
    ),
    params(
        ("template_id" = String, Path, description = "Template to render"),
        RenderQuery
    )
)]
pub async fn render_html_route_get(
    Path(template_id): Path<String>,
    Query(RenderQuery { lang }): Query<RenderQuery>,
) -> Result<Response, EngineError> {
    let lang = locale_from_optional_code(lang)?;

    let (content, _title) = render_template(template_id, Value::Null, lang).await?;

    Ok(([(header::CONTENT_TYPE, "text/html")], content).into_response())
}

#[utoipa::path(
    post,
    path = "/templates/{template_id}/html",
    responses(
        (status = 200, description = "Template rendered successfully"),
        (status = NOT_FOUND, description = "Template was not found")
    ),
    params(
        ("template_id" = String, Path, description = "Template to render"),
        RenderQuery
    ),
    request_body = Value
)]
pub async fn render_html_route_post(
    Path(template_id): Path<String>,
    Query(RenderQuery { lang }): Query<RenderQuery>,
    Json(body): Json<Value>,
) -> Result<Response, EngineError> {
    let lang = locale_from_optional_code(lang)?;
    let (content, _title) = render_template(template_id, body, lang).await?;

    Ok(([(header::CONTENT_TYPE, "text/html")], content).into_response())
}

pub async fn render_text(html: &str) -> Result<String, EngineError> {
    let config = html2text::config::plain()
        .no_table_borders()
        .allow_width_overflow()
        .no_link_wrapping()
        .link_footnotes(true)
        .raw_mode(true)
        .add_agent_css(
            "
.text-no-wrap {
white-space: pre !important;
}",
        )
        .unwrap();
    let dom = config.parse_html(html.as_bytes())?;
    let tree = config.dom_to_render_tree(&dom)?;
    let text = config.render_to_string(tree, 76)?;

    Ok(text)
}

#[utoipa::path(
    get,
    path = "/templates/{template_id}/text",
    responses(
        (status = 200, description = "Template rendered successfully"),
        (status = NOT_FOUND, description = "Template was not found")
    ),
    params(
        ("template_id" = String, Path, description = "Template to render"),
        RenderQuery
    )
)]
pub async fn render_text_route_get(
    Path(template_id): Path<String>,
    Query(RenderQuery { lang }): Query<RenderQuery>,
) -> Result<Response, EngineError> {
    let lang = locale_from_optional_code(lang)?;
    let (html, _title) = render_template(template_id, Value::Null, lang).await?;
    let content = render_text(&html).await?;

    Ok((
        [(header::CONTENT_TYPE, "text/plain; charset=UTF-8")],
        content,
    )
        .into_response())
}

#[utoipa::path(
    post,
    path = "/templates/{template_id}/text",
    responses(
        (status = 200, description = "Template rendered successfully"),
        (status = NOT_FOUND, description = "Template was not found")
    ),
    params(
        ("template_id" = String, Path, description = "Template to render"),
        RenderQuery
    ),
    request_body = Value
)]
pub async fn render_text_route_post(
    Path(template_id): Path<String>,
    Query(RenderQuery { lang }): Query<RenderQuery>,
    Json(body): Json<Value>,
) -> Result<Response, EngineError> {
    let lang = locale_from_optional_code(lang)?;
    let (html, _title) = render_template(template_id, body, lang).await?;
    let content = render_text(&html).await?;

    Ok((
        [(header::CONTENT_TYPE, "text/plain; charset=UTF-8")],
        content,
    )
        .into_response())
}

#[cfg(test)]
mod test {
    use expect_test::expect_file;
    use serde_json::{json, Value};

    use crate::Locale;

    #[tokio::test]
    async fn basic_template_html() {
        let (res, _) = super::render_template("basic".to_string(), Value::Null, Locale::default())
            .await
            .unwrap();
        let expected = expect_file!["../fixtures/basic.html"];
        expected.assert_eq(&res);
    }

    #[tokio::test]
    async fn subscription_template_html() {
        let (res, _) = super::render_template(
            "subscription".to_string(),
            json!({
                "to_name": "Jade",
                "subscription_settings_url": "https://example.com/prefs",
                "edit_subscriptions_url": "https://example.com/subscribed",
                "edits": {
                  "artist": [
                    {
                      "entity_name": "Nathan",
                      "entity_comment": "English EDM artist",
                      "entity_url": "https://musicbrainz.org/artist/8d8d8a80-f74f-4f21-a44c-518cd6944ed2/edits",
                      "open_size": 0,
                      "applied_size": 1
                    },
                    {
                      "entity_name": "Example Artist",
                      "entity_url": "https://musicbrainz.org/artist/8d8d8a80-f74f-4f21-a44c-518cd6944ed2/edits",
                      "open_size": 0,
                      "applied_size": 1
                    }
                  ]
                }
              }),
            Locale::default(),
        )
        .await
        .unwrap();
        let expected = expect_file!["../fixtures/subscription.html"];
        expected.assert_eq(&res);
    }

    #[tokio::test]
    async fn basic_template_text() {
        let (html, _) = super::render_template("basic".to_string(), Value::Null, Locale::default())
            .await
            .unwrap();
        let res: String = super::render_text(&html).await.unwrap();
        let expected = expect_file!["../fixtures/basic.txt"];
        expected.assert_eq(&res);
    }

    #[tokio::test]
    async fn subscription_template_text() {
        let (html, _) = super::render_template(
            "subscription".to_string(),
            json!({
                "to_name": "Jade",
                "subscription_settings_url": "https://example.com/prefs",
                "edit_subscriptions_url": "https://example.com/subscribed",
                "edits": {
                  "artist": [
                    {
                      "entity_name": "Nathan",
                      "entity_comment": "English EDM artist",
                      "entity_url": "https://musicbrainz.org/artist/8d8d8a80-f74f-4f21-a44c-518cd6944ed2/edits",
                      "open_size": 0,
                      "applied_size": 1
                    },
                    {
                      "entity_name": "Example Artist",
                      "entity_url": "https://musicbrainz.org/artist/8d8d8a80-f74f-4f21-a44c-518cd6944ed2/edits",
                      "open_size": 0,
                      "applied_size": 1
                    }
                  ]
                }
              }),
            Locale::default(),
        )
        .await
        .unwrap();
        let res = super::render_text(&html).await.unwrap();
        let expected = expect_file!["../fixtures/subscription.txt"];
        expected.assert_eq(&res);
    }

    async fn assert_rendered(
        template_id: &str,
        params: Value,
        fixture: expect_test::ExpectFile,
        text_fixture: expect_test::ExpectFile,
    ) {
        let (html, _) = super::render_template(template_id.to_string(), params, Locale::default())
            .await
            .unwrap();
        fixture.assert_eq(&html);
        text_fixture.assert_eq(&super::render_text(&html).await.unwrap());
    }

    #[tokio::test]
    async fn account_status_paused() {
        assert_rendered(
            "account-status",
            json!({
                "to_name": "ansh",
                "outcome": "paused",
                "url": "https://metabrainz.org/contact",
                "notification_settings_url": "https://listenbrainz.org/settings/notifications/"
            }),
            expect_file!["../fixtures/account_status_paused.html"],
            expect_file!["../fixtures/account_status_paused.txt"],
        )
        .await;
    }

    #[tokio::test]
    async fn account_status_unpaused() {
        assert_rendered(
            "account-status",
            json!({
                "to_name": "ansh",
                "outcome": "unpaused",
                "notification_settings_url": "https://listenbrainz.org/settings/notifications/"
            }),
            expect_file!["../fixtures/account_status_unpaused.html"],
            expect_file!["../fixtures/account_status_unpaused.txt"],
        )
        .await;
    }

    #[tokio::test]
    async fn account_status_unknown_outcome() {
        assert_rendered(
            "account-status",
            json!({
                "to_name": "ansh",
                "outcome": "suspended",
                "notification_settings_url": "https://listenbrainz.org/settings/notifications/"
            }),
            expect_file!["../fixtures/account_status_unknown.html"],
            expect_file!["../fixtures/account_status_unknown.txt"],
        )
        .await;
    }

    #[tokio::test]
    async fn task_data_export_completed() {
        assert_rendered(
            "task",
            json!({"to_name": "ansh", "event_type": "data_export", "outcome": "completed", "url": "https://listenbrainz.org/settings/export/", "expires_on": "24 December 2026", "notification_settings_url": "https://listenbrainz.org/settings/notifications/"}),
            expect_file!["../fixtures/task_data_export_completed.html"],
            expect_file!["../fixtures/task_data_export_completed.txt"],
        )
        .await;
    }

    #[tokio::test]
    async fn task_sync_token_revoked() {
        assert_rendered(
            "task",
            json!({"to_name": "ansh", "event_type": "listens_sync", "outcome": "action_needed", "reason": "token_revoked", "service_id": "spotify", "service_name": "Spotify", "url": "https://listenbrainz.org/settings/music-services/details/", "notification_settings_url": "https://listenbrainz.org/settings/notifications/"}),
            expect_file!["../fixtures/task_sync_token_revoked.html"],
            expect_file!["../fixtures/task_sync_token_revoked.txt"],
        )
        .await;
    }

    #[tokio::test]
    async fn task_sync_token_expiring() {
        assert_rendered(
            "task",
            json!({"to_name": "ansh", "event_type": "listens_sync", "outcome": "warning", "reason": "token_expiring", "service_id": "spotify", "service_name": "Spotify", "expires_on": "15 January 2027", "url": "https://listenbrainz.org/settings/music-services/details/", "notification_settings_url": "https://listenbrainz.org/settings/notifications/"}),
            expect_file!["../fixtures/task_sync_token_expiring.html"],
            expect_file!["../fixtures/task_sync_token_expiring.txt"],
        )
        .await;
    }

    #[tokio::test]
    async fn task_sync_new_importer_unknown_reason() {
        assert_rendered(
            "task",
            json!({"to_name": "ansh", "event_type": "listens_sync", "outcome": "failed", "reason": "some_new_code", "service_id": "deezer", "service_name": "Deezer", "url": "https://listenbrainz.org/settings/music-services/details/", "notification_settings_url": "https://listenbrainz.org/settings/notifications/"}),
            expect_file!["../fixtures/task_sync_new_importer_unknown_reason.html"],
            expect_file!["../fixtures/task_sync_new_importer_unknown_reason.txt"],
        )
        .await;
    }

    #[tokio::test]
    async fn task_new_event_type_with_counts() {
        assert_rendered(
            "task",
            json!({"to_name": "ansh", "event_type": "listens_import", "outcome": "completed", "service_id": "maloja", "service_name": "Maloja", "counts": {"imported": 1200, "skipped": 3}, "url": "https://listenbrainz.org/settings/import/", "notification_settings_url": "https://listenbrainz.org/settings/notifications/"}),
            expect_file!["../fixtures/task_new_event_type_with_counts.html"],
            expect_file!["../fixtures/task_new_event_type_with_counts.txt"],
        )
        .await;
    }
}
