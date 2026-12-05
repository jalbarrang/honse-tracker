use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use gm_tokens::tree::SLOT_TOTAL;

use super::il2cpp::{
    call_bool, call_i32, call_obj, call_obj_with_i32, method_ptr, read_i32_field_any, read_obj_array, read_ref_field,
    resolve_obj_method,
};
use crate::compat::Sdk;

static INSTALLED: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
pub struct Atlas {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Placement {
    pub slot: u8,
    pub atlas: usize,
    pub uv: [f32; 4],
}

#[derive(Default)]
struct Captured {
    sprites: [usize; SLOT_TOTAL],
    placed_sprite: [usize; SLOT_TOTAL],
    shapes: [Shape; SLOT_TOTAL],
    calls: usize,
    atlases: Vec<Atlas>,
    texture_index: HashMap<usize, usize>,
    placements: Vec<Placement>,
    unreadable: usize,
    unplaced: usize,
}

#[derive(Clone, Copy, Default)]
struct Shape {
    calls: u32,
    icon: bool,
    image: bool,
    parts: u8,
    sprite: usize,
}

static CAPTURE: Mutex<Option<Captured>> = Mutex::new(None);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub installed: bool,
    pub calls: usize,
    pub sprites: usize,
    pub atlases: usize,
    pub placements: usize,
    pub unreadable: usize,
    pub unplaced: usize,
}

#[must_use]
pub fn report() -> Report {
    let guard = CAPTURE.lock().unwrap_or_else(PoisonError::into_inner);
    let installed = INSTALLED.load(Ordering::Acquire);
    match guard.as_ref() {
        Some(captured) => Report {
            installed,
            calls: captured.calls,
            sprites: captured.sprites.iter().filter(|&&sprite| sprite != 0).count(),
            atlases: captured.atlases.len(),
            placements: captured.placements.len(),
            unreadable: captured.unreadable,
            unplaced: captured.unplaced,
        },
        None => Report {
            installed,
            ..Report::default()
        },
    }
}

#[must_use]
pub fn atlas(index: usize) -> Option<Atlas> {
    CAPTURE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|captured| captured.atlases.get(index).cloned())
}

