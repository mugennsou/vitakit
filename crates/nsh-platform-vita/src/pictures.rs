//! Loads the pictures that the app shows: from the files in its `assets` directory, from the web, or
//! with code of the app.
//!
//! Other threads read and decode them, because that takes longer than the time between two
//! screens. A view whose picture is not there yet stays empty.

use std::{collections, fs, io, sync::Arc, sync::mpsc, thread};

use anyhow::Context as _;
use image::ImageDecoder as _;
use vitakit_net::ureq;

use crate::{app_pictures, network};

/// Where the system shows the files of the app, and where `cargo vitakit` puts its assets there.
const ASSETS_DIRECTORY: &str = "app0:/assets";

/// How much memory the pictures can take, in bytes. Above that, those that are not on the screen
/// are removed. The GPU has 128 MB, also for other things.
const MAX_MEMORY_SIZE: usize = 48 * 1024 * 1024;

/// How large the file of a picture from the web can be, in bytes.
const MAX_DOWNLOAD_SIZE: u64 = 16 * 1024 * 1024;

/// The GPU cannot draw pictures with longer sides, in pixels.
const MAX_SIDE: u32 = 4096;

pub struct Pictures {
    /// To the thread that loads files of the app, and runs its code for pictures.
    file_requests: mpsc::Sender<Request>,
    /// To the thread that loads from the web. A slow server does not hold up the files.
    web_requests: mpsc::Sender<Request>,
    /// From both threads.
    results: mpsc::Receiver<LoadResult>,
    pictures: collections::HashMap<Request, Picture>,
    /// Counts the screens that were drawn.
    screen_number: u64,
}

/// A picture, and the size that it has to fill.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Request {
    uri: Arc<str>,
    width: u32,
    height: u32,
}

struct LoadResult {
    request: Request,
    /// None if the app says that there is no such picture.
    picture: anyhow::Result<Option<LoadedPicture>>,
}

struct LoadedPicture {
    /// The size in the file. The pixels can be fewer.
    natural_size: nsh_core::Size<nsh_core::Points>,
    pixels: image::RgbaImage,
}

struct Picture {
    state: PictureState,
    /// The number of the last screen with this picture.
    last_screen: u64,
}

enum PictureState {
    Loading,
    /// There is no such picture, or it cannot be shown.
    Missing,
    Ready(ReadyPicture),
}

pub struct ReadyPicture {
    pub natural_size: nsh_core::Size<nsh_core::Points>,
    pub texture: vitakit_gxm::Texture,
}

impl Pictures {
    pub fn new(agent: &ureq::Agent) -> anyhow::Result<Self> {
        let (result_sender, results) = mpsc::channel();

        Ok(Self {
            file_requests: start_thread(agent, &result_sender)?,
            web_requests: start_thread(agent, &result_sender)?,
            results,
            pictures: collections::HashMap::new(),
            screen_number: 0,
        })
    }

    /// Has to be called before the pictures of each screen are prepared.
    pub fn start_screen(&mut self) {
        self.screen_number += 1;
    }

    /// Starts to load a picture for a view of this size, if that has not happened yet.
    pub fn prepare(
        &mut self,
        uri: &Arc<str>,
        resize_mode: nsh_core::ResizeMode,
        width: f32,
        height: f32,
    ) {
        let request = Request::new(uri, resize_mode, width, height);
        let screen_number = self.screen_number;

        let picture = self.pictures.entry(request).or_insert_with_key(|request| {
            let requests = match is_on_web(&request.uri) {
                true => &self.web_requests,
                false => &self.file_requests,
            };
            // Fails only if the thread has ended, and then the picture never comes.
            let _ = requests.send(request.clone());

            Picture {
                state: PictureState::Loading,
                last_screen: screen_number,
            }
        });
        picture.last_screen = screen_number;
    }

