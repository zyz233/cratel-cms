use lettre::{
    Message, SmtpTransport, Transport,
    message::{Mailbox, header::ContentType},
    transport::smtp::authentication::Credentials,
};
use serde_json::Value;

use crate::api::AppState;

fn text(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("")
        .to_string()
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// 新留言通知：优先使用后台「邮件服务设置」的 SMTP，未配置则跳过（不影响留言保存）。
pub async fn maybe_send(state: AppState, data: Value) {
    let site = match state.repo.get_global("site-settings").await {
        Ok(Some(doc)) => doc.data,
        _ => return,
    };
    let to = text(site.get("contactNotifyEmail"));
    if to.is_empty() {
        eprintln!("[notify] 未配置留言通知邮箱，跳过邮件");
        return;
    }

    let mail = match state.repo.get_global("email-settings").await {
        Ok(Some(doc)) => doc.data,
        _ => return,
    };
    let host = text(mail.get("host"));
    if host.is_empty() {
        eprintln!("[notify] 未配置 SMTP 服务器，跳过邮件");
        return;
    }
    let port = mail
        .get("port")
        .and_then(Value::as_u64)
        .unwrap_or(465)
        .min(u16::MAX as u64) as u16;
    let user = text(mail.get("user"));
    let pass = text(mail.get("pass"));
    let from_email = {
        let value = text(mail.get("from"));
        if value.is_empty() {
            user.clone()
        } else {
            value
        }
    };
    let from_name = {
        let value = text(mail.get("fromName"));
        if value.is_empty() {
            std::env::var("CMS_SITE_NAME").unwrap_or_else(|_| "站点通知".to_string())
        } else {
            value
        }
    };

    // 邮件主题来自公开留言，必须剥离 CRLF 防止邮件头注入
    let clean_subject_part = |value: &str| -> String {
        value
            .chars()
            .filter(|c| *c != '\r' && *c != '\n')
            .take(80)
            .collect()
    };
    let subject = format!(
        "【官网留言】{} - {}",
        clean_subject_part(&text(data.get("type"))),
        clean_subject_part(&text(data.get("name")))
    );
    let html = format!(
        "<div style=\"font-family:system-ui,sans-serif;max-width:560px;margin:0 auto;padding:24px;border:1px solid #e3e6e6;border-radius:12px\">\
<h2 style=\"color:#09372f;margin:0 0 16px\">新的在线留言</h2>\
<table style=\"width:100%;font-size:14px;line-height:2\">\
<tr><td style=\"color:#888;width:80px\">姓名</td><td>{}</td></tr>\
<tr><td style=\"color:#888\">手机号</td><td>{}</td></tr>\
<tr><td style=\"color:#888\">邮箱</td><td>{}</td></tr>\
<tr><td style=\"color:#888\">需求类型</td><td>{}</td></tr>\
<tr><td style=\"color:#888\" valign=\"top\">详细内容</td><td>{}</td></tr>\
<tr><td style=\"color:#888\">提交 IP</td><td>{}</td></tr></table>\
<p style=\"color:#aaa;font-size:12px;margin:16px 0 0\">提交时间：{}</p></div>",
        escape(&text(data.get("name"))),
        escape(&text(data.get("phone"))),
        escape(&text(data.get("email"))),
        escape(&text(data.get("type"))),
        escape(&text(data.get("message"))).replace('\n', "<br/>"),
        escape(&text(data.get("ip"))),
        escape(&text(data.get("createdAt"))),
    );

    let from_mailbox: Mailbox = format!("{} <{}>", from_name, from_email)
        .parse()
        .or_else(|_| from_email.parse())
        .unwrap_or_else(|_| "noreply@example.com".parse().expect("内置邮箱地址有效"));
    let to_mailbox: Mailbox = match to.parse() {
        Ok(mailbox) => mailbox,
        Err(error) => {
            eprintln!("[notify] 通知邮箱格式错误：{error}");
            return;
        }
    };
    let message = match Message::builder()
        .from(from_mailbox)
        .to(to_mailbox)
        .subject(subject)
        .header(ContentType::TEXT_HTML)
        .body(html)
    {
        Ok(message) => message,
        Err(error) => {
            eprintln!("[notify] 构造邮件失败：{error}");
            return;
        }
    };

    let mut builder = match SmtpTransport::relay(&host) {
        Ok(builder) => builder,
        Err(error) => {
            eprintln!("[notify] 连接 SMTP 失败：{error}");
            return;
        }
    };
    builder = builder.port(port);
    if !user.is_empty() {
        builder = builder.credentials(Credentials::new(user, pass));
    }
    match builder.build().send(&message) {
        Ok(_) => println!("[notify] 留言通知邮件已发送"),
        Err(error) => eprintln!("[notify] 留言通知邮件发送失败：{error}"),
    }
}
