//! ABORT without the socket: its one `POST /api/command` carries the press's
//! session, policy epoch and control origin, as the socket frame would.
use super::origin_rotation::{exact_header, origin_controls, origin_mode};
use super::*;

#[tokio::test(flavor = "current_thread")]
async fn the_http_abort_carries_epoch_and_control_origin() {
    if !child(
        module_path!(),
        "the_http_abort_carries_epoch_and_control_origin",
    ) {
        return;
    }
    let server = Server::new();
    let mut dom = dom(&server.base);
    origin_mode(&dom, &server, "stop-epoch", None).await;
    origin_controls(&dom, "stop-epoch", Some("opaque-stop"), false);
    dom.in_scope(ScopeId::ROOT, || {
        *dashboard::WS_SENDER.write() = None;
        dashboard::command_pointer_down("header:abort", "Abort", 1, true, true, false);
        dashboard::command_click_with_origin(
            "header:abort",
            "Abort",
            dashboard::command_owner::ClickOrigin::Pointer,
            Some(1),
            false,
        );
    });
    let posts = || -> Vec<String> {
        let rows = server.rows.lock().unwrap();
        rows.iter()
            .filter(|row| row.starts_with("POST /api/command "))
            .cloned()
            .collect()
    };
    tokio::time::timeout(Duration::from_secs(5), async {
        while posts().is_empty() {
            let _ = tokio::time::timeout(Duration::from_millis(5), dom.wait_for_work()).await;
            dom.render_immediate_to_vec();
        }
    })
    .await
    .unwrap();
    let posts = posts();
    assert_eq!(posts.len(), 1);
    let post = &posts[0];
    assert_eq!(
        exact_header(post, "x-station-policy-epoch"),
        Some("stop-epoch")
    );
    assert_eq!(
        exact_header(post, "x-station-control-origin"),
        Some("opaque-stop")
    );
    assert_eq!(
        exact_header(post, "authorization"),
        Some("Bearer owned-test-token")
    );
    assert!(post.ends_with("\r\n\r\n\"Abort\""), "{post}");
}