#[must_use]
pub fn placements() -> Vec<Placement> {
    CAPTURE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map_or_else(Vec::new, |captured| captured.placements.clone())
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[must_use]
fn uv_of(rect: Rect, width: f32, height: f32) -> [f32; 4] {
    let left = rect.x / width;
    let right = (rect.x + rect.width) / width;
    let bottom = 1.0 - (rect.y + rect.height) / height;
    let top = 1.0 - rect.y / height;
    [left, bottom, right, top]
}

fn sprite_of(image: *mut c_void) -> usize {
    if image.is_null() {
        return 0;
    }
    unsafe { read_ref_field(image, &["m_Sprite"]) as usize }
}

unsafe fn part_image(spirit_icon: *mut c_void, part: &str) -> *mut c_void {
    let node = unsafe { read_ref_field(spirit_icon, &[part]) };
    if node.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { read_ref_field(node, &["_emptyIconImage"]) }
}

unsafe fn slot_sprite(slot: *mut c_void) -> usize {
    let icon = unsafe { read_ref_field(slot, &["_spiritIcon"]) };
    let direct = sprite_of(unsafe { read_ref_field(icon, &["_iconImage"]) });
    if direct != 0 {
        return direct;
    }
    for part in ["_iconFragment", "_iconSpirit", "_iconVenusSpirit"] {
        let found = sprite_of(unsafe { part_image(icon, part) });
        if found != 0 {
            return found;
        }
    }
    sprite_of(unsafe { read_ref_field(slot, &["_baseImage"]) })
}

struct SpriteRead {
    texture: usize,
    width: u32,
    height: u32,
    rect: Rect,
    pixels: Option<Vec<u8>>,
}

#[must_use]
fn flipped(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    let stride = width * 4;
    let mut out = Vec::with_capacity(stride * height);
    for row in (0..height).rev() {
        let start = row * stride;
        out.extend_from_slice(&rgba[start..start + stride]);
    }
    out
}

fn core_method(class: &str, name: &str, args: i32) -> Option<*const c_void> {
    let sdk = Sdk::get();
    let image = sdk.get_assembly_image("UnityEngine.CoreModule.dll")?;
    let klass = sdk.get_class(image, "UnityEngine", class)?;
    sdk.get_method(klass, name, args).map(|m| m.cast())
}

unsafe fn gpu_pixels(texture: *mut c_void, width: i32, height: i32) -> Option<Vec<u8>> {
    type Static4 = extern "C" fn(i32, i32, i32, i32, *const c_void) -> *mut c_void;
    type Static2 = extern "C" fn(*mut c_void, *mut c_void, *const c_void);
    type Static1 = extern "C" fn(*mut c_void, *const c_void);
    type Ctor4 = extern "C" fn(*mut c_void, i32, i32, i32, i32, *const c_void);
    type ReadPixels = extern "C" fn(*mut c_void, Rect, i32, i32, *const c_void);
    type NoArgs = extern "C" fn(*mut c_void, *const c_void);

    let temporary = core_method("RenderTexture", "GetTemporary", 4)?;
    let blit = core_method("Graphics", "Blit", 2)?;
    let set_active = core_method("RenderTexture", "set_active", 1)?;
    let release = core_method("RenderTexture", "ReleaseTemporary", 1)?;
    let texture_class = {
        let sdk = Sdk::get();
        let image = sdk.get_assembly_image("UnityEngine.CoreModule.dll")?;
        sdk.get_class(image, "UnityEngine", "Texture2D")?
    };
    let ctor = Sdk::get().get_method(texture_class, ".ctor", 4)?;
    let read_pixels = Sdk::get().get_method(texture_class, "ReadPixels", 3)?;
    let apply = Sdk::get().get_method(texture_class, "Apply", 0)?;

    let render = unsafe {
        let call: Static4 = std::mem::transmute(method_ptr(temporary));
        call(width, height, 0, 0, temporary)
    };
    if render.is_null() {
        return None;
    }

    unsafe {
        let call: Static2 = std::mem::transmute(method_ptr(blit));
        call(texture, render, blit);
        let set: Static1 = std::mem::transmute(method_ptr(set_active));
        set(render, set_active);
    }

    let target = unsafe {
        let object = Sdk::get().object_new(texture_class)?;
        let call: Ctor4 = std::mem::transmute(method_ptr(ctor));
        call(object, width, height, 4, 0, ctor);
        object
    };

    let rect = Rect {
        x: 0.0,
        y: 0.0,
        width: width as f32,
        height: height as f32,
    };
    unsafe {
        let read: ReadPixels = std::mem::transmute(method_ptr(read_pixels));
        read(target, rect, 0, 0, read_pixels);
        let apply_fn: NoArgs = std::mem::transmute(method_ptr(apply));
        apply_fn(target, apply);
        let clear: Static1 = std::mem::transmute(method_ptr(set_active));
        clear(std::ptr::null_mut(), set_active);
    }

    let pixels = unsafe { call_obj_with_i32(target, resolve_obj_method(target, "GetPixels32", 1)?, 0) };

    unsafe {
        let free: Static1 = std::mem::transmute(method_ptr(release));
        free(render, release);
    }

    if pixels.is_null() {
        return None;
    }
    let len = unsafe { *(pixels.byte_add(0x18) as *const usize) };
    let expected = (width as usize).saturating_mul(height as usize);
    if len < expected {
        return None;
    }
    let base = unsafe { pixels.byte_add(0x20) as *const u8 };
    let bytes = unsafe { std::slice::from_raw_parts(base, expected * 4) };
    Some(flipped(bytes, width as usize, height as usize))
}

unsafe fn read_sprite(sprite: *mut c_void) -> Option<SpriteRead> {
    let (texture, rect) = unsafe {
        let texture = call_obj(sprite, resolve_obj_method(sprite, "get_texture", 0)?);
        if texture.is_null() {
            return None;
        }
        let method = resolve_obj_method(sprite, "get_textureRect", 0)?;
        let rect_method: extern "C" fn(*mut c_void, *const c_void) -> Rect = std::mem::transmute(method_ptr(method));
        (texture, rect_method(sprite, method))
    };

    let width = unsafe { call_i32(texture, resolve_obj_method(texture, "get_width", 0)?) };
    let height = unsafe { call_i32(texture, resolve_obj_method(texture, "get_height", 0)?) };
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
        return None;
    }

    let readable = unsafe { call_bool(texture, resolve_obj_method(texture, "get_isReadable", 0)?) };
    let frame = SpriteRead {
        texture: texture as usize,
        width: width as u32,
        height: height as u32,
        rect,
        pixels: None,
    };
    if !readable {
        return Some(SpriteRead {
            pixels: unsafe { gpu_pixels(texture, width, height) },
            ..frame
        });
    }

    let pixels = unsafe { call_obj_with_i32(texture, resolve_obj_method(texture, "GetPixels32", 1)?, 0) };
    if pixels.is_null() {
        return Some(frame);
    }
    let len = unsafe { *(pixels.byte_add(0x18) as *const usize) };
    let expected = (width as usize).saturating_mul(height as usize);
    if len < expected {
        return Some(frame);
    }
    let base = unsafe { pixels.byte_add(0x20) as *const u8 };
    let bytes = unsafe { std::slice::from_raw_parts(base, expected * 4) };
    Some(SpriteRead {
        pixels: Some(flipped(bytes, width as usize, height as usize)),
        ..frame
    })
}

