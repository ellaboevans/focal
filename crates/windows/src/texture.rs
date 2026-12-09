//! Surface textures (grain, frost, mist) on Windows: the core renders each
//! as a tile (`focal_core::texture`, the same pixels as on macOS), drawn
//! once into a Composition drawing surface through Direct2D. Overlays
//! repeat it across the screen with a Border effect in wrap mode, so a tile
//! is only ever uploaded once, and strength is just the layer's opacity.

use std::cell::RefCell;

use focal_core::settings::Texture;
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Composition::{CompositionDrawingSurface, CompositionGraphicsDevice, Compositor};
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_PROPERTIES1, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1CreateFactory, ID2D1DeviceContext,
    ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop};
use windows::core::{Interface, Result};

/// CLSID_D2D1Border. Properties: 0 edge mode X, 1 edge mode Y.
pub const BORDER: windows::core::GUID = windows::core::GUID::from_u128(0x2a2d49c0_4acf_43c7_8c6a_7c4a27874d27);
/// D2D1_BORDER_EDGE_MODE_WRAP: repeat the image.
pub const WRAP: u32 = 1;

/// How big a tile pixel is on screen, in screen pixels. Grain is one tile
/// pixel per speck; Windows pixels are larger than a Retina Mac's, so the
/// grain is drawn smaller to look as fine. 0.75 was picked by eye against
/// 0.5 on a 150% and a 100% display (2026-12-07).
pub fn scale(t: Texture) -> f32 {
    match t {
        Texture::Grain => 0.75,
        _ => 1.0,
    }
}

struct Tiles {
    device: CompositionGraphicsDevice,
    surfaces: Vec<(Texture, CompositionDrawingSurface)>,
}

thread_local! {
    /// Made on first use; `None` inside if it could not be.
    static TILES: RefCell<Option<Option<Tiles>>> = const { RefCell::new(None) };
}

/// The tiles and their device, made on first use; `None` if the GPU
/// device could not be.
fn tiles<'a>(cell: &'a mut Option<Option<Tiles>>, c: &Compositor) -> Option<&'a mut Tiles> {
    cell.get_or_insert_with(|| match graphics_device(c) {
        Ok(device) => Some(Tiles { device, surfaces: Vec::new() }),
        Err(e) => {
            log::warn!("textures and the app strip are unavailable: {e}");
            None
        }
    })
    .as_mut()
}

/// The graphics device every drawn surface shares (the tiles here, the
/// app strip's chips). `None` if it could not be made.
pub fn device(c: &Compositor) -> Option<CompositionGraphicsDevice> {
    TILES.with(|cell| tiles(&mut cell.borrow_mut(), c).map(|t| t.device.clone()))
}

/// The tile surface for `t`, drawn on first use. `None` for no texture, or
/// if the GPU device could not be made.
pub fn surface(c: &Compositor, t: Texture) -> Option<CompositionDrawingSurface> {
    if t == Texture::None {
        return None;
    }
    TILES.with(|cell| {
        let mut cell = cell.borrow_mut();
        let tiles = tiles(&mut cell, c)?;
        if let Some((_, s)) = tiles.surfaces.iter().find(|(k, _)| *k == t) {
            return Some(s.clone());
        }
        match draw_tile(&tiles.device, t) {
            Ok(s) => {
                tiles.surfaces.push((t, s.clone()));
                Some(s)
            }
            Err(e) => {
                log::warn!("texture {t:?} not drawn: {e}");
                None
            }
        }
    })
}

/// A Composition graphics device on a Direct2D device (hardware, or WARP
/// if there is no usable GPU).
fn graphics_device(c: &Compositor) -> Result<CompositionGraphicsDevice> {
    let d3d = d3d_device(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| d3d_device(D3D_DRIVER_TYPE_WARP))?;
    let dxgi: IDXGIDevice = d3d.cast()?;
    let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
    let d2d = unsafe { factory.CreateDevice(&dxgi)? };
    let interop: ICompositorInterop = c.cast()?;
    unsafe { interop.CreateGraphicsDevice(&d2d) }
}

fn d3d_device(driver: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut device = None;
    unsafe {
        D3D11CreateDevice(None, driver, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
    }
    device.ok_or_else(windows::core::Error::from_thread)
}

/// Render the core's tile for `t` and copy it into a new surface, pixel
/// for pixel.
fn draw_tile(device: &CompositionGraphicsDevice, t: Texture) -> Result<CompositionDrawingSurface> {
    let started = std::time::Instant::now();
    let n = focal_core::texture::tile_size(t);
    let mut px = focal_core::texture::render(t);
    // RGBA to BGRA, still premultiplied.
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let side = n as f32;
    let surface =
        device.CreateDrawingSurface(Size { Width: side, Height: side }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
    let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
    let mut offset = POINT::default();
    unsafe {
        let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
        // One tile pixel per screen pixel.
        dc.SetDpi(96.0, 96.0);
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let drawn = dc.CreateBitmap(D2D_SIZE_U { width: n as u32, height: n as u32 }, Some(px.as_ptr().cast()), (n * 4) as u32, &props).map(|bitmap| {
            dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let (x, y) = (offset.x as f32, offset.y as f32);
            let to = D2D_RECT_F { left: x, top: y, right: x + side, bottom: y + side };
            dc.DrawBitmap(&bitmap, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
        });
        interop.EndDraw()?;
        drawn?;
    }
    log::debug!("texture {t:?}: {n}×{n} px in {:?}", started.elapsed());
    Ok(surface)
}
