//! The mail card's accounts. Each one is a shortcut: the web UI links to the
//! webmail page (docked in a side panel by the desktop app) or, on an Android
//! phone, to the native app. No counts, so no sign-ins.

use crate::model::{Mail, MailAccount};

/// An Android link that opens an app by its package name, the way the
/// launcher does, and goes to `fallback` in the browser if the app isn't
/// installed.
fn android_app(package: &str, fallback: &str) -> String {
    format!(
        "intent:#Intent;action=android.intent.action.MAIN;\
         category=android.intent.category.LAUNCHER;package={package};\
         S.browser_fallback_url={};end",
        encode(fallback)
    )
}

/// Percent-encode a URL so it can sit inside an intent link.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn links() -> Mail {
    let outlook = "https://outlook.office.com/mail/";
    let gmail = "https://mail.google.com/mail/u/0/#inbox";
    let proton = "https://mail.proton.me/u/0/inbox";
    Mail {
        accounts: vec![
            MailAccount {
                id: "work".into(),
                name: "Work".into(),
                detail: "Office 365".into(),
                color: "#4C8DFF".into(),
                web_url: outlook.into(),
                android_url: Some(android_app("com.microsoft.office.outlook", outlook)),
            },
            MailAccount {
                id: "gmail".into(),
                name: "Gmail".into(),
                detail: "Personal".into(),
                color: "#F0A548".into(),
                web_url: gmail.into(),
                android_url: Some(android_app("com.google.android.gm", gmail)),
            },
            MailAccount {
                id: "proton".into(),
                name: "Proton".into(),
                detail: "Proton Mail".into(),
                color: "#8B7CF6".into(),
                web_url: proton.into(),
                android_url: Some(android_app("ch.protonmail.android", proton)),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_links_name_the_package_and_fall_back() {
        let url = android_app("com.google.android.gm", "https://mail.google.com/mail/u/0/#inbox");
        assert!(url.starts_with("intent:#Intent;"));
        assert!(url.contains(";package=com.google.android.gm;"));
        assert!(url.contains(
            "S.browser_fallback_url=https%3A%2F%2Fmail.google.com%2Fmail%2Fu%2F0%2F%23inbox;"
        ));
        assert!(url.ends_with(";end"));
    }
}