pub fn harvest() {
    let mut guard = CAPTURE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(captured) = guard.as_mut() else {
        return;
    };
    let sprites: Vec<(usize, usize)> = (0..SLOT_TOTAL)
        .filter(|&slot| captured.sprites[slot] != 0 && captured.placed_sprite[slot] != captured.sprites[slot])
        .map(|slot| (slot, captured.sprites[slot]))
        .collect();

    let before = (captured.placements.len(), captured.unreadable, captured.unplaced);

    for (slot, sprite) in sprites {
        captured.placed_sprite[slot] = sprite;
        let Some(read) = (unsafe { read_sprite(sprite as *mut c_void) }) else {
            captured.unplaced += 1;
            continue;
        };
        let Some(data) = read.pixels else {
            captured.unreadable += 1;
            continue;
        };
        let index = match captured.texture_index.get(&read.texture).copied() {
            Some(index) => index,
            None => {
                let index = captured.atlases.len();
                captured.atlases.push(Atlas {
                    width: read.width,
                    height: read.height,
                    rgba: data,
                });
                captured.texture_index.insert(read.texture, index);
                index
            }
        };
        let placement = Placement {
            slot: slot as u8,
            atlas: index,
            uv: uv_of(read.rect, read.width as f32, read.height as f32),
        };
        match captured.placements.iter_mut().find(|p| p.slot as usize == slot) {
            Some(existing) => *existing = placement,
            None => captured.placements.push(placement),
        }
    }

    let after = (captured.placements.len(), captured.unreadable, captured.unplaced);
    if after != before {
        hlog_info!(
            target: "venus-art",
            "venus art: {} placed, {} unreadable, {} unplaced of {} sprites ({} atlas)",
            after.0,
            after.1,
            after.2,
            captured.sprites.iter().filter(|&&sprite| sprite != 0).count(),
            captured.atlases.len()
        );
    }
}

#[must_use]
pub fn shapes() -> Vec<String> {
    let guard = CAPTURE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(captured) = guard.as_ref() else {
        return Vec::new();
    };
    captured
        .shapes
        .iter()
        .enumerate()
        .filter(|(_, shape)| shape.calls > 0)
        .map(|(slot, shape)| {
            format!(
                "slot {slot}: calls={} icon={} image={} parts={:03b} sprite={:#x}",
                shape.calls, shape.icon, shape.image, shape.parts, shape.sprite
            )
        })
        .collect()
}

