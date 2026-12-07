//! Dragging a clipboard item or a file of the shelf out into another app
//! (Explorer, Paint, chat).
//! A shell data object carries the formats; we only supply the drop source.

use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HGLOBAL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DoDragDrop, IDropSource, IDropSource_Impl,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::SHCreateDataObject;
use windows::Win32::Foundation::S_OK;
use windows::core::{BOOL, HRESULT, Result, implement};

use std::sync::atomic::{AtomicBool, Ordering};

/// As from a folder: where it is dropped copies, moves or links it.
pub const ANY: DROPEFFECT = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Whether the drag going on is one of ours.
pub fn running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

use super::watch::dropfiles_bytes;

/// What an item offers while dragged.
pub enum DragPayload<'a> {
    Text(&'a str),
    /// Files and saved pictures (as their PNG path).
    Files(&'a [String]),
}

#[implement(IDropSource)]
struct Source;

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

fn global(data: &[u8]) -> Result<HGLOBAL> {
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1))?;
        let p = GlobalLock(g) as *mut u8;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(g);
        }
        Ok(g)
    }
}

fn put(obj: &IDataObject, format: u16, data: &[u8]) -> Result<()> {
    let fmt = FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: global(data)? },
        pUnkForRelease: std::mem::ManuallyDrop::new(None),
    };
    // fRelease = true: the data object now owns the memory.
    unsafe { obj.SetData(&fmt, &medium, true) }
}

/// Runs the drag (a modal loop until the drop or Esc). Returns once done,
/// with what was done of the `allowed`: nothing also when Windows moves
/// files by itself.
pub fn drag(p: DragPayload, allowed: DROPEFFECT) -> Result<DROPEFFECT> {
    unsafe {
        let obj: IDataObject = SHCreateDataObject(None, None, None)?;
        match p {
            DragPayload::Text(t) => {
                let wide: Vec<u8> = t.encode_utf16().chain([0]).flat_map(|u| u.to_le_bytes()).collect();
                put(&obj, CF_UNICODETEXT.0, &wide)?;
            }
            DragPayload::Files(f) => put(&obj, CF_HDROP.0, &dropfiles_bytes(f))?,
        }
        let source: IDropSource = Source.into();
        let mut effect = DROPEFFECT(0);
        RUNNING.store(true, Ordering::Relaxed);
        let done = DoDragDrop(&obj, &source, allowed, &mut effect);
        RUNNING.store(false, Ordering::Relaxed);
        done.ok()?;
        Ok(if done == DRAGDROP_S_DROP { effect } else { DROPEFFECT(0) })
    }
}