    /// The picture for a view of this size. While it loads, this is the same picture in the largest
    /// size that is there, so that a view that grows does not become empty.
    pub fn find(
        &self,
        uri: &Arc<str>,
        resize_mode: nsh_core::ResizeMode,
        width: f32,
        height: f32,
    ) -> Option<&ReadyPicture> {
        let request = Request::new(uri, resize_mode, width, height);
        let exact_picture = self.pictures.get(&request).and_then(Picture::ready);

        exact_picture.or_else(|| {
            let same_pictures = self.pictures.iter().filter(|(other, _)| other.uri == *uri);
            let ready_pictures = same_pictures.filter_map(|(_, picture)| picture.ready());

            ready_pictures.max_by_key(|ready| ready.texture.width)
        })
    }

    /// Hands pictures that were loaded to the GPU. Returns whether there were any.
    pub fn receive(&mut self, gpu: &vitakit_gxm::Gpu) -> anyhow::Result<bool> {
        let mut has_new = false;
        for result in self.results.try_iter() {
            let Some(picture) = self.pictures.get_mut(&result.request) else {
                continue;
            };

            picture.state = create_state(result.picture).unwrap_or_else(|error| {
                log::error!("{} cannot be shown: {error:#}", result.request.uri);

                PictureState::Missing
            });
            has_new = true;
        }

        if has_new {
            self.remove_unused(gpu)?;
        }

        Ok(has_new)
    }

    /// Removes the pictures that were not shown for the longest time, until the rest is small
    /// enough.
    fn remove_unused(&mut self, gpu: &vitakit_gxm::Gpu) -> anyhow::Result<()> {
        let mut memory_size: usize = self.pictures.values().map(Picture::memory_size).sum();

        while memory_size > MAX_MEMORY_SIZE {
            let unused_pictures = self.pictures.iter().filter(|(_, picture)| {
                picture.ready().is_some() && picture.last_screen < self.screen_number
            });
            let oldest = unused_pictures.min_by_key(|(_, picture)| picture.last_screen);
            let Some(request) = oldest.map(|(request, _)| request.clone()) else {
                return Ok(());
            };

            if let Some(picture) = self.pictures.remove(&request) {
                memory_size -= picture.memory_size();
                if let PictureState::Ready(ready) = picture.state {
                    gpu.free_texture(ready.texture)?;
                }
            }
        }

        Ok(())
    }
}

impl Request {
    fn new(uri: &Arc<str>, resize_mode: nsh_core::ResizeMode, width: f32, height: f32) -> Self {
        let (width, height) = match resize_mode {
            // Is shown in its own size, however small the view is.
            nsh_core::ResizeMode::Center => (MAX_SIDE, MAX_SIDE),
            _ => (width.ceil() as u32, height.ceil() as u32),
        };

        Self {
            uri: uri.clone(),
            width,
            height,
        }
    }
}

impl Picture {
    fn ready(&self) -> Option<&ReadyPicture> {
        match &self.state {
            PictureState::Ready(ready) => Some(ready),
            PictureState::Loading | PictureState::Missing => None,
        }
    }

    /// In bytes.
    fn memory_size(&self) -> usize {
        self.ready().map_or(0, |ready| ready.texture.memory_size())
    }
}

fn start_thread(
    agent: &ureq::Agent,
    results: &mpsc::Sender<LoadResult>,
) -> anyhow::Result<mpsc::Sender<Request>> {
    let (sender, requests) = mpsc::channel();
    let agent = agent.clone();
    let results = results.clone();
    thread::Builder::new()
        .name("pictures".into())
        .stack_size(1024 * 1024)
        .spawn(move || load_pictures(&agent, &requests, &results))
        .context("a thread that loads pictures did not start")?;

    Ok(sender)
}

/// Runs in its own thread, until the app ends.
fn load_pictures(
    agent: &ureq::Agent,
    requests: &mpsc::Receiver<Request>,
    results: &mpsc::Sender<LoadResult>,
) {
    let mut waiting = Vec::new();
    while let Ok(request) = requests.recv() {
        waiting.push(request);

        // The newest first: while the user scrolls, the older ones may be gone already.
        while let Some(request) = waiting.pop() {
            let picture = load_picture(agent, &request);
            let _ = results.send(LoadResult { request, picture });

            waiting.extend(requests.try_iter());
        }
    }
}

