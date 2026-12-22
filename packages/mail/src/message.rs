//! What a raw mail says.

use jiff::civil::Date;
use mail_parser::{DateTime, HeaderName, Message as Parsed, MessageParser, MimeHeaders, PartType};
use networthdb_core::ports::mail_reader::Message;
use networthdb_core::ports::statement_reader::NamedFile;

const EXTENSIONS: [&str; 5] = ["pdf", "csv", "xlsx", "xls", "zip"];

/// The headers that decide whether to read the rest.
pub struct Headers {
    pub subject: String,
    pub from: String,
    pub received: Option<Date>,
}

pub fn headers(raw: &[u8]) -> Option<Headers> {
    let mail = MessageParser::default().parse_headers(raw)?;
    Some(Headers {
        subject: subject(&mail),
        from: sender(&mail),
        received: received(&mail),
    })
}

pub fn parse(raw: &[u8]) -> Option<Message> {
    let mail = MessageParser::default().parse(raw)?;
    let mut body: Vec<String> = Vec::new();
    for part in mail.text_bodies().chain(mail.html_bodies()) {
        if let PartType::Text(text) | PartType::Html(text) = &part.body {
            body.push(text.to_string());
        }
    }
    let mut files = Vec::new();
    for part in mail.attachments() {
        let name = part.attachment_name().unwrap_or("attachment");
        body.push(name.to_owned());
        let kind = part.content_type().map(|kind| {
            let subtype = kind.subtype().unwrap_or_default();
            format!("{}/{subtype}", kind.ctype()).to_lowercase()
        });
        if let Some(name) = file_name(name, kind.as_deref(), part.contents()) {
            files.push(NamedFile {
                name,
                content: part.contents().to_vec(),
            });
        }
    }
    Some(Message {
        subject: subject(&mail),
        from: sender(&mail),
        sent: mail.date().and_then(day),
        received: received(&mail),
        body: body.join("\n"),
        files,
    })
}

/// The name with the extension of what the file is, or `None` when it can be no statement.
fn file_name(name: &str, kind: Option<&str>, content: &[u8]) -> Option<String> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let extension = name.rsplit_once('.').map(|(_, last)| last.to_lowercase());
    if extension.is_some_and(|extension| EXTENSIONS.contains(&extension.as_str())) {
        return Some(name.to_owned());
    }
    let extension = match kind.unwrap_or_default() {
        _ if content.starts_with(b"%PDF") => "pdf",
        "application/pdf" => "pdf",
        "text/csv" | "application/csv" => "csv",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-excel" => "xls",
        "application/zip" | "application/x-zip-compressed" => "zip",
        _ => return None,
    };
    Some(format!("{name}.{extension}"))
}

fn subject(mail: &Parsed<'_>) -> String {
    mail.subject().unwrap_or_default().to_owned()
}

fn sender(mail: &Parsed<'_>) -> String {
    let sender = mail.from().and_then(|from| from.first());
    let address = sender.and_then(|sender| sender.address());
    address.unwrap_or_default().to_owned()
}

fn received(mail: &Parsed<'_>) -> Option<Date> {
    let resent = mail.header(HeaderName::ResentDate);
    let resent = resent.and_then(|value| value.as_datetime()).and_then(day);
    mail.date().and_then(day).max(resent)
}

/// The day where it was sent.
fn day(date: &DateTime) -> Option<Date> {
    let year = i16::try_from(date.year).ok()?;
    let month = i8::try_from(date.month).ok()?;
    Date::new(year, month, i8::try_from(date.day).ok()?).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use jiff::civil::date;

    use super::*;

    pub(crate) fn mail(subject: &str, day: &str, text: &str) -> String {
        format!(
            "From: Example Bank <Cards@bank.example>\r\n\
             Subject: {subject}\r\n\
             Date: Tue, {day} 23:30:00 +0530\r\n\
             MIME-Version: 1.0\r\n\
             Content-Type: multipart/mixed; boundary=\"part\"\r\n\r\n\
             --part\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{text}\r\n\
             --part\r\nContent-Type: application/octet-stream; name=\"statement\"\r\n\
             Content-Disposition: attachment; filename=\"statement\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjcK\r\n\
             --part\r\nContent-Type: image/png\r\n\
             Content-Disposition: attachment; filename=\"logo.png\"\r\n\r\nx\r\n--part--\r\n"
        )
    }

    #[test]
    fn reads_a_mail() {
        let raw = mail(
            "=?utf-8?Q?Card_Statement_=E2=82=B9?=",
            "2 Jul 2024",
            "Your card",
        );
        let message = parse(raw.as_bytes()).expect("a mail");
        assert_eq!(message.subject, "Card Statement \u{20b9}");
        assert_eq!(message.from, "Cards@bank.example");
        assert_eq!(message.sent, Some(date(2024, 7, 2)));
        assert!(message.body.contains("Your card") && message.body.contains("logo.png"));
        let file = NamedFile {
            name: "statement.pdf".to_owned(),
            content: b"%PDF-1.7\n".to_vec(),
        };
        assert_eq!(message.files, [file]);
    }

    #[test]
    fn a_resent_mail_arrives_later() {
        let raw = format!(
            "Resent-Date: Mon, 5 Aug 2024 10:00:00 +0000\r\n{}",
            mail("Statement", "2 Jul 2024", "")
        );
        let message = parse(raw.as_bytes()).expect("a mail");
        assert_eq!(message.sent, Some(date(2024, 7, 2)));
        assert_eq!(message.received, Some(date(2024, 8, 5)));
        let headers = headers(raw.as_bytes()).expect("headers");
        assert_eq!(headers.received, message.received);
    }

    #[test]
    fn names_files_by_what_they_are() {
        let name = |name, kind| file_name(name, Some(kind), b"PK");
        assert_eq!(
            name("a/June.CSV", "text/plain").as_deref(),
            Some("June.CSV")
        );
        assert_eq!(name("June", "application/zip").as_deref(), Some("June.zip"));
        assert_eq!(name("June.html", "text/html"), None);
    }
}
