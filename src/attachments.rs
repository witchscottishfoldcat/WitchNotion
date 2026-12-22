//! Clipboard and drop attachments only live for this process, including undo.
use gpdoc::{DocPos, EditorView, Selection};
use gpdoc_plugin_file_handler::FileInput;
use gpui::{Context, Window};
use std::{
    collections::HashMap,
    num::NonZeroU32,
    sync::{LazyLock, Mutex},
};

static IMAGES: LazyLock<Mutex<HashMap<String, Vec<u8>>>> = LazyLock::new(Default::default);
pub fn load(key: &str) -> Option<Vec<u8>> {
    IMAGES.lock().ok()?.get(key).cloned()
}

pub fn insert(
    view: &mut EditorView,
    data: &[u8],
    at: Option<DocPos>,
    window: &mut Window,
    cx: &mut Context<EditorView>,
) -> bool {
    let Ok(mut image) = image::load_from_memory(data) else {
        return false;
    };
    if image.width() > 1600 || image.height() > 1600 {
        image = image.thumbnail(1600, 1600);
    }
    let w = image.width().clamp(1, 672);
    let height = (w as f64 * image.height() as f64 / image.width().max(1) as f64).round() as u32;
    let mut bytes = std::io::Cursor::new(Vec::new());
    if image.write_to(&mut bytes, image::ImageFormat::Png).is_err() {
        return false;
    }
    if let Some(pos) = at
        && view
            .select_document(Selection::caret(pos), window, cx)
            .is_err()
    {
        return false;
    }
    let src = {
        let mut assets = IMAGES.lock().unwrap();
        let src = format!("pasted-{}.png", assets.len());
        assets.insert(src.clone(), bytes.into_inner());
        src
    };
    let command = gpdoc_plugin_image::Set {
        src: src.clone(),
        alt: Some("本地图片".into()),
        width: NonZeroU32::new(w),
        height: NonZeroU32::new(height.max(1)),
        ..Default::default()
    };
    if matches!(
        view.run(command, window, cx),
        Ok(gpdoc::CommandOutcome::Applied(_))
    ) {
        true
    } else {
        IMAGES.lock().unwrap().remove(&src);
        false
    }
}
pub fn receive(
    view: &mut EditorView,
    input: FileInput<'_>,
    window: &mut Window,
    cx: &mut Context<EditorView>,
) -> bool {
    match input {
        FileInput::Drop { paths, at } => paths
            .first()
            .and_then(|p| std::fs::read(p).ok())
            .is_some_and(|data| insert(view, &data, Some(at), window, cx)),
        FileInput::Paste(images) => images
            .first()
            .is_some_and(|img| insert(view, img.bytes(), None, window, cx)),
    }
}
