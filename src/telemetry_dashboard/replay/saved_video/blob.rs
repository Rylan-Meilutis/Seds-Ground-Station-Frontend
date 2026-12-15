//! Keep the selected segment in this page only. Never place station credentials in media URLs.
pub(super) struct ObjectUrl(pub String);
impl Drop for ObjectUrl {
    fn drop(&mut self) {
        if let Ok(url) = serde_json::to_string(&self.0) {
            dioxus::prelude::document::eval(&format!("URL.revokeObjectURL({url})"));
        }
    }
}
#[cfg(target_arch = "wasm32")]
pub(super) async fn video_url(bytes: Vec<u8>) -> Result<ObjectUrl, String> {
    let buffer = js_sys::Uint8Array::from(bytes.as_slice());
    let props = web_sys::BlobPropertyBag::new();
    props.set_type("video/mp4");
    let blob =
        web_sys::Blob::new_with_u8_array_sequence_and_options(&js_sys::Array::of1(&buffer), &props)
            .map_err(|_| "Video could not be prepared.")?;
    Ok(ObjectUrl(
        web_sys::Url::create_object_url_with_blob(&blob)
            .map_err(|_| "Video could not be opened.")?,
    ))
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn video_url(bytes: Vec<u8>) -> Result<ObjectUrl, String> {
    use base64::Engine;
    let mut js = dioxus::prelude::document::eval(
        r#"
        const pieces=[];
        for (;;) {
            const chunk=await dioxus.recv(); if(chunk===null) break;
            const raw=atob(chunk), bytes=new Uint8Array(raw.length);
            for(let i=0;i<raw.length;i++)bytes[i]=raw.charCodeAt(i);
            pieces.push(bytes);dioxus.send(true);
        }
        return URL.createObjectURL(new Blob(pieces,{type:'video/mp4'}));
    "#,
    );
    let failure = |_| "Video could not be opened in this window.".to_string();
    for chunk in bytes.chunks(128 * 1024) {
        js.send(base64::engine::general_purpose::STANDARD.encode(chunk))
            .map_err(failure)?;
        js.recv::<bool>().await.map_err(failure)?;
    }
    js.send(serde_json::Value::Null).map_err(failure)?;
    js.join::<String>().await.map(ObjectUrl).map_err(failure)
}
