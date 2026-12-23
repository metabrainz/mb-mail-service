use std::borrow::Borrow;

use html_escape::encode_text;
use mf1::t_l_string as tl;
use mrml::{mjml::Mjml, text::Text};
use mrmx::WithAttribute;
use mrmx_macros::view;
use serde::Deserialize;
use serde_json::Value;

use crate::{components::*, Locale};

use super::TemplateError;

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
struct AccountStatus {
    to_name: String,
    /// "paused" or "unpaused"; unknown ones get neutral text
    outcome: String,
    url: String,
    notification_settings_url: String,
}

pub(crate) fn account_status(params: Value, l: Locale) -> Result<Mjml, TemplateError> {
    let ctx: Option<AccountStatus> = serde_json::from_value(params)?;
    let AccountStatus {
        to_name: ref to_name_raw,
        outcome,
        url,
        notification_settings_url,
    } = ctx.unwrap_or_default();

    let to_name = &encode_text(to_name_raw);
    let outcome = &outcome;

    let title = tl!(l, account_status.subject, outcome, name = to_name_raw);

    // Wording is chosen in locales/*.json with `select` on outcome, so a new outcome needs only strings.
    let mut body = view! { <mj-text font-size="14px"></mj-text> };
    body.children
        .push(view! { <p>{ Text::from(tl!(l, greeting_line, name = to_name)).into() }</p> }.into());
    let lines = [
        tl!(l, account_status.info, outcome, name = to_name).to_string(),
        tl!(l, account_status.cause, outcome).to_string(),
        tl!(l, account_status.contact, outcome).to_string(),
    ];
    for line in lines.into_iter().filter(|line| !line.trim().is_empty()) {
        body.children
            .push(view! { <p>{ Text::from(line).into() }</p> }.into());
    }

    let button = tl!(l, account_status.button, outcome).to_string();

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
