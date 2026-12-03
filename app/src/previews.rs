//! Which previews are in memory: the file in front, the one after it and the
//! one before it, and nothing else.
//!
//! Loading ahead is what makes the next file appear at once. Letting go is what
//! keeps a folder of two hundred photos from holding two hundred decoded photos.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::*;

use crate::core::files::FileItem;
use crate::platform::preview::{self, Cancel, Preview};

/// A preview ready to draw.
#[derive(Clone)]
pub enum Content {
    /// Decoded, whether by GPUI or by Quick Look.
    Picture(Arc<RenderImage>),
    Text(TextPage),
    Unavailable,
}

/// A text file cut into pieces, so that only the ones on screen are laid out.
#[derive(Clone)]
pub struct TextPage {
    pub pieces: Arc<Vec<SharedString>>,
    pub truncated: bool,
    /// Where it is scrolled to. Goes with the page, so every file opens at its
    /// first line.
    pub list: ListState,
    /// The width the pieces were last laid out at.
    width: Rc<Cell<Pixels>>,
}

impl TextPage {
    /// Call once the list is laid out. It forgets every height when the width
    /// changes, the first time included, and then takes a piece it hasn't laid
    /// out for nothing at all: scrolling would stop short, and the scroll bar
    /// would show a page's worth of text. A line each is close enough.
    pub fn guess_heights(&self) {
        let width = self.list.viewport_bounds().size.width;
        if self.width.replace(width) != width {
            let _ = self.list.clone().with_uniform_item_height(LINE_HEIGHT);
        }
    }
}

/// How far beyond the visible part of a text to lay out.
const TEXT_OVERDRAW: Pixels = px(400.);

/// The height of a line of text, and the guess at the height of a piece not laid
/// out yet: it lets the scroll bar say how long the text is from the start.
pub const LINE_HEIGHT: Pixels = px(22.);

struct Slot {
    content: Option<Content>,
    /// Stops the work behind the slot when the slot goes.
    cancel: Cancel,
    _load: Task<()>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Default)]
pub struct Previews {
    slots: HashMap<PathBuf, Slot>,
    /// Pictures to take off the GPU at the next draw, when no frame being
    /// shown can still be using them.
    discarded: Vec<Arc<RenderImage>>,
}

impl Previews {
    /// The preview of a file, or `None` while it loads.
    pub fn get(&self, path: &Path) -> Option<&Content> {
        self.slots.get(path)?.content.as_ref()
    }

    /// Hold these files and only these: start what is missing, drop the rest.
    pub fn hold<V: 'static>(
        &mut self,
        files: Vec<FileItem>,
        previews: fn(&mut V) -> &mut Previews,
        cx: &mut Context<V>,
    ) {
        let (slots, discarded) = (&mut self.slots, &mut self.discarded);
        slots.retain(|path, slot| {
            let wanted = files.iter().any(|file| file.path == *path);
            if !wanted {
                if let Some(Content::Picture(image)) = slot.content.take() {
                    discarded.push(image);
                }
            }
            wanted
        });

        for file in files {
            if !slots.contains_key(&file.path) {
                slots.insert(file.path.clone(), load(file, previews, cx));
            }
        }
    }

    /// Call while drawing: frees the GPU side of pictures let go of since.
    pub fn release(&mut self, window: &mut Window, cx: &mut App) {
        for image in self.discarded.drain(..) {
            cx.drop_image(image, Some(window));
        }
    }
}

/// Start loading one file. Everything here happens off the main thread: Quick
/// Look and the filesystem both block, and neither is worth a dropped frame.
fn load<V: 'static>(
    file: FileItem,
    previews: fn(&mut V) -> &mut Previews,
    cx: &mut Context<V>,
) -> Slot {
    let cancel = Cancel::default();
    let path = file.path.clone();

    let task = cx.spawn({
        let cancel = cancel.clone();
        async move |this, cx| {
            let loaded = cx
                .background_spawn(async move { preview::load(&file, &cancel) })
                .await;

            let content = match loaded {
                Preview::ImagePath => {
                    let source = Resource::Path(path.as_path().into());
                    let decoding = cx.update(|cx| {
                        let decoding = ImageAssetLoader::load(source, cx);
                        cx.background_spawn(decoding)
                    });
                    match decoding.await {
                        Ok(image) => Content::Picture(image),
                        Err(error) => {
                            eprintln!("Could not decode {}: {error}", path.display());
                            Content::Unavailable
                        }
                    }
                }
                Preview::Rendered(bytes) => {
                    let renderer = cx.update(|cx| cx.svg_renderer());
                    let decoded = cx
                        .background_spawn(async move {
                            Image::from_bytes(ImageFormat::Png, bytes).to_image_data(renderer)
                        })
                        .await;
                    match decoded {
                        Ok(image) => Content::Picture(image),
                        Err(_) => Content::Unavailable,
                    }
                }
                Preview::Text { body, truncated } => {
                    let pieces: Vec<SharedString> = preview::pieces(&body)
                        .into_iter()
                        .map(|piece| piece.to_owned().into())
                        .collect();
                    Content::Text(TextPage {
                        list: ListState::new(pieces.len(), ListAlignment::Top, TEXT_OVERDRAW),
                        pieces: Arc::new(pieces),
                        truncated,
                        width: Rc::default(),
                    })
                }
                Preview::Unavailable => Content::Unavailable,
            };

            // If the slot has gone meanwhile, so has this task.
            let _ = this.update(cx, |this, cx| {
                if let Some(slot) = previews(this).slots.get_mut(&path) {
                    slot.content = Some(content);
                }
                cx.notify();
            });
        }
    });

    Slot {
        content: None,
        cancel,
        _load: task,
    }
}
