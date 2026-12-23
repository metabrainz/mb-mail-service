use std::borrow::Borrow;
use std::collections::BTreeMap;

use html_escape::encode_text;
use mf1::t_l_string as tl;
use mrml::{mjml::Mjml, text::Text};
use mrmx::WithAttribute;
use mrmx_macros::view;
use serde::Deserialize;
use serde_json::Value;

use crate::{components::*, Locale};

use super::TemplateError;

/// The result of something ListenBrainz did for the user in the background: a Synapse task event.
///
/// All wording lives in `locales/*.json` under `task`, chosen there with `select` on `kind`
/// (`{event_type}_{outcome}`), `reason` and `service_id`. A new event type, reason or importer
/// needs no change here: unknown values fall back to text for the outcome, or the line is left out.
#[derive(Deserialize, Debug, Default)]
#[serde(default)]
struct Task {
    to_name: String,
    event_type: String,
    outcome: String,
    reason: String,
    service_id: String,
    service_name: String,
    counts: BTreeMap<String, u64>,
    url: String,
    /// Already formatted by the caller.
    expires_on: String,
    notification_settings_url: String,
}

pub(crate) fn task(params: Value, l: Locale) -> Result<Mjml, TemplateError> {
    let ctx: Option<Task> = serde_json::from_value(params)?;
    let Task {
        to_name: ref to_name_raw,
        event_type,
        outcome,
        reason,
        service_id,
        service_name: ref service_raw,
        counts,
        url,
        expires_on: ref expires_on_raw,
        notification_settings_url,
    } = ctx.unwrap_or_default();

    let to_name = &encode_text(to_name_raw);
    let service = &encode_text(service_raw);
    let expires_on = &encode_text(expires_on_raw);
    let kind = &format!("{event_type}_{outcome}");
    let outcome = &outcome;
    let reason = &reason;
    let service_id = &service_id;

    let title = tl!(l, task.subject, kind, outcome, service = service_raw);

    let mut lines = vec![
        tl!(l, task.intro, kind, outcome, service, service_id).to_string(),
        tl!(l, task.reason, reason, service).to_string(),
    ];
    for (name, count) in &counts {
        let label = &encode_text(name);
        let count = &count.to_string();
        lines.push(tl!(l, task.count, name, label, count).to_string());
    }
    if !expires_on.is_empty() {
        lines.push(tl!(l, task.expires, kind, service, expires_on).to_string());
    }
    lines.push(tl!(l, task.action, kind, service).to_string());
    lines.retain(|line| !line.trim().is_empty());

    let button = tl!(l, task.button, kind, service).to_string();

    let mut body = view! { <mj-text font-size="14px"></mj-text> };
    body.children
        .push(view! { <p>{ Text::from(tl!(l, greeting_line, name = to_name)).into() }</p> }.into());
    for line in lines {
        body.children
            .push(view! { <p>{ Text::from(line).into() }</p> }.into());
    }

    Ok(view! {
        <mjml>
        <mj-head>
            { head().into() }
            <mj-title>{ title.borrow() }</mj-title>
        </mj-head>
        <mj-body width="660px" padding="0">
            <mj-section padding="20px 0">
            <mj-column padding="0">
                { lb_header().into() }

                { body.into() }

                { if !url.is_empty() {
                    view! {
                        <mj-button
                            href={url}
                            background-color="#353070"
                            border-radius="8px"
                            font-size="14px"
                        >
                            { Text::from(button).into() }
                        </mj-button>
                    }.into()
                } else { view!(<></>).into() }}

                <mj-text>
                    <p><em>{ Text::from(tl!(l, listenbrainz_signoff)).into() }</em></p>
                </mj-text>
                <mj-divider padding="10px 15px" border-color="#F5F5F5" border-width="3px" />
                <mj-text font-size="12px" color="#8D8D8D">
                    <p>{ Text::from(tl!(l, lb_account_email_about)).into() }</p>
                    <p>
                        <a href={notification_settings_url}>{ Text::from(tl!(l, change_notification_settings)).into() }</a>
                    </p>
                    <p>{ Text::from(tl!(l, do_not_reply)).into() }</p>
                </mj-text>
            </mj-column>
          </mj-section>
        </mj-body>
      </mjml>
    })
}
