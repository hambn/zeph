//! Things in the shell: files, folders, applications, all as Explorer has them.

use std::ffi::c_void;
use std::ptr::null_mut;
use sys::call;
use sys::windows::{Com, Guid, backslashes, com, wide};

#[repr(C)]
pub struct Key(Guid, u32);

/// What an application is known by to the taskbar.
pub const APP_ID: Key = Key(Guid::new(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), 5);
/// The program or file a link leads to.
pub const TARGET: Key = Key(Guid::new(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), 2);
pub const COMMENT: Key = Key(Guid::new(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9), 6);

/// What a program file says it is.
pub const DESCRIPTION: Key = Key(Guid::new(0x0CEF7D53_FA64_11D1_A203_0000F81FEDEE), 3);

/// The part of the Control Panel that a task belongs to.
pub const PROGRAM: Key = Key(Guid::new(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9), 18);

const ITEM: Guid = Guid::new(0x7e9fb0d3_919f_4307_ab2e_9b1860310c93);
const ENUM: Guid = Guid::new(0x70629033_e363_4a28_a567_0db78006e6d7);
const CHILDREN: Guid = Guid::new(0x94f60519_2850_4924_aa5a_d15e84868039);
const PICTURES: Guid = Guid::new(0xbcc18b79_ba16_442f_80c4_8a59c30c463b);

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHCreateItemFromParsingName(name: *const u16, bind: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
    fn SHCreateItemFromIDList(list: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
    fn SHGetIDListFromObject(what: *mut c_void, out: *mut *mut c_void) -> i32;
    fn SHSimpleIDListFromPath(path: *const u16) -> *mut c_void;
}

#[repr(C)]
struct Head {
    size: u32,
    w: i32,
    h: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 6],
}

#[repr(C)]
#[derive(Default)]
struct Bitmap {
    kind: i32,
    w: i32,
    h: i32,
    row: i32,
    planes: u16,
    bits: u16,
    at: usize,
}

#[link(name = "gdi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetObjectW(h: isize, n: i32, out: *mut Bitmap) -> i32;
    fn GetDIBits(dc: isize, h: isize, from: u32, lines: u32, out: *mut u32, head: *mut Head, usage: u32) -> i32;
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn DeleteDC(dc: isize) -> i32;
    fn DeleteObject(h: isize) -> i32;
}

/// Pixels as they come from the shell: premultiplied, 0xAARRGGBB.
pub struct Pixels {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

#[derive(Clone)]
pub struct Item(pub Com);

impl Item {
    /// By the name the shell gives it: a path, or "shell:AppsFolder\…".
    pub fn named(name: &str) -> Option<Item> {
        com::begin();
        let name = wide(&if name.contains(':') && !name.starts_with("shell:") { backslashes(name) } else { name.to_string() });
        Com::out(|p| unsafe { SHCreateItemFromParsingName(name.as_ptr(), null_mut(), &ITEM, p) }).map(Item)
    }

    /// By its path, also where only the folder it is in knows it, as with the
    /// tasks of the Control Panel.
    pub fn found(path: &str) -> Option<Item> {
        Item::named(path).or_else(|| Item::named(path.rsplit_once('\\')?.0)?.children().into_iter().find(|i| path.ends_with(&i.path())))
    }

    /// What it is called among all there is. To be freed with `com::free`.
    pub(crate) fn list(&self) -> Option<*mut c_void> {
        let mut list = null_mut();
        let ok = unsafe { SHGetIDListFromObject(self.0.raw(), &mut list) };
        (ok >= 0 && !list.is_null()).then_some(list)
    }

    /// A file as it would be, were there one at this path.
    pub fn supposed(path: &str) -> Option<Item> {
        com::begin();
        unsafe {
            let list = SHSimpleIDListFromPath(wide(&backslashes(path)).as_ptr());
            if list.is_null() {
                return None;
            }
            let item = Com::out(|p| SHCreateItemFromIDList(list, &ITEM, p)).map(Item);
            com::free(list);
            item
        }
    }

    /// What a folder holds, the ones out of sight left out.
    pub fn children(&self) -> Vec<Item> {
        let mut v = Vec::new();
        let Some(list) = Com::out(|p| call!(self.0, 3, null_mut() => *mut c_void, &CHILDREN => *const Guid, &ENUM => *const Guid, p => *mut *mut c_void)) else { return v };
        while let Some(i) = Com::out(|p| if call!(list, 3, 1 => u32, p => *mut *mut c_void, null_mut() => *mut u32) == 0 { 0 } else { -1 }) {
            v.extend(i.query(&ITEM).map(Item));
        }
        v
    }

    /// The name as shown.
    pub fn name(&self) -> String {
        com::text_out(|p| call!(self.0, 5, 0 => u32, p => *mut *mut u16)).unwrap_or_default()
    }

    /// The name to find it by within its folder.
    pub fn id(&self) -> String {
        com::text_out(|p| call!(self.0, 5, 0x8001_8001 => u32, p => *mut *mut u16)).unwrap_or_default()
    }

    /// The name to find it by from anywhere.
    pub fn path(&self) -> String {
        com::text_out(|p| call!(self.0, 5, 0x8002_8000 => u32, p => *mut *mut u16)).unwrap_or_default()
    }

    pub fn text(&self, key: &Key) -> Option<String> {
        com::text_out(|p| call!(self.0, 17, key => *const Key, p => *mut *mut u16)).filter(|t| !t.is_empty())
    }

    /// Its icon, or a look at what is in it when `content` is asked for.
    pub fn picture(&self, size: u32, content: bool) -> Option<Pixels> {
        let maker = self.0.query(&PICTURES)?;
        let mut bitmap = 0isize;
        let how = if content { 0x8 } else { 0x4 };
        let ok = call!(maker, 3, size as u64 | (size as u64) << 32 => u64, how => i32, &mut bitmap => *mut isize);
        (ok >= 0 && bitmap != 0).then(|| pixels(bitmap))?
    }
}

/// The pixels of a bitmap, which is let go of.
fn pixels(bitmap: isize) -> Option<Pixels> {
    unsafe {
        let mut b = Bitmap::default();
        let known = GetObjectW(bitmap, size_of::<Bitmap>() as i32, &mut b) != 0 && (1..8192).contains(&b.w) && (1..8192).contains(&b.h);
        let mut out = None;
        if known {
            let mut head = Head { size: 40, w: b.w, h: -b.h, planes: 1, bits: 32, rest: [0; 6] };
            let mut px = vec![0u32; (b.w * b.h) as usize];
            let dc = CreateCompatibleDC(0);
            if GetDIBits(dc, bitmap, 0, b.h as u32, px.as_mut_ptr(), &mut head, 0) != 0 {
                // Those without see-through parts leave that byte empty.
                if px.iter().all(|p| p >> 24 == 0) {
                    px.iter_mut().for_each(|p| *p |= 0xff00_0000);
                }
                out = Some(Pixels { w: b.w as usize, h: b.h as usize, px });
            }
            DeleteDC(dc);
        }
        DeleteObject(bitmap);
        out
    }
}