fn load_picture(agent: &ureq::Agent, request: &Request) -> anyhow::Result<Option<LoadedPicture>> {
    let uri = &*request.uri;
    let file = if is_on_web(uri) {
        Some(download(agent, uri)?)
    } else if let Some(asset) = uri.strip_prefix("asset:") {
        Some(read_asset(asset)?)
    } else {
        app_pictures::read(uri)?
    };
    let Some(file) = file else {
        return Ok(None);
    };

    let picture = decode(file)?;

    Ok(Some(LoadedPicture {
        natural_size: nsh_core::Size::new(
            nsh_core::Points(picture.width() as f32),
            nsh_core::Points(picture.height() as f32),
        ),
        pixels: shrink(picture, request).into_rgba8(),
    }))
}

fn is_on_web(uri: &str) -> bool {
    uri.starts_with("https:") || uri.starts_with("http:")
}

fn download(agent: &ureq::Agent, url: &str) -> anyhow::Result<Vec<u8>> {
    let mut response = agent.get(network::encode_url(url)?).call()?;
    let body = response.body_mut().with_config().limit(MAX_DOWNLOAD_SIZE);

    Ok(body.read_to_vec()?)
}

fn read_asset(asset: &str) -> anyhow::Result<Vec<u8>> {
    let path = find_path(asset);

    fs::read(&path).with_context(|| format!("{path} cannot be read"))
}

/// An app names `assets/a.png` as `asset:/a.png`, and `asset!("a.png")` turns into
/// `asset:/@name-of-the-app/a.png`.
fn find_path(asset: &str) -> String {
    let name = asset.trim_start_matches('/');
    let name = match name.strip_prefix('@') {
        Some(rest) => rest.split_once('/').map_or(rest, |(_, name)| name),
        None => name,
    };

    format!("{ASSETS_DIRECTORY}/{name}")
}

fn decode(bytes: Vec<u8>) -> anyhow::Result<image::DynamicImage> {
    let reader = image::ImageReader::new(io::Cursor::new(bytes)).with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;

    // Cameras often store a photo lying on its side, with a note how to turn it.
    let orientation = decoder.orientation()?;
    let mut picture = image::DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);

    Ok(picture)
}

/// Makes a picture as small as it can be to still fill the view. This saves memory, and the GPU
/// does not draw it well if it is much larger.
fn shrink(picture: image::DynamicImage, request: &Request) -> image::DynamicImage {
    let scale_x = request.width as f32 / picture.width() as f32;
    let scale_y = request.height as f32 / picture.height() as f32;

    // A very long picture may not fill the view then, and is stretched a little.
    let longest_side = picture.width().max(picture.height());
    let scale = scale_x
        .max(scale_y)
        .min(MAX_SIDE as f32 / longest_side as f32);
    if scale >= 1.0 {
        return picture;
    }

    let width = (picture.width() as f32 * scale).round().max(1.0);
    let height = (picture.height() as f32 * scale).round().max(1.0);

    picture.thumbnail_exact(width as u32, height as u32)
}

fn create_state(picture: anyhow::Result<Option<LoadedPicture>>) -> anyhow::Result<PictureState> {
    let state = match picture? {
        Some(picture) => PictureState::Ready(create_texture(picture)?),
        None => PictureState::Missing,
    };

    Ok(state)
}

fn create_texture(picture: LoadedPicture) -> anyhow::Result<ReadyPicture> {
    let (width, height) = picture.pixels.dimensions();
    let mut texture = vitakit_gxm::Texture::new(vitakit_gxm::PixelKind::Color, width, height)?;
    let whole_texture = vitakit_gxm::TexturePart {
        x: 0,
        y: 0,
        width,
        height,
    };
    texture.write(whole_texture, &picture.pixels);

    Ok(ReadyPicture {
        natural_size: picture.natural_size,
        texture,
    })
}
