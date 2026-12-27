// FreeType renders each glyph once. XRender keeps the masks for this X connection.
use freetype_sys::*;
use std::{
    cell::Cell,
    io,
    ptr::{null, null_mut},
};
use x11_dl::{
    xlib::{Display, Visual, Window},
    xrender::{PictOpOver, PictStandardA8, XGlyphInfo, XRenderColor, XRenderPictFormat as Format},
};
type Id = libc::c_ulong;
#[link(name = "libXrender.so.1", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn XRenderFindVisualFormat(d: *mut Display, v: *const Visual) -> *mut Format;
    fn XRenderFindStandardFormat(d: *mut Display, n: i32) -> *mut Format;
    fn XRenderCreatePicture(
        d: *mut Display,
        w: Window,
        f: *const Format,
        mask: Id,
        attr: *const libc::c_void,
    ) -> Id;
    fn XRenderCreateSolidFill(d: *mut Display, c: *const XRenderColor) -> Id;
    fn XRenderCreateGlyphSet(d: *mut Display, f: *const Format) -> Id;
    fn XRenderAddGlyphs(
        d: *mut Display,
        set: Id,
        ids: *const Id,
        info: *const XGlyphInfo,
        n: i32,
        data: *const i8,
        len: i32,
    );
    fn XRenderCompositeString32(
        d: *mut Display,
        op: i32,
        src: Id,
        dst: Id,
        mask: *const Format,
        set: Id,
        sx: i32,
        sy: i32,
        x: i32,
        y: i32,
        ids: *const u32,
        n: i32,
    );
}
pub struct Fonts {
    d: *mut Display,
    lib: FT_Library,
    face: FT_Face,
    dst: Id,
    set: Id,
    colors: [Cell<(u32, Id)>; 10],
    loaded: Vec<Cell<u8>>,
}
impl Fonts {
    pub unsafe fn new(d: *mut Display, w: Window, v: *mut Visual) -> io::Result<Self> {
        let mut lib = null_mut();
        let mut face = null_mut();
        let fmt = XRenderFindVisualFormat(d, v);
        let mask = XRenderFindStandardFormat(d, PictStandardA8);
        if fmt.is_null() || mask.is_null() {
            return Err(io::Error::other("XRender indisponível"));
        }
        if FT_Init_FreeType(&mut lib) != 0 {
            return Err(io::Error::other("FreeType indisponível"));
        }
        for path in [
            c"/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            c"/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            c"/usr/share/fonts/TTF/DejaVuSans.ttf",
            c"/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ] {
            if FT_New_Face(lib, path.as_ptr(), 0, &mut face) == 0 {
                break;
            }
        }
        if face.is_null() || FT_Set_Pixel_Sizes(face, 0, 14) != 0 {
            FT_Done_FreeType(lib);
            return Err(io::Error::other("Instale a fonte DejaVu Sans"));
        }
        Ok(Self {
            d,
            lib,
            face,
            dst: XRenderCreatePicture(d, w, fmt, 0, null()),
            set: XRenderCreateGlyphSet(d, mask),
            colors: Default::default(),
            // Two bits per glyph, one per weight.
            loaded: vec![Cell::new(0); ((*face).num_glyphs as usize).div_ceil(4)],
        })
    }
    unsafe fn glyph(&self, ch: char, bold: bool) -> Option<u32> {
        let idx = FT_Get_Char_Index(self.face, ch as Id);
        let id = idx * 2 + bold as u32;
        let flags = self.loaded.get(id as usize / 8)?;
        let bit = 1 << (id % 8);
        if flags.get() & bit == 0 {
            if FT_Load_Glyph(self.face, idx, FT_LOAD_DEFAULT) != 0 {
                return None;
            }
            let slot = (*self.face).glyph;
            if bold {
                FT_GlyphSlot_Embolden(slot)
            }
            if FT_Render_Glyph(slot, FT_RENDER_MODE_NORMAL) != 0 {
                return None;
            }
            let g = &*slot;
            let b = &g.bitmap;
            let (width, height) = (b.width as usize, b.rows as usize);
            if width > 64 || height > 64 || b.pixel_mode as u32 != FT_PIXEL_MODE_GRAY {
                return None;
            }
            let stride = (width + 3) & !3;
            let mut storage = [0u8; 4096];
            let pixels = &mut storage[..stride * height];
            if width > 0 {
                for y in 0..height {
                    std::ptr::copy_nonoverlapping(
                        b.buffer.offset(y as isize * b.pitch as isize),
                        pixels.as_mut_ptr().add(y * stride),
                        width,
                    )
                }
            }
            let info = XGlyphInfo {
                width: width as _,
                height: height as _,
                x: -g.bitmap_left as i16,
                y: g.bitmap_top as i16,
                xOff: (g.advance.x >> 6) as _,
                yOff: 0,
            };
            XRenderAddGlyphs(
                self.d,
                self.set,
                &(id as Id),
                &info,
                1,
                pixels.as_ptr().cast(),
                (stride * height) as _,
            );
            flags.set(flags.get() | bit)
        }
        Some(id)
    }
    pub unsafe fn draw(&self, x: i32, y: i32, msg: &str, col: u32, bold: bool) {
        let mut src = 0;
        for cell in &self.colors {
            let (c, p) = cell.get();
            if p == 0 {
                let color = XRenderColor {
                    red: ((col >> 16) & 255) as u16 * 257,
                    green: ((col >> 8) & 255) as u16 * 257,
                    blue: (col & 255) as u16 * 257,
                    alpha: 65535,
                };
                src = XRenderCreateSolidFill(self.d, &color);
                cell.set((col, src));
                break;
            }
            if c == col {
                src = p;
                break;
            }
        }
        let mut ids = [0u32; 600];
        let mut n = 0;
        for ch in msg.chars().take(ids.len()) {
            if let Some(id) = self.glyph(ch, bold) {
                ids[n] = id;
                n += 1
            }
        }
        if n != 0 && src != 0 {
            XRenderCompositeString32(
                self.d,
                PictOpOver,
                src,
                self.dst,
                null(),
                self.set,
                0,
                0,
                x,
                y,
                ids.as_ptr(),
                n as i32,
            )
        }
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            FT_Done_Face(self.face);
            FT_Done_FreeType(self.lib);
        }
    }
}
