//! A form is sent only after the reader's yes, and only where the question said (ISO 32000-2 §12.7.6.2).

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;

use crate::support;

/// A server on this computer that gives every request `answer`, and the requests it got.
fn server(answer: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/take", listener.local_addr().unwrap());
    let got = Arc::new(Mutex::new(Vec::new()));
    let seen = got.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let (mut request, mut part) = (Vec::new(), [0u8; 4096]);
            loop {
                let n = stream.read(&mut part).unwrap();
                request.extend_from_slice(&part[..n]);
                let text = String::from_utf8_lossy(&request).into_owned();
                let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    let length =
                        head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|n| n.trim().parse::<usize>().unwrap()));
                    body.len() >= length.unwrap_or(0)
                });
                if n == 0 || whole {
                    seen.lock().unwrap().push(text);
                    break;
                }
            }
            stream.write_all(answer.as_bytes()).unwrap();
        }
    });
    (address, got)
}

/// One page: a filled field "name", an empty one "city" with the flags `city`, and a button that sends the form and then
/// resets it.
fn form(address: &str, city: u32) -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R] /DA (/Helv 0 Tf 0 g) >> >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R 5 0 R 6 0 R] >>".to_string(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (Ada L & co) /Rect [20 340 280 360] /P 3 0 R >>".to_string(),
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (city) /Ff {city} /Rect [20 300 280 320] /P 3 0 R >>"),
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (send) /Rect [20 260 100 280] /P 3 0 R /A << /S /SubmitForm /Flags 4 /F << /FS /URL /F ({address}) >> /Next << /S /ResetForm >> >> >>"
        ),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offs = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let x = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offs {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn harness(pdf: Vec<u8>) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "form.pdf", None, pdf).unwrap();
        app
    });
    h.run_steps(6);
    h
}

fn click_send(h: &mut Harness<'static, PdfCraftApp>) {
    let s = h.state();
    let doc = s.session.get(s.views[0].id).unwrap();
    let f = doc.form.iter().find(|f| f.name == "send").unwrap();
    let p = pdfcraft_ui_egui::forms_ui::field_screen_rect(&s.views[0], &doc.info, f, 0).expect("on screen").center();
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(3);
}

fn name(app: &PdfCraftApp) -> Vec<String> {
    let doc = app.session.get(app.views[0].id).unwrap();
    doc.form.iter().find(|f| f.name == "name").unwrap().value.clone()
}

/// Steps until a notice with `text` shows.
fn said(h: &mut Harness<'static, PdfCraftApp>, text: &str) {
    assert!(support::step_until(h, |h| support::shown_notices(h).iter().any(|n| n.contains(text))), "{text}: {:?}", support::shown_notices(h));
}

#[test]
fn a_form_is_sent_after_a_yes_and_reset_once_it_arrived() {
    let page = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<html><body><script>no()</script><h1>Thank you, Ada</h1></body></html>";
    let (address, got) = server(page);
    let mut h = harness(form(&address, 0));
    click_send(&mut h);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Send this form?");
    h.get_by_label(&address);
    h.get_by_label("name: Ada L & co");
    h.get_by_label("Cancel").click();
    h.run_steps(4);
    assert_eq!((got.lock().unwrap().len(), name(h.state())), (0, vec!["Ada L & co".to_owned()]), "nothing is sent, nor reset, on a no");

    click_send(&mut h);
    h.get_by_label("Send").click();
    said(&mut h, "The form was sent to 127.0.0.1");
    h.run_steps(3);
    h.get_by_label("Thank you, Ada");
    let requests = got.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /take ") && requests[0].ends_with("\r\n\r\nname=Ada+L+%26+co"), "{}", requests[0]);
    assert!(name(h.state()).is_empty(), "the button's reset ran after it");
}

#[test]
fn a_form_that_was_refused_or_pointed_elsewhere_keeps_its_entries() {
    let elsewhere = "HTTP/1.1 302 Found\r\nLocation: /thanks\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let refused = "HTTP/1.1 500 Oops\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    for (answer, notice) in [(elsewhere, "/thanks"), (refused, "error 500")] {
        let (address, got) = server(answer);
        let mut h = harness(form(&address, 0));
        click_send(&mut h);
        h.get_by_label("Send").click();
        said(&mut h, notice);
        h.run_steps(3);
        assert_eq!((got.lock().unwrap().len(), name(h.state())), (1, vec!["Ada L & co".to_owned()]), "{notice}");
    }
}

#[test]
fn a_form_with_an_empty_required_field_is_not_offered() {
    let mut h = harness(form("https://example.org/take", 2));
    click_send(&mut h);
    said(&mut h, "city");
    assert!(h.query_all_by_label("Send this form?").next().is_none());
}

/// An agent at work in the window sees the question and can cancel it, and can't say yes to it.
#[test]
fn an_agent_cannot_answer_for_the_reader() {
    use crate::control::call;
    use serde_json::json;
    let (address, got) = server("HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let mut h = harness(form(&address, 0));
    let (client, requests) = std::sync::mpsc::channel();
    h.state_mut().attach_control(craft::automation::ControlChannel::new(requests), None);
    click_send(&mut h);
    for (method, params) in [
        ("ui.dialog.confirm", json!({ "dialog": "top", "choice": "proceed" })),
        ("ui.click", json!({ "label": "Send" })),
        ("ui.key", json!({ "key": "Enter" })),
    ] {
        let refused = call(&mut h, &client, method, params).unwrap_err();
        assert!(refused.contains("person"), "{method}: {refused}");
    }
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Send this form?");
    call(&mut h, &client, "ui.dialog.cancel", json!({ "dialog": "top" })).unwrap();
    h.run_steps(5);
    assert!(h.query_all_by_label("Send this form?").next().is_none() && got.lock().unwrap().is_empty());
}