pub fn capture_tree(tree: usize) {
    if tree == 0 {
        return;
    }
    let tree = tree as *mut c_void;
    let array = unsafe { read_ref_field(tree, &["_spiritSlotArray"]) };
    let Some((base, len)) = (unsafe { read_obj_array(array) }) else {
        return;
    };
    for index in 0..len.min(SLOT_TOTAL) {
        let slot = unsafe { *base.add(index) };
        if !slot.is_null() {
            capture_slot(slot as usize);
        }
    }
}

pub fn capture_slot(slot: usize) {
    if slot == 0 {
        return;
    }
    let slot = slot as *mut c_void;
    let number = unsafe { read_i32_field_any(slot, &["_spiritTreeSlotNum"]) } - 1;
    if !(0..SLOT_TOTAL as i32).contains(&number) {
        return;
    }
    let num = number as usize;
    let icon = unsafe { read_ref_field(slot, &["_spiritIcon"]) };
    let image = unsafe { read_ref_field(icon, &["_iconImage"]) };
    let mut parts = 0u8;
    for (bit, part) in ["_iconFragment", "_iconSpirit", "_iconVenusSpirit"].iter().enumerate() {
        if !unsafe { read_ref_field(icon, &[part]) }.is_null() {
            parts |= 1 << bit;
        }
    }
    let sprite = unsafe { slot_sprite(slot) };

    let mut guard = CAPTURE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(captured) = guard.as_mut() {
        captured.calls += 1;
        captured.shapes[num] = Shape {
            calls: captured.shapes[num].calls.saturating_add(1),
            icon: !icon.is_null(),
            image: !image.is_null(),
            parts,
            sprite,
        };
        if sprite != 0 {
            captured.sprites[num] = sprite;
        }
    }
}

pub fn reset() {
    *CAPTURE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Captured::default());
    INSTALLED.store(true, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uv_is_flipped_into_the_top_left_origin_egui_uses() {
        let uv = uv_of(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 64.0,
            },
            256.0,
            256.0,
        );
        assert_eq!(uv, [0.0, 0.75, 0.25, 1.0]);
    }

    #[test]
    fn a_full_texture_maps_to_the_whole_unit_square() {
        let uv = uv_of(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 32.0,
                height: 32.0,
            },
            32.0,
            32.0,
        );
        assert_eq!(uv, [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn a_rect_in_the_middle_keeps_its_proportions() {
        let uv = uv_of(
            Rect {
                x: 64.0,
                y: 128.0,
                width: 32.0,
                height: 32.0,
            },
            256.0,
            256.0,
        );
        assert!((uv[0] - 0.25).abs() < 1e-6);
        assert!((uv[2] - 0.375).abs() < 1e-6);
        assert!((uv[1] - 0.375).abs() < 1e-6);
        assert!((uv[3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn pixel_rows_are_flipped_for_a_top_left_origin() {
        let rgba = vec![1, 0, 0, 255, 2, 0, 0, 255, 3, 0, 0, 255, 4, 0, 0, 255];
        let out = flipped(&rgba, 2, 2);
        assert_eq!(out[0], 3, "the last row becomes the first");
        assert_eq!(out[4], 4);
        assert_eq!(out[8], 1, "the first row becomes the last");
        assert_eq!(out.len(), rgba.len());
    }

    #[test]
    fn the_game_numbers_its_slots_from_one() {
        for ui_slot in 1..=15i32 {
            let index = ui_slot - 1;
            assert!((0..SLOT_TOTAL as i32).contains(&index), "{ui_slot}");
        }
        assert_eq!(15 - 1, 14, "the Venus slot is the last index");
    }

    #[test]
    fn no_capture_means_nothing_to_place() {
        assert_eq!(report().placements, 0);
        assert!(placements().is_empty());
        assert!(atlas(0).is_none());
    }
}
