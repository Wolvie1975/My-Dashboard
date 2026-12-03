//! The mail card's accounts. Each one is a shortcut: the web UI links to the
//! webmail page (docked in a side panel by the desktop app) or, on phones, to
//! the native app. No counts, so no sign-ins.

use crate::model::{Mail, MailAccount};

pub fn links() -> Mail {
    Mail {
        accounts: vec![
            MailAccount {
                id: "work".into(),
                name: "Work".into(),
                detail: "Office 365".into(),
                color: "#4C8DFF".into(),
                web_url: "https://outlook.office.com/mail/".into(),
                app_url: Some("ms-outlook://".into()),
            },
            MailAccount {
                id: "gmail".into(),
                name: "Gmail".into(),
                detail: "Personal".into(),
                color: "#F0A548".into(),
                web_url: "https://mail.google.com/mail/u/0/#inbox".into(),
                app_url: Some("googlegmail://".into()),
            },
            MailAccount {
                id: "proton".into(),
                name: "Proton".into(),
                detail: "Proton Mail".into(),
                color: "#8B7CF6".into(),
                web_url: "https://mail.proton.me/u/0/inbox".into(),
                // Proton has no documented URL scheme. This Android intent link
                // opens the app by package name and falls back to webmail if
                // it isn't installed. Android only: an iPhone can't open it.
                app_url: Some(
                    "intent://#Intent;package=ch.protonmail.android;\
                     S.browser_fallback_url=https%3A%2F%2Fmail.proton.me%2Fu%2F0%2Finbox;end"
                        .into(),
                ),
            },
        ],
    }
}
