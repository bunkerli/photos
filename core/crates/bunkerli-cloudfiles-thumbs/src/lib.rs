//! Explorer's thumbnail handler for the Bunkerli locations (`bunkerli-cloudfiles`): it asks the
//! provider over its pipe for the thumbnail Keep or Photos made and hands it to Explorer, so
//! pictures show without the files being downloaded. When there is none, or the provider is not
//! running, Explorer shows the file's icon.

#![cfg(windows)]
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_POINTER, GENERIC_READ, GENERIC_WRITE, S_FALSE, S_OK};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IClassFactory, IClassFactory_Impl};
use windows::Win32::UI::Shell::{IInitializeWithItem, IInitializeWithItem_Impl, IShellItem, IThumbnailProvider, IThumbnailProvider_Impl, SIGDN_FILESYSPATH, WTS_ALPHATYPE, WTSAT_ARGB};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, Ref, Result, implement};

/// `bunkerli-cloudfiles`' `thumbs::CLSID`.
const CLSID: GUID = GUID::from_u128(0x6e0f3a71_2c94_4b8d_a5e3_91f27c4d0b68);

static OBJECTS: AtomicUsize = AtomicUsize::new(0);

fn pipe_name() -> String {
    let mut session = 0u32;
    let _ = unsafe { windows::Win32::System::RemoteDesktop::ProcessIdToSessionId(std::process::id(), &mut session) };
    format!("\\\\.\\pipe\\com.bunkerli.files.thumbs.{session}")
}

/// The JPEG the provider has for the file at `path`.
fn ask(path: &str) -> Option<Vec<u8>> {
    let handle = unsafe {
        CreateFileW(&HSTRING::from(pipe_name()), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)
    }
    .ok()?;
    let mut pipe = unsafe { File::from_raw_handle(handle.0) };
    pipe.write_all(&(path.len() as u32).to_le_bytes()).ok()?;
    pipe.write_all(path.as_bytes()).ok()?;
    let mut len = [0u8; 4];
    pipe.read_exact(&mut len).ok()?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > 32 << 20 {
        return None;
    }
    let mut jpeg = vec![0u8; len];
    pipe.read_exact(&mut jpeg).ok()?;
    Some(jpeg)
}

/// `jpeg` scaled to fit `size`, as the 32-bit top-down bitmap Explorer takes.
fn bitmap(jpeg: &[u8], size: u32) -> Result<HBITMAP> {
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(jpeg)?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 {
            return Err(E_FAIL.into());
        }
        let scale = (size as f64 / w.max(h) as f64).min(1.0);
        let (tw, th) = (((w as f64 * scale).round() as u32).max(1), ((h as f64 * scale).round() as u32).max(1));
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: tw as i32,
            biHeight: -(th as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let stride = tw * 4;
        let buf = std::slice::from_raw_parts_mut(bits as *mut u8, (stride * th) as usize);
        if let Err(e) = converter.CopyPixels(std::ptr::null(), stride, buf) {
            let _ = DeleteObject(bmp.into());
            return Err(e);
        }
        Ok(bmp)
    }
}

#[implement(IThumbnailProvider, IInitializeWithItem)]
struct Thumbnails {
    path: RefCell<Option<String>>,
}

impl Thumbnails {
    fn new() -> Thumbnails {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Thumbnails { path: RefCell::new(None) }
    }
}

impl Drop for Thumbnails {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

impl IInitializeWithItem_Impl for Thumbnails_Impl {
    fn Initialize(&self, item: Ref<IShellItem>, _mode: u32) -> Result<()> {
        let item = item.ok()?;
        unsafe {
            let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as _));
            *self.path.borrow_mut() = path;
        }
        Ok(())
    }
}

impl IThumbnailProvider_Impl for Thumbnails_Impl {
    fn GetThumbnail(&self, size: u32, bmp: *mut HBITMAP, alpha: *mut WTS_ALPHATYPE) -> Result<()> {
        if bmp.is_null() || alpha.is_null() {
            return Err(E_POINTER.into());
        }
        let path = self.path.borrow().clone().ok_or(windows::core::Error::from(E_FAIL))?;
        let jpeg = ask(&path).ok_or(windows::core::Error::from(E_FAIL))?;
        let made = bitmap(&jpeg, size)?;
        unsafe {
            *bmp = made;
            *alpha = WTSAT_ARGB;
        }
        Ok(())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, object: *mut *mut core::ffi::c_void) -> Result<()> {
        if object.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *object = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let unknown: IUnknown = Thumbnails::new().into();
        unsafe { unknown.query(iid, object).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, object: *mut *mut core::ffi::c_void) -> HRESULT {
    if clsid.is_null() || iid.is_null() || object.is_null() {
        return E_POINTER;
    }
    unsafe { *object = std::ptr::null_mut() };
    if unsafe { *clsid } != CLSID {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory.into();
    unsafe { factory.query(iid, object) }
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::SeqCst) == 0 { S_OK } else { S_FALSE }
}
